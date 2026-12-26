//! Learns from the ads of one search what each word and number is worth: "+30 % for 1 TB, -20 % for i5, +2 % per inch".
//! A ridge regression on the logarithm of the price, with outliers held down. Small enough to be done again whenever
//! enough new ads came in.
//!
//! No ad is ever judged by a model that has seen its own price: the ads are dealt into five hands, and each hand is
//! judged by what the other four taught.

use std::collections::HashMap;

const HANDS: u64 = 5;
/// Seen less often than this, a word teaches nothing.
const SEEN: u32 = 3;
/// How strongly words are pulled towards "worth nothing extra".
const PULL: f64 = 8.0;
/// Numbers (size, year ...) are few and always there: trust them sooner.
const PULL_NUMBER: f64 = 0.4;

/// What is known about one ad: words that are there, and measured values.
#[derive(Clone, Debug, Default)]
pub struct Traits {
    pub words: Vec<String>,
    pub numbers: Vec<(&'static str, f64)>,
}

struct Model {
    base: f64,
    worth: Vec<f64>,
}

pub struct Fit {
    index: HashMap<String, usize>,
    models: Vec<Model>,
    /// How many ads it was made from.
    pub from: usize,
}

type Row = Vec<(usize, f64)>;

impl Fit {
    /// None when there is too little to learn from.
    pub fn new<'a>(ads: impl Iterator<Item = (u64, &'a Traits, f64)>) -> Option<Fit> {
        let ads: Vec<(u64, &Traits, f64)> = ads.collect();
        if ads.len() < 40 {
            return None;
        }
        let mut seen: HashMap<&str, u32> = HashMap::new();
        for w in ads.iter().flat_map(|a| &a.1.words) {
            *seen.entry(w).or_default() += 1;
        }
        let mut names: Vec<&str> = seen.iter().filter(|(_, n)| **n >= SEEN).map(|(w, _)| *w).collect();
        names.sort_unstable();
        let mut index: HashMap<String, usize> = HashMap::new();
        for a in &ads {
            for (name, _) in &a.1.numbers {
                let next = index.len();
                index.entry(format!("#{name}")).or_insert(next);
            }
        }
        let numbers = index.len();
        for w in names {
            let next = index.len();
            index.insert(w.into(), next);
        }
        let rows: Vec<Row> = ads.iter().map(|a| row(&index, a.1)).collect();
        let models = (0..HANDS).map(|hand| {
            let mine: Vec<usize> = (0..ads.len()).filter(|i| ads[*i].0 % HANDS != hand).collect();
            learn(&mine.iter().map(|i| &rows[*i]).collect::<Vec<_>>(), &mine.iter().map(|i| ads[*i].2).collect::<Vec<_>>(), index.len(), numbers)
        }).collect();
        Some(Fit { index, models, from: ads.len() })
    }

    /// The logarithm of the price to expect.
    pub fn guess(&self, id: u64, t: &Traits) -> f64 {
        let m = &self.models[(id % HANDS) as usize];
        m.base + row(&self.index, t).iter().map(|(i, x)| m.worth[*i] * x).sum::<f64>()
    }
}

fn row(index: &HashMap<String, usize>, t: &Traits) -> Row {
    let words = t.words.iter().filter_map(|w| Some((*index.get(w)?, 1.0)));
    words.chain(t.numbers.iter().filter_map(|(n, x)| Some((*index.get(&format!("#{n}"))?, *x)))).collect()
}

fn median(mut v: Vec<f64>) -> f64 {
    v.sort_by(f64::total_cmp);
    v.get(v.len() / 2).copied().unwrap_or(0.0)
}

fn learn(rows: &[&Row], y: &[f64], size: usize, numbers: usize) -> Model {
    let mut worth = vec![0.0; size];
    let mut base = median(y.to_vec());
    let mut columns: Vec<Vec<(usize, f64)>> = vec![Vec::new(); size];
    for (r, row) in rows.iter().enumerate() {
        for (c, x) in row.iter() {
            columns[*c].push((r, *x));
        }
    }
    let mut left: Vec<f64> = y.iter().map(|y| y - base).collect();
    let mut trust = vec![1.0; y.len()];
    for round in 0..3 {
        if round > 0 {
            // whoever asks something absurd is heard less
            let usual = 1.5 * median(left.iter().map(|e| e.abs()).collect()).max(0.05);
            for (t, e) in trust.iter_mut().zip(&left) {
                *t = (usual * 1.5 / e.abs().max(1e-9)).min(1.0);
            }
        }
        for _ in 0..25 {
            let shift = left.iter().zip(&trust).map(|(e, t)| e * t).sum::<f64>() / trust.iter().sum::<f64>();
            base += shift;
            left.iter_mut().for_each(|e| *e -= shift);
            let mut moved = shift.abs();
            for (c, column) in columns.iter().enumerate() {
                let (mut up, mut down) = (0.0, if c < numbers { PULL_NUMBER } else { PULL });
                for (r, x) in column {
                    up += trust[*r] * x * (left[*r] + worth[c] * x);
                    down += trust[*r] * x * x;
                }
                let step = up / down - worth[c];
                if step != 0.0 {
                    worth[c] += step;
                    for (r, x) in column {
                        left[*r] -= step * x;
                    }
                    moved = moved.max(step.abs());
                }
            }
            if moved < 1e-3 {
                break;
            }
        }
    }
    Model { base, worth }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn learns_what_things_are_worth() {
        // 100 for the thing, double with "pro", 2 % per inch, and one madman
        let ads: Vec<(u64, Traits, f64)> = (0..200u64).map(|i| {
            let (pro, size) = (i % 3 == 0, (i % 7) as f64);
            let words = if pro { vec!["tv".into(), "pro".into()] } else { vec!["tv".to_string()] };
            let price = 100f64.ln() + if pro { 2f64.ln() } else { 0.0 } + 0.02 * size + if i == 50 { 5.0 } else { 0.0 };
            (i, Traits { words, numbers: vec![("size", size)] }, price)
        }).collect();
        let fit = Fit::new(ads.iter().map(|a| (a.0, &a.1, a.2))).unwrap();
        let t = Traits { words: vec!["tv".into(), "pro".into(), "never".into()], numbers: vec![("size", 5.0)] };
        let price = fit.guess(3, &t).exp();
        assert!((205.0..235.0).contains(&price), "{price}");
        assert!(Fit::new(ads[..30].iter().map(|a| (a.0, &a.1, a.2))).is_none());
    }
}
