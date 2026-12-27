//! What is worth having today. For every search a list of good models with the year they came out and what they bring
//! second hand, looked up beforehand by the more thorough model. When an ad comes in there is nothing left to think
//! about: its words name a model or they do not, and the price is far below or it is not.

use crate::words;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// So far below what this very model brings an offer has to be.
pub const STEAL: f64 = 0.70;
/// Fewer of the same model for sale than this say nothing about its price.
const ENOUGH: usize = 4;
/// Asked is not paid, and what stands there for long was too dear.
const ASKED: f64 = 0.90;

#[derive(Clone, Default, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Model {
    pub name: String,
    /// When it came out. 0: made for many years, the single one has to be looked at.
    pub year: u32,
    /// Words that give it away, see `hits`.
    pub spots: Vec<String>,
    /// What it brings, by size in inches; "0" when there are no sizes.
    pub used: BTreeMap<String, u32>,
}

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Book {
    pub made: i64,
    /// Of which wishes; others need another list.
    pub of: u64,
    pub models: Vec<Model>,
    /// Lines that are certainly too old.
    pub old: Vec<String>,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Known {
    Good(usize),
    Old,
}

/// The words of an ad, and "oled" once more where it says "OLED55".
pub fn spell(s: &str) -> Vec<String> {
    let brand = |w: &String| {
        let n = w.bytes().take_while(u8::is_ascii_alphabetic).count();
        (n >= 3 && w.len() == n + 2 && w.as_bytes()[n..].iter().all(u8::is_ascii_digit)).then(|| w[..n].to_string())
    };
    words::tokens(s).into_iter().flat_map(|w| [brand(&w), Some(w)]).flatten().collect()
}

/// "oled##c2*": # is a digit, * whatever follows.
fn like(pattern: &str, word: &str) -> bool {
    let (p, open) = pattern.strip_suffix('*').map_or((pattern, false), |p| (p, true));
    (word.len() == p.len() || open && word.len() > p.len())
        && p.bytes().zip(word.bytes()).all(|(p, w)| if p == b'#' { w.is_ascii_digit() } else { p == w })
}

/// All of its words are there. A bare number has to stand right behind the word it belongs to: "Bravia 8".
fn hits(spot: &str, ad: &[String]) -> bool {
    let mut before = None;
    spot.split(' ').all(|p| {
        let last = before.replace(p).filter(|_| p.len() <= 2 && p.bytes().all(|b| b.is_ascii_digit()));
        ad.iter().enumerate().any(|(at, w)| like(p, w) && last.is_none_or(|l| at > 0 && like(l, &ad[at - 1])))
    })
}

/// In a long text they also have to stand together, or a seller of anything mentions half of them somewhere.
fn near(spot: &str, text: &[String]) -> bool {
    // what is not in the whole text is in no part of it: that settles nearly all of them
    if !hits(spot, text) {
        return false;
    }
    let wide = spot.split(' ').count() + 3;
    text.len() <= wide || text.windows(wide).any(|some| hits(spot, some))
}

/// A spot that would fit half of all ads is a mistake of whoever wrote the list.
fn sound(spot: &str) -> bool {
    let count = |f: fn(&u8) -> bool| spot.bytes().filter(f).count();
    2 * count(u8::is_ascii_alphanumeric) + count(|b| *b == b'#') >= 8 && spot.split(' ').all(|w| !w.trim_end_matches('*').is_empty())
        && spot.bytes().all(|b| b.is_ascii_alphanumeric() || b" #*".contains(&b))
}

impl Book {
    /// What the model wrote, without what makes no sense.
    pub fn read(answer: &str, year_min: Option<u32>) -> Option<Book> {
        let form: serde_json::Value = serde_json::from_str(answer.get(answer.find('{')?..=answer.rfind('}')?)?).ok()?;
        // both may be empty, but they have to be there
        form["models"].as_array().zip(form["old"].as_array())?;
        let mut b: Book = serde_json::from_value(form).ok()?;
        let clean = |all: &mut Vec<String>| {
            // "image 3*" would also be an "Image 36 V"
            let short = |w: &str| if w.len() <= 2 { w.trim_end_matches('*').to_string() } else { w.to_string() };
            all.iter_mut().for_each(|s| *s = s.to_lowercase().replace('-', " ").split_whitespace().map(short).filter(|w| !w.is_empty()).collect::<Vec<_>>().join(" "));
            all.retain(|s| sound(s));
        };
        clean(&mut b.old);
        for m in &mut b.models {
            clean(&mut m.spots);
            m.name = m.name.chars().filter(|c| !c.is_control()).take(60).collect();
            m.used.retain(|_, p| (20..100_000).contains(p));
        }
        b.models.retain(|m| !m.name.is_empty() && !m.spots.is_empty() && !m.used.is_empty() && (m.year == 0 || year_min.is_none_or(|y| m.year >= y)));
        Some(b)
    }

    /// Who makes them, for ads that say nothing but the name.
    pub fn makers(&self) -> Vec<String> {
        let mut all: Vec<String> = self.models.iter().filter_map(|m| m.name.split(' ').next()).map(str::to_lowercase).filter(|m| m.chars().count() >= 2 && m.chars().all(char::is_alphabetic)).collect();
        all.sort_unstable();
        all.dedup();
        all
    }

    /// The title says what is sold; the text also what it is compared with, so it only counts when the title is silent.
    pub fn find(&self, title: &str, text: &str) -> Option<Known> {
        let mut all = spell(title);
        self.of(&all, hits).unwrap_or_else(|| {
            all.extend(spell(text));
            self.of(&all, near).flatten()
        })
    }

    /// Nothing known in it: None. Several that contradict each other: Some(None).
    fn of(&self, ad: &[String], hits: fn(&str, &[String]) -> bool) -> Option<Option<Known>> {
        // the longest one is the most exact: "endeavour" is less than "endeavour 5"
        let good = self.models.iter().enumerate().flat_map(|(i, m)| m.spots.iter().filter(|s| hits(s, ad)).map(move |s| (s.len(), i))).max_by_key(|x| (x.0, std::cmp::Reverse(x.1)));
        let old = self.old.iter().filter(|s| hits(s, ad)).map(String::len).max();
        match (good, old) {
            (None, None) => None,
            (Some((_, i)), None) => Some(Some(Known::Good(i))),
            (None, Some(_)) => Some(Some(Known::Old)),
            (Some(_), Some(_)) => Some(None),
        }
    }

    /// What it brings in this size. Without a size the smallest price there is; a larger one brings no less.
    pub fn used(&self, i: usize, inches: Option<u32>) -> Option<u32> {
        let all = &self.models.get(i)?.used;
        let sizes = || all.iter().filter_map(|(k, p)| Some((k.parse::<u32>().ok()?, *p)));
        match inches {
            Some(n) => sizes().filter(|s| s.0 == 0 || s.0 <= n + 2).min_by_key(|s| s.0.abs_diff(n)).map(|s| s.1),
            None => sizes().map(|s| s.1).min(),
        }
    }

    /// The most anything on the list brings in this size: what costs more is no steal, whatever it is.
    pub fn most(&self, inches: Option<u32>) -> Option<u32> {
        (0..self.models.len()).filter_map(|i| if inches.is_some() { self.used(i, inches) } else { self.models[i].used.values().max().copied() }).max()
    }
}

/// What a model brings: of what we see and what we were told the lower one.
pub fn resale(mut asked: Vec<u32>, told: &[Option<u32>]) -> Option<u32> {
    asked.sort_unstable();
    let seen = (asked.len() >= ENOUGH).then(|| (f64::from(asked[(asked.len() - 1) / 2]) * ASKED) as u32);
    told.iter().copied().chain([seen]).flatten().min()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn book() -> Book {
        Book::read(r###"Hier: {"models":[
            {"name":"LG OLED C2","year":2022,"spots":["oled##c2*","lg OLED c2"],"used":{"48":450,"55":520}},
            {"name":"Sony A80J","year":2021,"spots":["xr-##a80j*"],"used":{"55":600}},
            {"name":"Kalkhoff Endeavour","year":0,"spots":["kalkhoff endeavour"],"used":{"0":1100}},
            {"name":"Kalkhoff Endeavour 5","year":2022,"spots":["kalkhoff endeavour 5*"," "],"used":{"0":1500}},
            {"name":"TCL C805","year":2023,"spots":["##c805*"],"used":{"55":330}},
            {"name":"Hisense U7K","year":2023,"spots":["##u7k*"],"used":{"55":380}},
            {"name":"Alles","year":2023,"spots":["tv","*","c2","##c2*"],"used":{"0":900}},
            {"name":"Alt","year":2019,"spots":["oled##c9*"],"used":{"55":300}}],
            "old":["oled##b7*","oled##c9*","lg oled c9"]}"###, Some(2021)).unwrap()
    }

    #[test]
    fn a_name_is_enough() {
        let b = book();
        assert_eq!(b.models.len(), 6, "without sense or too old");
        let find = |title: &str, text: &str| b.find(title, text);
        for (title, text, want) in [
            ("LG OLED55C27LA", "", Some(Known::Good(0))),
            ("LG OLED C2 48 Zoll", "", Some(Known::Good(0))),
            ("LG OLED48 C2 evo", "", Some(Known::Good(0))),
            ("Sony XR-55A80J", "", Some(Known::Good(1))),
            ("Damenrad", "Kalkhoff Endeavour mit Bosch", Some(Known::Good(2))),
            ("Kalkhoff Endeavour 5.B", "", Some(Known::Good(3))),
            ("Kalkhoff Endeavour 55 cm", "", Some(Known::Good(2))),
            ("LG OLED55B7D", "", Some(Known::Old)),
            ("LG OLED C9", "Bild wie beim LG OLED C2", Some(Known::Old)),
            ("LG Fernseher", "ich habe jetzt einen OLED55C2, dieser ist ein OLED55B7", None),
            ("LG OLED Fernseher 55 Zoll", "", None),
            ("LG Fernseher", "Ein OLED mit tollem Bild. Er stand im Wohnzimmer, hat Netflix und noch vieles mehr. Abholung bei mir, Regal C2 im Keller", None),
            ("Kalkhoff Rad", "Das Endeavour hat 5 Gänge", Some(Known::Good(2))),
        ] {
            assert_eq!(find(title, text), want, "{title}");
        }
    }

    /// How a list fits real ads: `MAGPIE_BOOK=<list> MAGPIE_ADS=<ads.jsonl> MAGPIE_WATCH=1 cargo test --release book_against -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn book_against_ads() {
        let read = |k: &str| std::fs::read_to_string(std::env::var(k).unwrap()).unwrap();
        let b = Book::read(&read("MAGPIE_BOOK"), Some(2021)).unwrap();
        let w: u32 = std::env::var("MAGPIE_WATCH").unwrap().parse().unwrap();
        let ads: std::collections::HashMap<u64, crate::state::Ad> = read("MAGPIE_ADS").lines().filter_map(|l| serde_json::from_str::<crate::state::Ad>(l).ok()).filter(|a| a.watch == w).map(|a| (a.id, a)).collect();
        for a in ads.values() {
            let (kind, name) = match b.find(&a.title, &a.text) {
                None => ("?", ""),
                Some(Known::Old) => ("OLD", ""),
                Some(Known::Good(i)) => ("GOOD", b.models[i].name.as_str()),
            };
            println!("{kind}\t{name}\t{:?}\t{}\t{}", a.price, a.fits, a.title);
        }
    }

    #[test]
    fn what_it_brings() {
        let b = book();
        assert_eq!((b.used(0, Some(55)), b.used(0, Some(49)), b.used(0, Some(65)), b.used(0, Some(42)), b.used(0, None), b.used(2, Some(28))), (Some(520), Some(450), Some(520), None, Some(450), Some(1100)));
        assert_eq!((b.most(Some(55)), b.most(Some(77))), (Some(1500), Some(1500)));
        assert_eq!(resale(vec![600, 500, 700], &[Some(520), None]), Some(520), "three ads are no market");
        assert_eq!(resale(vec![600, 500, 700, 400, 450], &[Some(520)]), Some(450));
        assert_eq!(resale(vec![], &[None]), None);
        assert_eq!(b.makers(), ["hisense", "kalkhoff", "lg", "sony", "tcl"]);
    }
}
