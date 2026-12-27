//! What is it worth? Every ad of a search is a data point. For one ad, the others are weighted by how much they are the
//! same thing (rare words and model names count most, size and storage must fit), how fresh they are, and the weighted
//! median of their prices is the market price. The fewer real matches there are, the less a low price is believed.

use crate::fit::{Fit, Traits};
use crate::words;
use std::cell::OnceCell;
use std::collections::{BTreeMap, HashMap};

/// An ad as the market sees it.
#[derive(Clone, Debug)]
pub struct Sample {
    pub id: u64,
    pub words: Vec<String>,
    pub inches: Option<u32>,
    pub gb: Option<u32>,
    pub category: u32,
    pub price: u32,
    pub t: i64,
    pub broken: bool,
    /// Never used.
    pub new: bool,
    pub traits: Traits,
}

#[derive(Default)]
pub struct Market {
    pub samples: Vec<Sample>,
    known: HashMap<String, u32>,
    fit: Option<Fit>,
    table: OnceCell<Table>,
    /// The shelf most of them stand on, see `State::category`. Asked for with every ad.
    pub main: OnceCell<Option<u32>>,
}

/// What every comparison needs of every ad. Worked out once, until an ad is added.
struct Table {
    ids: HashMap<String, u32>,
    rows: Vec<Row>,
}

struct Row {
    /// Its words and what they say, squared.
    words: Vec<(u32, f64)>,
    norm: f64,
    variants: u32,
    expect: f64,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Worth {
    pub fair: f64,
    pub low: f64,
    pub high: f64,
    /// How many ads the estimate really rests on.
    pub basis: f64,
    pub confidence: f64,
    /// The closest ones.
    pub similar: Vec<u64>,
}

const DAY: f64 = 86_400.0;
/// How far the learned model is followed; the rest is left to the neighbours. Measured with `bench` in state.rs.
const MODEL: f64 = 0.5;
/// Asked is not paid: what private sellers let go on average.
const ASKED_TO_PAID: f64 = 0.95;

pub fn is_screen(category: u32, query: &str) -> bool {
    category == 175 || words::tokens(query).iter().any(|w| ["fernseher", "tv", "monitor", "oled", "qled", "beamer"].iter().any(|s| w.contains(s)))
}

impl Sample {
    #[allow(clippy::too_many_arguments)]
    pub fn new(id: u64, title: &str, text: &str, category: u32, price: u32, t: i64, broken: bool, screen: bool) -> Self {
        let mut words = words::telling(title);
        if !words.iter().any(|w| w.len() >= 4 && words::is_model(w)) {
            words.extend(words::told_in_text(text));
            words.sort();
            words.dedup();
        }
        // in the text only what is said with its unit
        let inches = words::inches(title, screen).or_else(|| if screen { words::inches(text, false) } else { None });
        let (gb, new) = (words::storage(title).or_else(|| words::storage(text)), words::unused(title, text));
        let traits = words::traits(title, text, category, inches, gb, new, screen);
        Sample { id, words, inches, gb, category, price, t, broken, new, traits }
    }
}

impl Market {
    pub fn add(&mut self, s: Sample) {
        if let Some(old) = self.samples.iter_mut().find(|o| o.id == s.id) {
            old.price = s.price;
            return;
        }
        for w in &s.words {
            *self.known.entry(w.clone()).or_default() += 1;
        }
        self.samples.push(s);
        (self.table, self.main) = (OnceCell::new(), OnceCell::new());
        // a tenth more than last time: worth learning again
        if self.samples.len() >= self.fit.as_ref().map_or(40, |f| f.from + f.from / 10 + 5) {
            self.fit();
        }
    }

    fn fit(&mut self) {
        self.fit = Fit::new(self.samples.iter().filter(|s| usable(s) && !s.broken).map(|s| (s.id, &s.traits, f64::from(s.price).ln())));
    }

    pub fn of(mut samples: Vec<Sample>) -> Self {
        // always the same order, so that a restart does not change any price
        samples.sort_unstable_by_key(|s| s.id);
        let mut known = HashMap::new();
        for w in samples.iter().flat_map(|s| &s.words) {
            *known.entry(w.clone()).or_default() += 1;
        }
        let mut m = Market { samples, known, fit: None, table: OnceCell::new(), main: OnceCell::new() };
        m.fit();
        m
    }

    /// How much a word says: "samsung" in every second ad little, "s95c" a lot.
    fn weight(&self, w: &str) -> f64 {
        let n = self.samples.len() as f64;
        let seen = f64::from(self.known.get(w).copied().unwrap_or(0));
        let rare = ((n + 2.0) / (seen + 1.0)).ln().max(0.05);
        // a word nobody else uses cannot match anything: it should not make everything look different either
        let lonely = if seen <= 1.0 { 0.45 } else { 1.0 };
        rare * lonely * if words::is_model(w) { 1.7 } else { 1.0 }
    }

    fn expect(&self, s: &Sample) -> f64 {
        self.fit.as_ref().map_or(0.0, |f| MODEL * f.guess(s.id, &s.traits))
    }

    fn table(&self) -> &Table {
        self.table.get_or_init(|| {
            let ids: HashMap<String, u32> = self.known.keys().cloned().zip(0..).collect();
            let says: HashMap<&str, (u32, f64)> = ids.iter().map(|(w, id)| (w.as_str(), (*id, self.weight(w).powi(2)))).collect();
            let rows = self.samples.iter().map(|s| {
                let words: Vec<(u32, f64)> = s.words.iter().filter_map(|w| says.get(w.as_str()).copied()).collect();
                Row { norm: words.iter().map(|w| w.1).sum(), words, variants: variants(s), expect: self.expect(s) }
            }).collect();
            Table { ids, rows }
        })
    }

    /// 0 (another thing) to 1 (the same).
    fn same(a: &Sample, mine: &[u32], norm: f64, kind: u32, b: &Sample, row: &Row) -> f64 {
        let other = row.norm;
        let both: f64 = row.words.iter().filter(|w| mine.contains(&w.0)).map(|w| w.1).sum();
        let mut s = if norm > 0.0 && other > 0.0 { both / (norm * other).sqrt() } else { 0.0 };
        s *= match (a.inches, b.inches) {
            (Some(x), Some(y)) => (-(f64::from(x.abs_diff(y)) / 3.5).powi(2)).exp(),
            (None, None) => 1.0,
            _ => 0.6,
        };
        s *= match (a.gb, b.gb) {
            (Some(x), Some(y)) if x == y => 1.0,
            (Some(x), Some(y)) => 0.6 * f64::from(x.min(y)) / f64::from(x.max(y)),
            (None, None) => 1.0,
            _ => 0.65,
        };
        if a.new != b.new {
            s *= 0.7;
        }
        (s * 0.55f64.powi((kind ^ row.variants).count_ones() as i32)).min(1.0)
    }

    /// None while there is nothing to compare with.
    pub fn worth(&self, a: &Sample, now: i64) -> Option<Worth> {
        let table = self.table();
        let own: BTreeMap<&str, f64> = a.words.iter().map(|w| (w.as_str(), self.weight(w).powi(2))).collect();
        let norm: f64 = own.values().sum();
        let mine: Vec<u32> = own.keys().filter_map(|w| table.ids.get(*w).copied()).collect();
        let kind = variants(a);
        // The model says what a thing like this should cost; the closest ads say how far off the model is right here.
        // The broken ones have no model of their own, there the neighbours alone decide.
        let mine_expected = if a.broken { 0.0 } else { self.expect(a) };
        let mut rows: Vec<(f64, f64, f64, u64)> = self.samples.iter().zip(&table.rows)
            .filter(|(b, _)| b.id != a.id && b.broken == a.broken && usable(b))
            .map(|(b, row)| {
                let same = Self::same(a, &mine, norm, kind, b, row);
                let size = match (a.inches, b.inches) {
                    (Some(x), Some(y)) => (-(f64::from(x.abs_diff(y)) / 5.0).powi(2)).exp(),
                    _ => 0.5,
                };
                let fresh = 0.5f64.powf((now - b.t).max(0) as f64 / DAY / 21.0);
                let shelf = if a.category == b.category { 1.0 } else { 0.08 };
                // everything on the same shelf counts a little, so an unknown thing still gets a careful guess
                ((0.015 * size + same.powi(3)) * fresh * shelf, same, f64::from(b.price).ln() - if a.broken { 0.0 } else { row.expect }, b.id)
            })
            .collect();
        if rows.len() < 5 {
            return None;
        }
        // The best matches only: a thousand strangers must not outvote ten equals.
        rows.sort_unstable_by(|x, y| y.0.total_cmp(&x.0).then(y.3.cmp(&x.3)));
        rows.truncate(60);
        let similar = rows.iter().filter(|r| r.1 >= 0.35).take(6).map(|r| r.3).collect();
        let closest = rows.iter().take(8).map(|r| r.1).sum::<f64>() / 8.0;
        rows.sort_unstable_by(|x, y| x.2.total_cmp(&y.2).then(x.3.cmp(&y.3)));
        let sum: f64 = rows.iter().map(|r| r.0).sum();
        let at = |q: f64| {
            let mut seen = 0.0;
            for r in &rows {
                seen += r.0;
                if seen >= q * sum {
                    return r.2;
                }
            }
            rows[rows.len() - 1].2
        };
        let basis = sum * sum / rows.iter().map(|r| r.0 * r.0).sum::<f64>();
        let (low, mid, high) = (mine_expected + at(0.2), mine_expected + at(0.5), mine_expected + at(0.8));
        let spread = (high - low) / 1.68;
        let confidence = basis / (basis + 5.0) * (0.25 + 0.75 * (closest / 0.6).min(1.0)) * (1.0 - 0.6 * ((spread - 0.25) / 0.75).clamp(0.0, 1.0));
        Some(Worth { fair: mid.exp() * ASKED_TO_PAID, low: low.exp(), high: high.exp(), basis, confidence, similar })
    }

    /// Median, 20 % and 80 % of everything on the shelf, for the overview.
    pub fn overview(&self, category: Option<u32>) -> Option<(usize, u32, u32, u32, Vec<u32>)> {
        let mut p: Vec<u32> = self.samples.iter().filter(|s| !s.broken && s.price > 3 && category.is_none_or(|c| c == s.category)).map(|s| s.price).collect();
        if p.len() < 3 {
            return None;
        }
        p.sort_unstable();
        let at = |q: f64| p[((p.len() - 1) as f64 * q).round() as usize];
        Some((p.len(), at(0.5), at(0.2), at(0.8), p))
    }
}

/// Which of "pro", "max", "ti" … it has, one bit each.
fn variants(s: &Sample) -> u32 {
    words::VARIANTS.iter().enumerate().filter(|(_, v)| s.words.iter().any(|w| w == *v)).map(|(i, _)| 1 << i).sum()
}

fn usable(s: &Sample) -> bool {
    s.price > 3 && s.price < 900_000
}

/// 0 to 100: how much of a bargain, already careful about unsure estimates and small sums.
pub fn score(price: f64, w: &Worth) -> f64 {
    let off = 1.0 - price / w.fair;
    if off <= 0.0 {
        return 0.0;
    }
    let believed = off * (0.4 + 0.6 * (w.confidence / 0.65).min(1.0));
    let saved = w.fair - price;
    100.0 * (1.0 - (-(believed / 0.27).powf(1.5)).exp()) * (1.0 - (-saved / 14.0).exp())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn market() -> Market {
        let mut m = Market::default();
        let mut id = 0;
        for (title, price, n) in [("LG OLED55C2 55 Zoll OLED", 600, 9), ("Samsung UE55JU6050 55 Zoll LED", 120, 9), ("Samsung GQ65Q80 65 Zoll QLED", 450, 9), ("Philips 32 Zoll Fernseher", 50, 12)] {
            for i in 0..n {
                id += 1;
                m.add(Sample::new(id, title, "", 175, price + price * (i as u32 % 5) / 25, 1_000_000, false, true));
            }
        }
        m
    }

    #[test]
    fn the_same_thing_sets_the_price() {
        let m = market();
        let at = |t: &str, p| {
            let w = m.worth(&Sample::new(0, t, "", 175, p, 1_000_000, false, true), 1_000_000).unwrap();
            (w.clone(), score(f64::from(p), &w))
        };
        let (w, s) = at("LG 55\" OLED C2 OLED55C2", 330);
        assert!((560.0..680.0).contains(&w.fair) && s > 75.0, "{w:?} {s}");
        let (w, s) = at("Samsung UE55JU6050", 115);
        assert!((105.0..140.0).contains(&w.fair) && s < 25.0, "{w:?} {s}");
        // a small old one is no bargain only because large new ones cost more
        let (w, s) = at("Fernseher 32 Zoll Philips", 45);
        assert!(w.fair < 70.0 && s < 40.0, "{w:?} {s}");
    }

    #[test]
    fn strangers_are_not_believed() {
        let m = market();
        let w = m.worth(&Sample::new(0, "Grundig Röhre antik", "", 175, 20, 1_000_000, false, true), 1_000_000).unwrap();
        assert!(w.confidence < 0.3, "{w:?}");
    }

    #[test]
    fn a_restart_changes_no_price() {
        let ads: Vec<Sample> = (0..200).map(|i| Sample::new(i, ["Samsung Fernseher", "LG OLED TV", "Fernseher"][i as usize % 3], "", 175, 50 + (i * 37 % 400) as u32, 0, false, true)).collect();
        let (there, back) = (Market::of(ads.clone()), Market::of(ads.iter().rev().cloned().collect()));
        assert!(ads.iter().all(|a| there.worth(a, 0) == back.worth(a, 0)));
    }
}
