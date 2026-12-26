//! What is it worth? Every ad of a search is a data point. For one ad, the others are weighted by how much they are the
//! same thing (rare words and model names count most, size and storage must fit), how fresh they are, and the weighted
//! median of their prices is the market price. The fewer real matches there are, the less a low price is believed.

use crate::words;
use std::collections::HashMap;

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
}

#[derive(Default)]
pub struct Market {
    pub samples: Vec<Sample>,
    known: HashMap<String, u32>,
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
/// Asked is not paid: what private sellers let go on average.
const ASKED_TO_PAID: f64 = 0.95;

pub fn is_screen(category: u32, query: &str) -> bool {
    category == 175 || words::tokens(query).iter().any(|w| ["fernseher", "tv", "monitor", "oled", "qled", "beamer"].iter().any(|s| w.contains(s)))
}

impl Sample {
    pub fn new(id: u64, title: &str, category: u32, price: u32, t: i64, broken: bool, screen: bool) -> Self {
        Sample { id, words: words::telling(title), inches: words::inches(title, screen), gb: words::storage(title), category, price, t, broken }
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
    }

    pub fn of(samples: Vec<Sample>) -> Self {
        let mut known = HashMap::new();
        for w in samples.iter().flat_map(|s| &s.words) {
            *known.entry(w.clone()).or_default() += 1;
        }
        Market { samples, known }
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

    /// 0 (another thing) to 1 (the same).
    fn same(&self, a: &Sample, mine: &HashMap<&str, f64>, norm: f64, b: &Sample) -> f64 {
        let (mut both, mut other) = (0.0, 0.0);
        for w in &b.words {
            let x = self.weight(w).powi(2);
            other += x;
            if mine.contains_key(w.as_str()) {
                both += x;
            }
        }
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
        let differ = words::VARIANTS.iter().filter(|v| a.words.iter().any(|w| w == *v) != b.words.iter().any(|w| w == *v)).count();
        (s * 0.55f64.powi(differ as i32)).min(1.0)
    }

    /// None while there is nothing to compare with.
    pub fn worth(&self, a: &Sample, now: i64) -> Option<Worth> {
        let mine: HashMap<&str, f64> = a.words.iter().map(|w| (w.as_str(), self.weight(w).powi(2))).collect();
        let norm: f64 = mine.values().sum();
        let mut rows: Vec<(f64, f64, f64, u64)> = self.samples.iter()
            .filter(|b| b.id != a.id && b.broken == a.broken && b.price > 3 && b.price < 900_000)
            .map(|b| {
                let same = self.same(a, &mine, norm, b);
                let size = match (a.inches, b.inches) {
                    (Some(x), Some(y)) => (-(f64::from(x.abs_diff(y)) / 5.0).powi(2)).exp(),
                    _ => 0.5,
                };
                let fresh = 0.5f64.powf((now - b.t).max(0) as f64 / DAY / 21.0);
                let shelf = if a.category == b.category { 1.0 } else { 0.08 };
                // everything on the same shelf counts a little, so an unknown thing still gets a careful guess
                ((0.015 * size + same.powi(3)) * fresh * shelf, same, f64::from(b.price).ln(), b.id)
            })
            .collect();
        if rows.len() < 5 {
            return None;
        }
        // The best matches only: a thousand strangers must not outvote ten equals.
        rows.sort_by(|x, y| y.0.total_cmp(&x.0));
        rows.truncate(60);
        let similar = rows.iter().filter(|r| r.1 >= 0.35).take(6).map(|r| r.3).collect();
        let closest = rows.iter().take(8).map(|r| r.1).sum::<f64>() / 8.0;
        rows.sort_by(|x, y| x.2.total_cmp(&y.2));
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
        let (low, mid, high) = (at(0.2), at(0.5), at(0.8));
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
                m.add(Sample::new(id, title, 175, price + price * (i as u32 % 5) / 25, 1_000_000, false, true));
            }
        }
        m
    }

    #[test]
    fn the_same_thing_sets_the_price() {
        let m = market();
        let at = |t: &str, p| {
            let w = m.worth(&Sample::new(0, t, 175, p, 1_000_000, false, true), 1_000_000).unwrap();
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
        let w = m.worth(&Sample::new(0, "Grundig Röhre antik", 175, 20, 1_000_000, false, true), 1_000_000).unwrap();
        assert!(w.confidence < 0.3, "{w:?}");
    }
}
