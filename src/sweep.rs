//! Going through everything that already stands there, not only what comes in new.
//!
//! The site shows a few pages per question, so a question with too many answers is cut into price ranges until every
//! piece fits. Near home that is done state by state and leaves nothing out; from the whole country come the cheap ones.

use crate::site::{PAGES, PER_PAGE};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    /// The owner's words.
    Main,
    /// The whole shelf, where also those stand that lack the words. Holds how many the owner's words gave.
    Shelf(u32),
    /// Other words for the same thing: over as soon as a page brings nothing new, except on the first way through.
    Other,
    /// Newest ones only, not cut into pieces.
    Top,
    /// One price range of a question that was too big.
    Piece,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Step {
    pub kind: Kind,
    pub place: Option<u32>,
    pub query: String,
    pub price: Option<(u32, u32)>,
    pub page: u32,
}

/// What one page of answers was like.
pub struct Answer {
    pub total: u32,
    pub ads: usize,
    /// Days between now and the oldest ad on it.
    pub days: f64,
    /// Something within reach that was not known yet.
    pub news: bool,
}

#[derive(Default, Debug)]
pub struct Sweep {
    /// The last one comes next.
    todo: Vec<Step>,
    shelf: bool,
    /// Nothing old was read yet. The newest ones are known all the same, which says nothing about those behind them.
    pub first: bool,
    pub places: usize,
    /// Ads read so far.
    pub read: usize,
    /// When the last page was asked for.
    pub at: i64,
}

impl Sweep {
    /// `near`: the states around home and the price range there; `cheap`: the range asked for in the whole country.
    pub fn plan(words: &[String], shelf: bool, near: Option<(&[u32], (u32, u32))>, cheap: Option<(u32, u32)>) -> Sweep {
        let mut todo = Vec::new();
        let mut add = |kind, place, query: &String, price| todo.push(Step { kind, place, query: query.clone(), price, page: 1 });
        for (place, price) in near.iter().flat_map(|(all, price)| all.iter().map(move |p| (*p, *price))) {
            for (i, q) in words.iter().enumerate() {
                add(if i == 0 { Kind::Main } else { Kind::Other }, Some(place), q, Some(price));
            }
            // without a price: "VB" alone and what is given away
            words.iter().take(1).for_each(|q| add(Kind::Top, Some(place), q, None));
        }
        if let Some(range) = cheap {
            for price in cut(range, 8) {
                words.iter().take(1).for_each(|q| add(Kind::Top, None, q, Some(price)));
            }
        }
        todo.reverse();
        Sweep { todo, shelf, first: false, places: near.map_or(0, |n| n.0.len()), read: 0, at: 0 }
    }

    pub fn step(&self) -> Option<&Step> {
        self.todo.last()
    }

    /// States not gone through yet.
    pub fn left(&self) -> usize {
        let mut p: Vec<u32> = self.todo.iter().filter_map(|s| s.place).collect();
        p.dedup();
        p.len()
    }

    /// `keep`: ads older than so many days are of no use.
    pub fn answer(&mut self, a: &Answer, keep: f64) {
        let Some(step) = self.todo.pop() else { return };
        self.read += a.ads;
        let full = a.ads as u32 >= PER_PAGE - 5;
        if let (Kind::Main, true) = (step.kind, self.shelf) {
            self.go_on(step.clone(), a, full, keep);
            self.todo.push(Step { kind: Kind::Shelf(a.total), query: String::new(), page: 1, ..step });
            return;
        }
        if let Kind::Shelf(words) = step.kind {
            // mostly other things there: the words do better
            if a.total > words.max(50) * 2 {
                return;
            }
            // everything the words would find stands here too
            self.todo.retain(|s| s.place != step.place || s.kind == Kind::Top);
            return self.go_on(Step { kind: Kind::Piece, ..step }, a, full, keep);
        }
        if step.kind != Kind::Other || a.news || self.first {
            self.go_on(step, a, full, keep);
        }
    }

    fn go_on(&mut self, step: Step, a: &Answer, full: bool, keep: f64) {
        if !full || a.days > keep {
            return;
        }
        if step.page == 1 && step.kind != Kind::Top {
            // as many as are young enough, if they keep coming in at the pace of this page
            let young = f64::from(a.total).min(f64::from(PER_PAGE) * keep / a.days.max(0.01));
            let most = f64::from(PER_PAGE * PAGES);
            if let Some((from, to)) = step.price.filter(|p| young > most && p.1 > p.0) {
                let pieces = cut((from, to), (young / (0.7 * most)).ceil().clamp(2.0, 12.0) as u32);
                let kind = if step.kind == Kind::Other { Kind::Other } else { Kind::Piece };
                self.todo.extend(pieces.into_iter().rev().map(|p| Step { kind, price: Some(p), ..step.clone() }));
                return;
            }
        }
        if step.page < PAGES && step.page * PER_PAGE < a.total {
            self.todo.push(Step { page: step.page + 1, ..step });
        }
    }
}

/// A price range in up to `n` pieces, each wider than the one before by the same factor.
fn cut((from, to): (u32, u32), n: u32) -> Vec<(u32, u32)> {
    let ratio = (f64::from(to) / f64::from(from.max(1))).powf(1.0 / f64::from(n));
    let (mut out, mut at) = (Vec::new(), from);
    for i in 1..=n {
        let end = if i == n { to } else { (f64::from(from.max(1)) * ratio.powi(i as i32)) as u32 };
        if end >= at && at <= to {
            out.push((at, end.min(to)));
            at = end + 1;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A market of `n` ads between 50 and 1200 euros, a fifth of them at round prices, all of them recent.
    fn walk(mut s: Sweep, n: u32, shelf: u32) -> (std::collections::HashSet<u32>, u32) {
        let price = |i: u32| if i.is_multiple_of(5) { 50 + i % 23 * 50 } else { 50 + i * 7919 % 1151 };
        let (mut seen, mut asked) = (std::collections::HashSet::new(), 0);
        while let Some(x) = s.step().cloned() {
            asked += 1;
            assert!(x.page <= PAGES && asked < 2000);
            let all: Vec<u32> = (0..if x.query.is_empty() { shelf } else { n }).filter(|i| x.price.is_none_or(|(a, b)| (a..=b).contains(&price(*i)))).collect();
            let page: Vec<u32> = all.iter().copied().skip(((x.page - 1) * PER_PAGE) as usize).take(PER_PAGE as usize).collect();
            let news = page.iter().filter(|i| seen.insert(**i)).count() > 0;
            s.answer(&Answer { total: all.len() as u32, ads: page.len(), days: 1.0, news }, 45.0);
        }
        (seen, asked)
    }

    #[test]
    fn leaves_nothing_out() {
        let words = ["e-bike".to_string(), "pedelec".into()];
        for n in [0, 3, 25, 125, 126, 600, 1100, 2900] {
            let (seen, asked) = walk(Sweep::plan(&words, true, Some((&[1], (50, 1200))), None), n, n * 9);
            assert!((0..n).all(|i| seen.contains(&i)), "{n}: {}", seen.len());
            assert!(asked < 14 + n / 9, "{n}: {asked} pages");
        }
        // a shelf with little else on it is read as a whole
        let (seen, _) = walk(Sweep::plan(&words, true, Some((&[1], (50, 1200))), None), 1000, 1500);
        assert_eq!(seen.len(), 1500);
    }

    #[test]
    fn other_words_on_the_first_way() {
        let pages = |first| {
            let mut s = Sweep { first, ..Sweep::plan(&["a".into(), "b".into()], false, Some((&[1], (50, 60))), None) };
            let mut n = 0;
            while let Some(x) = s.step().cloned() {
                n += u32::from(x.query == "b");
                s.answer(&Answer { total: 100, ads: 25, days: 1.0, news: false }, 45.0);
            }
            n
        };
        assert_eq!((pages(true), pages(false)), (4, 1));
    }

    #[test]
    fn ranges() {
        assert_eq!(cut((100, 100), 4), [(100, 100)]);
        let c = cut((40, 400), 5);
        assert!(c.len() == 5 && c[0].0 == 40 && c[4].1 == 400 && c.windows(2).all(|w| w[1].0 == w[0].1 + 1), "{c:?}");
        assert!(Sweep::plan(&[], true, None, None).step().is_none());
        let s = Sweep::plan(&["tv".into()], false, Some((&[7, 9], (1, 50))), Some((10, 90)));
        assert_eq!((s.left(), s.step().unwrap().place), (2, Some(7)));
    }
}
