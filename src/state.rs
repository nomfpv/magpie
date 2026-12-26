//! Everything magpie remembers. Small files: `magpie.json` for searches and settings, `ads.jsonl` where every change of
//! an ad is one appended line (the last one counts), so a scan writes a few kilobytes and not the whole memory.

use crate::sweep::Sweep;
use crate::worth::{self, Market, Sample};
use crate::{eye, geo, offer, risk, site, when, words};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::io::Write;
use std::path::PathBuf;

pub const KEEP_DAYS: i64 = 45;
const KEEP_ADS: usize = 8000;
/// Fewer comparable ads than this: still learning.
const LEARNED: usize = 25;
pub const OK: f64 = 30.0;
pub const GUT: f64 = 52.0;
const KRASS: f64 = 75.0;
/// "Zu verschenken" is a shelf of its own, whatever the thing is.
pub const GIVEAWAY: u32 = 192;

#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub plz: String,
    pub radius_km: Option<u32>,
    pub name: String,
    pub quiet: Option<Quiet>,
    pub push: bool,
    /// The phone rings only for the very best, whatever the single searches say.
    pub only_krass: bool,
    pub pickup: String,
    /// Who takes the second look, see `eye`.
    pub ai: String,
}

impl Default for Settings {
    fn default() -> Self {
        Settings { plz: String::new(), radius_km: Some(50), name: String::new(), quiet: None, push: true, only_krass: false, pickup: "heute oder morgen".into(), ai: eye::choice() }
    }
}

#[derive(Clone, Copy, Serialize, Deserialize)]
pub struct Quiet {
    pub from: u32,
    pub to: u32,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Watch {
    pub id: u32,
    pub name: String,
    pub query: String,
    pub active: bool,
    pub must: Vec<String>,
    pub not: Vec<String>,
    pub price_min: Option<u32>,
    pub price_max: Option<u32>,
    pub radius_km: Option<u32>,
    pub shipping: bool,
    pub defects: bool,
    pub commercial: bool,
    pub level: String,
    /// What matters beyond words and prices, for the second look.
    pub wish: String,
    pub category: Option<u32>,
    pub created: i64,
    /// Result pages read so far to learn the prices.
    pub learned: u32,
    /// When everything that stood there had last been gone through.
    pub swept: i64,
    #[serde(skip)]
    pub every: i64,
    #[serde(skip)]
    pub last: Option<i64>,
    #[serde(skip)]
    pub next: i64,
    /// Counts the looks, see `look`.
    #[serde(skip)]
    pub turn: u32,
    /// The whole shelf is too busy to read along.
    #[serde(skip)]
    pub crowded: bool,
}

impl Default for Watch {
    fn default() -> Self {
        Watch {
            id: 0, name: String::new(), query: String::new(), active: true, must: vec![], not: vec![], price_min: None, price_max: None,
            radius_km: None, shipping: true, defects: false, commercial: true, level: "gut".into(), wish: String::new(), category: None, created: 0,
            learned: 0, swept: 0, every: 0, last: None, next: 0, turn: 0, crowded: false,
        }
    }
}

#[derive(Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct Seller {
    pub name: String,
    pub since: Option<String>,
    pub badges: Vec<String>,
    pub ads: Option<u32>,
    pub commercial: bool,
}

#[derive(Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct Ad {
    pub watch: u32,
    pub id: u64,
    pub path: String,
    pub category: u32,
    pub title: String,
    pub text: String,
    pub image: Option<String>,
    pub price: Option<u32>,
    pub old_price: Option<u32>,
    pub vb: bool,
    pub free: bool,
    pub shipping: bool,
    pub direct_buy: bool,
    pub wanted: bool,
    pub plz: String,
    pub place: String,
    pub t: i64,
    pub seen: i64,
    pub status: String,
    pub seller: Option<Seller>,
    pub pictures: u32,
    pub photos: Vec<String>,
    pub details: Vec<(String, String)>,
    /// When the ad's own page was read.
    pub checked: Option<i64>,
    pub gone: bool,
    pub alerted: bool,
    /// Waits to be told (quiet hours, server away).
    pub tell: bool,
    pub tell_since: i64,
    /// What the model made of it, see `eye`.
    pub ai: Option<eye::Look>,
    /// Came with the first look, not news.
    pub old_news: bool,
    /// When a message went out from here, and with what words.
    pub sent: Option<i64>,
    pub said: String,
    /// When it got cheaper.
    pub dropped: Option<i64>,
    /// Somebody else was first, but the ad is still there.
    pub reserved: bool,
    /// When it was free again after that.
    pub back: Option<i64>,
    /// Only seen where we asked for cheap ones: such ads must not set the market price.
    pub aside: bool,
    /// The seller's wrong spelling, when nobody finds it with the right one.
    pub slip: Option<String>,
    /// Why it does not belong to the search.
    pub out: Option<String>,
    // what we make of it
    pub fits: bool,
    pub fair: Option<f64>,
    pub low: Option<f64>,
    pub high: Option<f64>,
    pub basis: f64,
    pub confidence: f64,
    pub score: f64,
    pub risk: u32,
    pub reasons: Vec<(bool, String)>,
    pub similar: Vec<u64>,
}

impl Ad {
    pub fn grade(&self) -> &'static str {
        match self.score {
            _ if !self.fits => "normal",
            KRASS.. => "krass",
            GUT.. => "gut",
            OK.. => "ok",
            _ => "normal",
        }
    }

    /// Little to compare it with, and not clearly dear: numbers alone would overlook a good one.
    pub fn unsure(&self) -> bool {
        self.fits && self.confidence < 0.4 && self.price.is_some_and(|p| p >= 20 && (self.confidence < eye::VAGUE || self.fair.is_none_or(|f| f64::from(p) <= 1.2 * f)))
    }

    /// Is it as good as this search wants it before it calls?
    pub fn good_for(&self, w: &Watch) -> bool {
        match w.level.as_str() {
            "krass" => self.grade() == "krass",
            "alles" => self.fits,
            _ => matches!(self.grade(), "krass" | "gut"),
        }
    }

    pub fn url(&self) -> String {
        format!("https://www.kleinanzeigen.de{}", self.path)
    }

    pub fn reprice(&mut self, price: Option<u32>, vb: bool) {
        if self.price.zip(price).is_some_and(|(old, new)| new < old) {
            self.old_price = self.price;
            self.dropped = Some(when::now());
            // cheaper now: worth telling again
            self.alerted = false;
        }
        (self.price, self.vb) = (price, vb);
    }

    fn broken(&self) -> bool {
        self.details.iter().any(|(k, v)| k == "Zustand" && v.to_lowercase().contains("defekt")) || words::broken(&self.title, &self.text).is_some()
    }
}

#[derive(Serialize, Deserialize, Default)]
#[serde(default)]
struct Saved {
    settings: Settings,
    watches: Vec<Watch>,
    last_id: u32,
}

pub struct State {
    pub settings: Settings,
    pub watches: Vec<Watch>,
    last_id: u32,
    pub ads: HashMap<(u32, u64), Ad>,
    pub markets: HashMap<u32, Market>,
    /// The same with those that do not say whether they are 4K, for judging just them: most have none and cost far less.
    vague: HashMap<u32, Market>,
    pub rev: u64,
    dir: PathBuf,
    log: Option<fs::File>,
    pub last_scan: Option<i64>,
    pub blocked_until: Option<i64>,
    pub refusals: u32,
    pub offline: bool,
    /// Somebody takes a second look at the moment; what is still waiting for it is no deal yet.
    pub judged: bool,
    /// Local day and how often we looked on it.
    scans: (i64, u32),
    /// Models whose prices we asked for, and when.
    pub asked: HashMap<String, i64>,
    /// When each way of asking was last used, by search.
    pub looked: HashMap<(u32, usize), i64>,
    /// The last question that could have waited, and how many of them there were.
    pub spare: i64,
    pub spares: u32,
    /// When each wrong spelling is asked for again.
    pub typos: HashMap<(u32, String), i64>,
    /// How far the way through everything that already stands there has got.
    pub sweep: HashMap<u32, Sweep>,
}

impl State {
    pub fn load(dir: PathBuf) -> std::io::Result<State> {
        fs::create_dir_all(&dir)?;
        let saved: Saved = match fs::read(dir.join("magpie.json")) {
            Ok(b) => serde_json::from_slice(&b)?,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Saved::default(),
            Err(e) => return Err(e),
        };
        let mut s = State {
            settings: saved.settings, watches: saved.watches, last_id: saved.last_id, ads: HashMap::new(), markets: HashMap::new(), vague: HashMap::new(),
            // higher than anything an open page has seen before a restart
            rev: when::now() as u64, dir, log: None, last_scan: None, blocked_until: None, refusals: 0, offline: false, judged: false, scans: (0, 0),
            asked: HashMap::new(), looked: HashMap::new(), spare: 0, spares: 0, typos: HashMap::new(), sweep: HashMap::new(),
        };
        // a half-written last line (power cut) is skipped
        for line in fs::read_to_string(s.dir.join("ads.jsonl")).unwrap_or_default().lines() {
            if let Ok(ad) = serde_json::from_str::<Ad>(line) {
                s.ads.insert((ad.watch, ad.id), ad);
            }
        }
        // a newer magpie may judge differently; nothing is written before `tidy`
        for id in s.watches.iter().map(|w| w.id).collect::<Vec<_>>() {
            s.learn(id);
            s.rate_all(id);
        }
        s.tidy()?;
        Ok(s)
    }

    /// Forgets old ads and writes the file anew. At start and once a day.
    pub fn tidy(&mut self) -> std::io::Result<()> {
        let since = when::now() - KEEP_DAYS * 86_400;
        let ids: Vec<u32> = self.watches.iter().map(|w| w.id).collect();
        let kept = |a: &Ad| matches!(a.status.as_str(), "saved" | "contacted");
        self.ads.retain(|k, a| ids.contains(&k.0) && (a.t >= since || kept(a)));
        for id in ids {
            let mut mine: Vec<(bool, i64, u64)> = self.ads.values().filter(|a| a.watch == id && !kept(a)).map(|a| (a.fits, a.t, a.id)).collect();
            if mine.len() > KEEP_ADS {
                // what does not fit goes first, then what is oldest
                mine.sort_unstable();
                for (.., ad) in &mine[..mine.len() - KEEP_ADS] {
                    self.ads.remove(&(id, *ad));
                }
            }
            self.learn(id);
        }
        let mut out = Vec::new();
        for a in self.ads.values() {
            serde_json::to_writer(&mut out, a)?;
            out.push(b'\n');
        }
        self.log = None;
        self.replace("ads.jsonl", &out)?;
        self.log = Some(fs::OpenOptions::new().append(true).open(self.dir.join("ads.jsonl"))?);
        Ok(())
    }

    fn replace(&self, name: &str, data: &[u8]) -> std::io::Result<()> {
        let part = self.dir.join(format!("{name}.part"));
        let mut f = fs::File::create(&part)?;
        f.write_all(data)?;
        f.sync_all()?;
        drop(f);
        fs::rename(part, self.dir.join(name))
    }

    pub fn save(&mut self) {
        self.rev += 1;
        let s = Saved { settings: self.settings.clone(), watches: self.watches.clone(), last_id: self.last_id };
        if let Err(e) = serde_json::to_vec_pretty(&s).map_err(Into::into).and_then(|b| self.replace("magpie.json", &b)) {
            eprintln!("could not save: {e}");
        }
    }

    /// Keeps an ad, in memory and on disk.
    pub fn put(&mut self, ad: Ad) {
        self.rev += 1;
        if let Some(f) = &mut self.log
            && let Ok(mut line) = serde_json::to_vec(&ad)
        {
            line.push(b'\n');
            if let Err(e) = f.write_all(&line) {
                eprintln!("could not save an ad: {e}");
            }
        }
        self.ads.insert((ad.watch, ad.id), ad);
    }

    pub fn watch(&self, id: u32) -> Option<&Watch> {
        self.watches.iter().find(|w| w.id == id)
    }

    pub fn watch_mut(&mut self, id: u32) -> Option<&mut Watch> {
        self.watches.iter_mut().find(|w| w.id == id)
    }

    pub fn add_watch(&mut self, mut w: Watch) -> u32 {
        self.last_id += 1;
        w.id = self.last_id;
        w.created = when::now();
        self.watches.push(w);
        self.save();
        self.last_id
    }

    pub fn remove_watch(&mut self, id: u32) {
        self.watches.retain(|w| w.id != id);
        self.markets.remove(&id);
        self.vague.remove(&id);
        self.save();
        self.forget(id);
    }

    /// Another query: what was found so far belongs to the old one.
    pub fn forget(&mut self, id: u32) {
        self.ads.retain(|k, _| k.0 != id);
        self.looked.retain(|k, _| k.0 != id);
        self.typos.retain(|k, _| k.0 != id);
        self.sweep.remove(&id);
        if let Err(e) = self.tidy() {
            eprintln!("could not tidy up: {e}");
        }
    }

    // ---- the market

    fn sample(w: &Watch, a: &Ad, main: Option<u32>) -> Option<Sample> {
        // what is no such thing must not set its price
        if a.free || a.aside || something_else(w, a, main).is_some() {
            return None;
        }
        Some(Sample::new(a.id, &a.title, &a.text, a.category, a.price?, a.t, a.broken(), worth::is_screen(a.category, &w.query)))
    }

    /// Reads a search's prices from its ads again.
    pub fn learn(&mut self, id: u32) {
        let Some(w) = self.watch(id) else { return };
        let main = w.category.or_else(|| most(self.ads.values().filter(|a| a.watch == id).map(|a| a.category)));
        let (vague, sure): (Vec<_>, Vec<_>) = self.ads.values().filter(|a| a.watch == id).filter_map(|a| Some((vague(w, a), Self::sample(w, a, main)?))).partition(|x| x.0);
        let samples = |all: &[(bool, Sample)]| all.iter().map(|x| x.1.clone()).collect::<Vec<_>>();
        let mut both = samples(&vague);
        if w.must.iter().any(|m| is_4k(m)) {
            both.extend(samples(&sure));
        }
        self.markets.insert(id, Market::of(sure.into_iter().map(|x| x.1).collect()));
        self.vague.insert(id, Market::of(both));
    }

    /// The shelf the thing usually stands on: chosen, or where more than half of the ads are.
    pub fn category(&self, w: &Watch) -> Option<u32> {
        if w.category.is_some() {
            return w.category;
        }
        most(self.markets.get(&w.id)?.samples.iter().map(|s| s.category))
    }

    /// Where bargains are: from almost nothing to well below what most cost. None while the prices are not known.
    pub fn cheap(&self, w: &Watch) -> Option<(u32, u32)> {
        let (_, median, _, high, _) = self.markets.get(&w.id)?.overview(self.category(w)).filter(|o| o.0 >= LEARNED)?;
        let to = (f64::from(median) * 0.7).max(f64::from(high) * 0.6) as u32;
        let to = to.min(w.price_max.unwrap_or(u32::MAX));
        let from = (median / 16).max(w.price_min.unwrap_or(1)).max(1);
        (to >= 10 && to > from).then_some((from, to))
    }

    /// The way through everything within reach, and through what is cheap further away.
    pub fn plan(&self, w: &Watch) -> Sweep {
        let c = self.category(w);
        let cheap = self.cheap(w);
        // whatever costs more than nearly all others is no bargain
        let high = self.markets.get(&w.id).and_then(|m| m.overview(c)).filter(|o| o.0 >= LEARNED).map(|o| o.3);
        let states = w.radius_km.map(|r| geo::states(&self.settings.plz, r)).unwrap_or_default();
        let range = w.price_max.or(high).map(|to| (w.price_min.or(cheap.map(|c| c.0)).unwrap_or(1).max(1), to)).filter(|r| r.1 >= r.0);
        let near = range.filter(|_| !states.is_empty()).map(|r| (states.as_slice(), r));
        let mut sweep = Sweep::plan(&words::phrasings(&w.query), c.is_some(), near, cheap.filter(|_| w.shipping || near.is_none()));
        sweep.first = w.swept == 0;
        sweep
    }

    /// Can it be had: close enough, or sent?
    pub fn reachable(&self, w: &Watch, plz: &str, sent: bool) -> bool {
        w.shipping && sent || w.radius_km.zip(geo::km(&self.settings.plz, plz)).is_none_or(|(max, km)| km <= max)
    }

    pub fn scanned(&mut self) {
        let now = when::now();
        let day = when::day(now);
        self.scans = (day, if self.scans.0 == day { self.scans.1 + 1 } else { 1 });
        self.last_scan = Some(now);
    }

    /// Everything on a result page: new ads and changed prices. Returns the ones to look at.
    /// `aside`: only cheap ones were asked for.
    pub fn take(&mut self, id: u32, found: Vec<site::Found>, aside: bool) -> Vec<u64> {
        let now = when::now();
        let (mut fresh, mut known) = (Vec::new(), Vec::new());
        // the last hour before the search was set up still is news
        let since = self.watch(id).map_or(0, |w| w.created) - 3600;
        for f in found {
            let price = f.price.euro.filter(|p| *p > 0);
            // seen again among all the others: now it counts for the market
            if !aside
                && let Some(a) = self.ads.get_mut(&(id, f.id)).filter(|a| a.aside)
            {
                a.aside = false;
                known.push(f.id);
            }
            match self.ads.get(&(id, f.id)) {
                Some(old) if old.price == price || price.is_none() => continue,
                Some(old) => {
                    let mut ad = old.clone();
                    ad.reprice(price, f.price.vb);
                    ad.gone = false;
                    self.ads.insert((id, f.id), ad);
                }
                None => {
                    self.ads.insert((id, f.id), Ad {
                        watch: id, id: f.id, path: f.path, category: f.category, title: f.title, text: f.text.chars().take(600).collect(), image: f.image,
                        price, old_price: f.old_price, vb: f.price.vb, free: f.price.free, shipping: f.shipping, direct_buy: f.direct_buy, wanted: f.wanted,
                        plz: f.plz, place: f.place, t: f.t.unwrap_or(now), seen: now, status: "new".into(), old_news: f.t.is_some_and(|t| t < since), aside, ..Ad::default()
                    });
                }
            }
            fresh.push(f.id);
        }
        // first all prices, then the verdicts: the ads of one page know each other
        for ad in fresh.iter().chain(&known) {
            let s = self.watch(id).zip(self.ads.get(&(id, *ad))).and_then(|(w, a)| Some((Self::sample(w, a, self.category(w))?, sharp_only(w, a), vague(w, a))));
            if let Some((s, sharp, vague)) = s {
                if sharp {
                    self.vague.entry(id).or_default().add(s.clone());
                }
                if !vague {
                    self.markets.entry(id).or_default().add(s);
                }
            }
        }
        for ad in &fresh {
            self.rate(id, *ad);
        }
        fresh
    }

    pub fn rate_all(&mut self, id: u32) {
        let ids: Vec<u64> = self.ads.values().filter(|a| a.watch == id).map(|a| a.id).collect();
        for ad in ids {
            self.rate(id, ad);
        }
    }

    /// Makes up its mind about one ad.
    pub fn rate(&mut self, id: u32, ad: u64) {
        let Some(mut a) = self.ads.get(&(id, ad)).cloned() else { return };
        let Some(w) = self.watch(id) else { return };
        let now = when::now();
        a.reasons.clear();
        let ai = self.seen(&a).cloned();
        let verdict = fits(w, &a, self.km(&a), self.category(w)).and_then(|v| match &ai {
            Some(l) if l.rejects(w) => Err(format!("{}{}", eye::SAYS, l.line)),
            _ => Ok(v),
        });
        a.fits = verdict.is_ok();
        a.slip = verdict.as_ref().ok().and_then(|_| slip(w, &a, self.category(w)));
        a.out = verdict.as_ref().err().cloned();

        // "1 €" with the real price in the text
        let asked = match a.price {
            None if a.free => Some(0),
            // "VB" above, "300 €" below
            None => risk::real_price(&a.text, 0),
            Some(p) => match risk::real_price(&a.text, p) {
                Some(real) => {
                    a.reasons.push((false, format!("Im Text stehen {real} € statt {p} €")));
                    Some(real)
                }
                None if p <= 2 => {
                    a.reasons.push((false, "Der Preis ist nur ein Platzhalter".into()));
                    None
                }
                None => Some(p),
            },
        };
        let me = Sample::new(a.id, &a.title, &a.text, a.category, asked.unwrap_or(0), a.t, a.broken(), worth::is_screen(a.category, &w.query));
        let market = if vague(w, &a) && !ai.as_ref().is_some_and(eye::Look::confirms) { self.vague.get(&id) } else { self.markets.get(&id) };
        let mut guess = market.and_then(|m| m.worth(&me, now));
        // games, docks and brushes stand on another shelf and cost a fraction of the thing
        let main = self.category(w).filter(|c| *c != a.category);
        let usual = main.and_then(|c| market?.overview(Some(c))).map(|o| f64::from(o.1));
        let small = usual.zip(guess.as_ref()).zip(asked).is_some_and(|((u, g), p)| g.fair < 0.35 * u && f64::from(p) < 0.2 * u);
        let flaw = words::flaw(&a.title, &a.text).filter(|_| !me.broken);
        if let Some((what, left)) = flaw {
            if let Some(g) = &mut guess {
                (g.fair, g.low, g.high) = (g.fair * left, g.low * left, g.high * left);
            }
            if left < 0.95 {
                a.reasons.push((false, if left < 0.6 { format!("Makel im Text: {what}. Marktpreis dafür halbiert") } else { format!("Im Text: {what}") }));
            }
        }
        a.score = 0.0;
        (a.fair, a.low, a.high, a.basis, a.confidence) = (None, None, None, 0.0, 0.0);
        a.similar.clear();
        if let Some(g) = guess {
            if let Some(p) = asked {
                a.score = worth::score(f64::from(p), &g) * verdict.as_ref().map_or(0.0, |v| *v) * if small { 0.4 } else { 1.0 };
            }
            (a.fair, a.low, a.high, a.basis, a.confidence) = (Some(g.fair), Some(g.low), Some(g.high), g.basis, g.confidence);
            a.similar = g.similar;
        }
        if a.score > 0.0 {
            a.score += if a.vb { 3.0 } else { 0.0 } + if a.old_price.is_some() { 4.0 } else { 0.0 };
            if now - a.t > 4 * 86_400 {
                // a real bargain would be gone by now
                a.score -= 8.0;
            }
            a.score = a.score.clamp(0.0, 100.0);
        }
        let off = asked.zip(a.fair).map(|(p, f)| 1.0 - f64::from(p) / f);
        if let Some(o) = off
            && o >= 0.08
            && !a.free
        {
            let how = if a.confidence < 0.4 { "Geschätzt " } else { "" };
            a.reasons.push((true, format!("{how}{:.0} % unter vergleichbaren Anzeigen", o * 100.0)));
        }
        // almost nothing for a lot is mostly something else: a part, a box, a typing error
        if off.is_some_and(|o| o > 0.75) && !a.free && a.confidence < 0.5 && a.score > 0.0 {
            a.score = a.score.min(60.0);
            a.reasons.push((false, "Extrem billig: vielleicht nur ein Teil davon".into()));
        }
        if a.free {
            a.reasons.push((true, "Wird verschenkt".into()));
        }
        if let Some(own) = &a.slip {
            a.reasons.push((true, format!("Falsch geschrieben („{own}“): das finden nur wenige")));
        }
        if a.back.is_some() {
            a.reasons.push((true, "War reserviert und ist wieder frei".into()));
        }
        if let Some(o) = a.old_price {
            a.reasons.push((true, format!("Preis gesenkt, vorher {o} €")));
        }
        if a.confidence < 0.4 && a.fair.is_some() {
            a.reasons.push((false, "Wenig Vergleichbares, der Marktpreis ist unsicher".into()));
        }

        // one text in several towns: the classic of stolen ads
        let copies: HashSet<&str> = if a.text.len() > 80 {
            self.ads.values().filter(|b| b.id != a.id && b.plz != a.plz && b.title == a.title && b.text.get(..80) == a.text.get(..80)).map(|b| b.plz.as_str()).collect()
        } else {
            HashSet::new()
        };
        let detail = a.seller.as_ref().map(|s| site::Detail {
            text: a.text.clone(), pictures: a.pictures, direct_buy: a.direct_buy, since: s.since.clone(), badges: s.badges.clone(), commercial: s.commercial,
            ..site::Detail::default()
        });
        let r = risk::look(&risk::Input {
            title: &a.title, text: &a.text, price: a.price, off, fair: a.fair, detail: detail.as_ref(), picture: a.image.is_some(), shipping: a.shipping,
            copies: copies.len(), now,
        });
        a.risk = r.points;
        a.reasons.extend(r.reasons);
        if let Some(l) = ai {
            // it may warn of fraud, but it never gives the all-clear: the seller has a hand in what it reads
            if l.fraud() {
                a.risk = a.risk.max(risk::HIGH);
            }
            if a.fits && asked.is_some() {
                a.score = l.weigh(a.score, a.confidence, a.risk < risk::WATCH).clamp(0.0, 100.0);
            }
            a.reasons.insert(0, (l.verdict == "good", format!("{}{}", eye::SAYS, l.line)));
            if !l.ask.is_empty() && a.out.is_none() {
                a.reasons.push((false, format!("Frag nach: {}", l.ask)));
            }
        }
        // must be 4K, but nothing says so: then only the second look can vouch for it
        if a.checked.is_some() && a.fits && self.watch(id).is_some_and(|w| sharp_only(w, &a)) && words::uhd(&a.title, &a.text).is_none() {
            a.reasons.push((false, "4K steht nirgends".into()));
            if self.seen(&a).is_some_and(|l| l.points.is_none_or(|p| p < 7)) {
                a.score = a.score.min(25.0);
            }
        }
        self.put(a);
    }

    /// The model's look at the ad as it is now.
    pub fn seen<'a>(&self, a: &'a Ad) -> Option<&'a eye::Look> {
        a.ai.as_ref().filter(|l| self.watch(a.watch).is_some_and(|w| l.mark == eye::mark(w, a)))
    }

    pub fn km(&self, a: &Ad) -> Option<u32> {
        geo::km(&self.settings.plz, &a.plz)
    }

    /// The same offer was told lately: found by another search, or put in again under a new number.
    pub fn told_before(&self, a: &Ad) -> bool {
        let told = |b: &&Ad| b.alerted || b.tell;
        self.ads.values().filter(told).any(|b| {
            if b.id == a.id { b.watch != a.watch && b.price <= a.price } else { b.title == a.title && b.plz == a.plz && b.price <= a.price && a.t - b.t < 7 * 86_400 }
        })
    }

    // ---- as the page sees it

    pub fn offers(&self, a: &Ad) -> Vec<offer::Offer> {
        let reach = self.watch(a.watch).and_then(|w| w.radius_km).unwrap_or(60);
        offer::offers(&offer::Input {
            id: a.id, title: &a.title, price: a.price, vb: a.vb, free: a.free, fair: a.fair, score: a.score, days: (when::now() - a.t) / 86_400,
            lowered: a.old_price.is_some(), near: self.km(a).is_some_and(|k| k <= reach), shipping: a.shipping,
            seller: a.seller.as_ref().map_or("", |s| &s.name), me: &self.settings.name, pickup: &self.settings.pickup,
        })
    }

    pub fn deal(&self, a: &Ad) -> Value {
        let whole = |x: Option<f64>| x.map(|x| x.round() as u32);
        let similar: Vec<Value> = a.similar.iter().filter_map(|i| self.ads.get(&(a.watch, *i))).map(|b| json!({"title": b.title, "price": b.price, "t": b.t})).collect();
        let offers: Vec<Value> = self.offers(a).iter().map(|o| json!({"kind": o.kind, "price": o.price, "text": o.text, "recommended": o.recommended})).collect();
        let reasons: Vec<Value> = a.reasons.iter().map(|(good, text)| json!({"good": good, "text": text})).collect();
        let off = a.fair.zip(a.price.or(a.free.then_some(0))).map(|(f, p)| 1.0 - f64::from(p) / f);
        let mut v = json!({
            "id": a.id, "watch": a.watch, "title": a.title, "text": a.text, "price": a.price, "old_price": a.old_price, "vb": a.vb, "free": a.free,
            "shipping": a.shipping, "direct_buy": a.direct_buy, "plz": a.plz, "place": a.place, "km": self.km(a), "t": a.t, "seen": a.seen, "url": a.url(),
            "image": a.image, "fair": whole(a.fair), "low": whole(a.low), "high": whole(a.high), "off": off, "score": a.score.round() as u32,
            "grade": a.grade(), "basis": a.basis.round() as u32, "confidence": a.confidence, "risk": a.risk,
            "risk_level": if a.risk >= risk::HIGH { "high" } else if a.risk >= risk::WATCH { "watch" } else { "low" },
            "reasons": reasons, "seller": a.seller, "status": a.status, "sent": a.sent, "said": a.said, "gone": a.gone, "out": a.out, "alerted": a.alerted, "news": a.alerted || a.tell, "why": self.why(a), "offers": offers, "similar": similar,
        });
        v["ai"] = self.seen(a).map(|l| json!({"verdict": l.verdict, "problem": l.problem, "line": l.line, "ask": l.ask, "by": eye::name(&l.by), "points": l.points, "used": l.used})).into();
        v
    }

    /// Far below what it usually costs, still to be had, and whoever takes the second look has seen it.
    fn gem(&self, a: &Ad) -> bool {
        a.grade() == "krass" && a.status != "hidden" && !a.gone && a.risk < risk::HIGH && (!self.judged || self.seen(a).is_some())
    }

    /// Belongs on the list of deals. With a second look that is only what it found good: "cheap" alone is mostly old stuff.
    fn listed(&self, a: &Ad) -> bool {
        a.fits && a.score >= OK && a.status != "hidden" && !a.gone && (!self.judged || self.seen(a).is_some_and(|l| l.points.is_none_or(|p| p >= 6)))
    }

    /// Looks like a deal, but nobody has looked at it yet.
    fn waits(&self, a: &Ad) -> bool {
        self.judged && a.fits && a.score >= OK && a.status != "hidden" && !a.gone && self.seen(a).is_none()
    }

    /// How far up the list. What nobody has looked at comes after everything that somebody has.
    fn rank(&self, a: &Ad) -> f64 {
        if self.judged && a.out.is_none() && self.seen(a).is_none() { a.score / 2.0 - 100.0 } else { a.score }
    }

    /// In one line: what puts it where it is.
    fn why(&self, a: &Ad) -> String {
        let look = self.seen(a);
        // the same choice as on the page: where there is little to compare with, the model knows better
        let usual = look.and_then(|l| l.used).filter(|_| a.confidence < 0.4).map(f64::from).or(a.fair);
        let mut out = Vec::new();
        match look.and_then(|l| l.points) {
            Some(p) => out.push(format!("KI {p} von 10")),
            None if self.judged && look.is_none() => out.push("noch nicht von der KI geprüft".into()),
            None => {}
        }
        if let Some((p, u)) = a.price.or(a.free.then_some(0)).map(f64::from).zip(usual) {
            out.push(if p < 0.95 * u { format!("{:.0} € ({:.0} %) unter üblich", u - p, 100.0 * (u - p) / u) } else { "normaler Preis".into() });
        }
        if a.risk >= risk::WATCH {
            out.push("beim Verkäufer genau hinsehen".into());
        }
        out.join(" · ")
    }

    pub fn gems(&self) -> usize {
        self.ads.values().filter(|a| self.gem(a)).map(|a| a.id).collect::<HashSet<_>>().len()
    }

    pub fn deals(&self, watch: Option<u32>, view: &str, best: bool, limit: usize) -> Value {
        let now = when::now();
        let wanted = |a: &&Ad| match view {
            "saved" => matches!(a.status.as_str(), "saved" | "contacted"),
            "krass" => self.gem(a),
            "top" => a.fits && a.status != "hidden" && !a.gone && a.risk < risk::HIGH && (a.price.is_some() || a.free),
            "all" => a.fits && a.status != "hidden",
            // what a rule threw out although the price is low: to see that nothing good is among it
            "out" => a.out.is_some() && !a.wanted && !a.gone && a.status != "hidden" && now - a.t < 7 * 86_400
                && (a.out.as_ref().is_some_and(|o| o.starts_with(eye::SAYS)) || a.fair.zip(a.price).is_some_and(|(f, p)| (0.2 * f..0.7 * f).contains(&f64::from(p)))),
            _ => self.listed(a),
        };
        let mut v: Vec<&Ad> = self.ads.values().filter(|a| watch.is_none_or(|w| w == a.watch)).filter(wanted).collect();
        v.sort_by_key(|a| (std::cmp::Reverse(a.t), std::cmp::Reverse(a.id), a.watch));
        // one ad found by two searches is one deal
        let mut seen = HashSet::new();
        if best {
            v.sort_by(|a, b| self.rank(b).total_cmp(&self.rank(a)));
        }
        let mut limit = limit;
        if view == "top" {
            // a doubtful seller has to be much better to get up here; equals are parted by points, then by what is saved
            let key = |a: &Ad| {
                let points = self.seen(a).and_then(|l| l.points).unwrap_or(0);
                let saved = a.price.zip(a.fair).map_or(0.0, |(p, f)| 1.0 - f64::from(p) / f);
                self.rank(a) - if a.risk >= risk::WATCH { 30.0 } else { 0.0 } + f64::from(points) / 10.0 + saved / 10.0
            };
            v.sort_by(|a, b| key(b).total_cmp(&key(a)));
            // the same thing put in twice takes one place only
            let mut titles = HashSet::new();
            v.retain(|a| titles.insert((words::tokens(&a.title), a.price, &a.plz)));
            limit = limit.min(3);
        }
        v.retain(|a| seen.insert(a.id));
        json!({"deals": v.into_iter().take(limit).map(|a| self.deal(a)).collect::<Vec<_>>()})
    }

    pub fn watch_view(&self, w: &Watch) -> Value {
        let empty = Market::default();
        let m = self.markets.get(&w.id).unwrap_or(&empty);
        let shelves = shelves(m.samples.iter().map(|s| s.category));
        let day = when::day(when::now());
        let (mut today, mut hits, mut waiting) = (0, 0, 0);
        for a in self.ads.values().filter(|a| a.watch == w.id && a.fits) {
            today += u32::from(when::day(a.t) == day);
            hits += u32::from(self.listed(a));
            waiting += u32::from(self.waits(a));
        }
        let market = m.overview(self.category(w)).map(|(n, median, low, high, all)| json!({"n": n, "median": median, "low": low, "high": high, "hist": hist(&all)}));
        json!({
            "id": w.id, "name": w.name, "query": w.query, "active": w.active, "must": w.must, "not": w.not, "price_min": w.price_min, "price_max": w.price_max,
            "radius_km": w.radius_km, "shipping": w.shipping, "defects": w.defects, "commercial": w.commercial, "level": w.level, "wish": w.wish,
            "category": w.category.map(|c| json!({"id": c, "name": category_name(c)})), "categories": shelves, "every_s": w.every, "last_scan": w.last,
            "next_scan": w.active.then_some(w.next), "learning": m.samples.len() < LEARNED, "error": null, "market": market, "today": today, "hits": hits, "waiting": waiting,
            "created": w.created, "swept": (w.swept > 0).then_some(w.swept),
            "sweep": self.sweep.get(&w.id).filter(|x| x.step().is_some() && x.places > 0).map(|x| json!({"places": x.places, "left": x.left(), "read": x.read})),
        })
    }

    pub fn view(&self) -> Value {
        let now = when::now();
        let next = self.watches.iter().filter(|w| w.active).map(|w| w.next).min();
        let (state, line) = match self.blocked_until.filter(|b| *b > now) {
            Some(_) if self.refusals >= 3 => ("blocked", "Kleinanzeigen lässt gerade nichts durch. Ich warte."),
            Some(_) => ("slow", "Kleinanzeigen bremst. Ich mache eine Pause."),
            None if self.offline => ("offline", "Keine Verbindung zu Kleinanzeigen."),
            None if next.is_none() => ("idle", "Keine aktive Suche."),
            None => ("ok", "Alles läuft."),
        };
        let day = when::day(now);
        let scans = if self.scans.0 == day { self.scans.1 } else { 0 };
        let ads = self.ads.values().filter(|a| when::day(a.seen) == day).count();
        json!({
            "now": now, "rev": self.rev, "krass": self.gems(),
            "status": {"state": state, "line": line, "last_scan": self.last_scan, "next_scan": next, "scans_today": scans, "ads_today": ads,
                "blocked_until": self.blocked_until.filter(|b| *b > now)},
            "settings": self.settings, "watches": self.watches.iter().map(|w| self.watch_view(w)).collect::<Vec<_>>(),
        })
    }
}

/// The category more than half of the ads are in.
fn most(all: impl Iterator<Item = u32>) -> Option<u32> {
    let mut n: HashMap<u32, usize> = HashMap::new();
    for c in all {
        *n.entry(c).or_default() += 1;
    }
    let sum: usize = n.values().sum();
    let (c, most) = n.into_iter().max_by_key(|x| x.1)?;
    (most * 2 > sum && most >= 5).then_some(c)
}

/// Whole vehicles, homes, jobs, courses and services: whoever looks for a thing does not mean these.
fn no_thing(c: u32) -> bool {
    matches!(c, 102..=125 | 195..=208 | 211 | 216 | 220 | 226 | 231 | 233 | 235..=239 | 270 | 271 | 274..=277 | 280 | 288..=298 | 305)
}

/// "4K" among the words that must be there: a television hardly ever says that it has none, so its model is asked.
fn sharp_only(w: &Watch, a: &Ad) -> bool {
    a.category == 175 && w.must.iter().any(|m| is_4k(m))
}

/// Must be 4K, and does not say that it is.
fn vague(w: &Watch, a: &Ad) -> bool {
    sharp_only(w, a) && words::uhd(&a.title, &a.text) != Some(true)
}

fn is_4k(word: &str) -> bool {
    matches!(word.to_lowercase().as_str(), "4k" | "uhd")
}

/// Searched, rented out, an accessory, another version, or a car that happens to have "5" and "PS".
fn something_else(w: &Watch, a: &Ad, main: Option<u32>) -> Option<String> {
    if a.wanted || words::wanted(&a.title) {
        return Some("Ein Gesuch".into());
    }
    if words::swap_or_rent(&a.title) {
        return Some("Tausch, Miete oder Reparatur".into());
    }
    if let Some(part) = words::accessory(&a.title, &w.query) {
        return Some(format!("Nur Zubehör oder ein Teil („{part}“)"));
    }
    if let Some(other) = words::neighbour(&a.title, &w.query) {
        return Some(format!("Etwas anderes („{other}“)"));
    }
    if sharp_only(w, a) && words::uhd(&a.title, &a.text) == Some(false) {
        return Some("Kein 4K".into());
    }
    if words::part_for(&a.text, &w.query) {
        return Some("Nur Zubehör oder ein Teil, sagt der Text".into());
    }
    if words::other_version(words::without_denied(&a.title, &w.query), &w.query) {
        return Some("Eine andere Version".into());
    }
    // the form says "Art: Zubehör"
    if words::asks_whole(&w.query) && a.details.iter().any(|d| d.0 == "Art" && (d.1 == "Zubehör" || d.1.starts_with("Weiteres") && d.1.contains("ubehör"))) {
        return Some("Als Zubehör eingestellt".into());
    }
    // things do get put on the wrong shelf, and those are the best finds: then the title has to say it outright
    let title = words::tokens(&a.title);
    let alien = no_thing(a.category) && !main.is_some_and(no_thing) && w.category != Some(a.category)
        && !words::ways(&w.query, false).iter().any(|way| way.iter().all(|x| words::says(&title, "", x)));
    alien.then(|| format!("Steht unter {}", category_name(a.category)))
}

/// The wrong spelling that is the only way to this ad.
fn slip(w: &Watch, a: &Ad, main: Option<u32>) -> Option<String> {
    let all = words::tokens(&format!("{} {}", a.title, a.text));
    let glued = all.concat();
    let ways = words::ways(&w.query, false);
    if ways.iter().any(|way| way.iter().all(|q| words::says(&all, "", q) || words::synonyms(q).iter().any(|s| words::says(&all, &glued, s)))) {
        return None;
    }
    let title = words::tokens(&a.title);
    // German words the site puts together itself, names it does not: "Kaffee-Vollautomat" is found, "Play Station" is not
    let found_anyway = |q: &str, own: &str| own.contains(' ') && !["iphone", "playstation", "thinkpad", "macbook"].iter().any(|n| q.starts_with(n));
    ways.iter().flatten().find_map(|q| words::misspelt(&title, q, main == Some(a.category)).filter(|own| !found_anyway(q, own)))
}

/// Why it does not belong here. Otherwise 1, or less while a word may still stand in the part of the text we have not read.
fn fits(w: &Watch, a: &Ad, km: Option<u32>, main: Option<u32>) -> Result<f64, String> {
    if let Some(why) = something_else(w, a, main) {
        return Err(why);
    }
    if !w.defects && a.broken() {
        return Err(words::broken(&a.title, &a.text).map_or("Defekt".into(), |b| format!("Defekt („{b}“)")));
    }
    if !w.commercial && a.seller.as_ref().is_some_and(|s| s.commercial) {
        return Err("Gewerblicher Anbieter".into());
    }
    if a.price.is_some_and(|p| w.price_max.is_some_and(|m| p > m) || w.price_min.is_some_and(|m| p < m)) {
        return Err("Außerhalb deiner Preisgrenzen".into());
    }
    let shelf = |c: u32| c == a.category || a.category == GIVEAWAY;
    if w.category.is_some_and(|c| !shelf(c)) {
        return Err(format!("Steht unter {}", category_name(a.category)));
    }
    let far = w.radius_km.zip(km).is_some_and(|(max, km)| km > max);
    if far && !(w.shipping && a.shipping) {
        return Err("Zu weit weg, kein Versand".into());
    }
    // "Typ: Rennräder", "Modell: iPhone 14": what the form says counts as said
    let form: Vec<&str> = a.details.iter().map(|d| d.1.as_str()).collect();
    let mut all = words::tokens(&format!("{} {} {}", a.title, a.text, form.join(" ")));
    all.iter_mut().filter(|w| w.ends_with("raeder")).for_each(|w| w.replace_range(w.len() - 6.., "rad"));
    let glued = all.concat();
    let title = words::tokens(&a.title);
    // several words forbid only when all of them are there
    if let Some(n) = w.not.iter().find(|n| {
        // "titel:mtb": sellers tell in the text what else they ride
        let (n, place) = n.strip_prefix("titel:").map_or((n.as_str(), &all), |n| (n, &title));
        let n = words::tokens(n);
        !n.is_empty() && n.iter().all(|x| place.contains(x))
    }) {
        return Err(format!("Enthält „{n}“"));
    }
    let screen = worth::is_screen(a.category, &w.query);
    let inches = words::inches(&a.title, screen);
    // another size or storage said openly needs no second look
    let differs = |mine: Option<u32>, theirs: Option<u32>| mine.zip(theirs).is_some_and(|(m, t)| m != t);
    if differs(words::inches(&w.query, screen), inches) || differs(words::storage(&w.query), words::storage(&a.title)) {
        return Err("Andere Größe oder anderer Speicher".into());
    }
    let at_home = main.is_none_or(shelf);
    let there = |word: &str| {
        words::says(&all, &glued, word) || words::misspelt(&all, word, at_home).is_some() || word.parse().is_ok_and(|n: u32| inches == Some(n)) || words::synonyms(word).iter().any(|s| words::says(&all, &glued, s))
    };
    // "Fernseher" on the television shelf needs no such word in the ad
    let given = |q: &str| main == Some(a.category) && !words::synonyms(q).is_empty() && !words::electric(q);
    let lacks = |way: &Vec<String>| way.iter().filter(|q| !matches!(q.as_str(), "zoll" | "gb" | "und" | "mit" | "fuer") && !given(q) && !there(q)).count();
    let missing = words::ways(&w.query, at_home).iter().map(lacks).min().unwrap_or(0) + w.must.iter().filter(|m| !(is_4k(m) && a.category == 175) && !there(m)).count();
    if missing > 0 && a.checked.is_some() {
        return Err("Deine Suchwörter fehlen".into());
    }
    Ok(if at_home { 1.0 } else { 0.7 } * if missing > 0 { 0.75 } else { 1.0 })
}

/// The commonest categories with their names, most ads first.
pub fn shelves(all: impl Iterator<Item = u32>) -> Vec<Value> {
    let mut n: HashMap<u32, usize> = HashMap::new();
    for c in all {
        *n.entry(c).or_default() += 1;
    }
    let mut n: Vec<(u32, usize)> = n.into_iter().collect();
    n.sort_by_key(|x| (std::cmp::Reverse(x.1), x.0));
    n.iter().take(6).map(|(c, n)| json!({"id": c, "name": category_name(*c), "n": n})).collect()
}

/// Up to 14 even steps from the cheapest to the 95 % mark.
pub fn hist(sorted: &[u32]) -> Vec<Value> {
    let (Some(first), Some(top)) = (sorted.first(), sorted.get(sorted.len().saturating_sub(1) * 95 / 100)) else { return vec![] };
    let steps = [1, 2, 5, 10, 20, 25, 50, 100, 200, 250, 500, 1000, 2000, 5000, 10_000];
    let step = steps.into_iter().find(|s| (top - first) / s < 13).unwrap_or(100_000);
    let from = first / step;
    (from..=top / step).map(|i| {
        let (a, b) = (i * step, (i + 1) * step);
        json!({"from": a, "to": b, "n": sorted.iter().filter(|p| (a..b).contains(p)).count()})
    }).collect()
}

pub fn category_name(c: u32) -> String {
    include_str!("../assets/categories.txt").lines().filter_map(|l| l.split_once(' ')).find(|(id, _)| id.parse() == Ok(c)).map_or_else(|| format!("Kategorie {c}"), |(_, n)| n.into())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn found(id: u64, title: &str, price: u32) -> site::Found {
        site::Found {
            id, path: format!("/s-anzeige/x/{id}-175-1"), category: 175, title: title.into(), text: "Läuft einwandfrei, wegen Umzug abzugeben".into(),
            price: site::Price { euro: Some(price), vb: true, free: false }, plz: "10115".into(), t: Some(when::now()),
            image: Some("https://img.kleinanzeigen.de/x".into()), ..Default::default()
        }
    }

    #[test]
    fn belongs_or_not() {
        let w = Watch { query: "playstation 5".into(), ..Watch::default() };
        let ad = |title: &str, category| Ad { title: title.into(), category, price: Some(200), checked: Some(1), ..Ad::default() };
        for (title, category, want) in [
            ("PS5 Disc Edition", 279, true), ("Playstation 5 Slim", 279, true), ("PS 5 mit Controller", 279, true), ("PS5 wie neu", 305, true), ("PlayStation 4 mit 5 Spielen", 279, false),
            ("VW Tiguan 190 PS 5 Türen", 216, false), ("VW Golf 5 75PS", 216, false), ("Nintendo Switch", 279, false),
        ] {
            assert_eq!(fits(&w, &ad(title, category), None, Some(279)).is_ok(), want, "{title}");
        }
        let bikes = Watch { query: "rennrad".into(), ..Watch::default() };
        let mut trek = ad("Trek Domane AL5", 217);
        assert!(fits(&bikes, &trek, None, Some(217)).is_err());
        trek.details = vec![("Typ".into(), "Rennräder".into())];
        assert!(fits(&bikes, &trek, None, Some(217)).is_ok());
        trek.details.push(("Art".into(), "Zubehör".into()));
        assert!(fits(&bikes, &trek, None, Some(217)).is_err());
        let car = Watch { query: "auto".into(), ..Watch::default() };
        assert!(something_else(&car, &ad("VW Polo", 216), Some(216)).is_none());
    }

    #[test]
    fn what_does_not_say_4k_is_compared_with_its_like() {
        let dir = std::env::temp_dir().join(format!("magpie-sharp-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let mut s = State::load(dir.clone()).unwrap();
        let id = s.add_watch(Watch { query: "fernseher".into(), must: vec!["4K".into()], ..Watch::default() });
        let mut page: Vec<_> = (0..20).map(|i| found(100 + i, "LG Fernseher 55 Zoll 4K", 300 + i as u32)).collect();
        page.extend((0..40).map(|i| found(200 + i, "LG Fernseher 55 Zoll", 80 + i as u32)));
        page.push(found(1, "LG Fernseher 55 Zoll Full HD", 60));
        for again in [false, true] {
            if again {
                s.learn(id);
                s.rate_all(id);
            } else {
                s.take(id, page.clone(), false);
            }
            let fair = |ad| s.ads[&(id, ad)].fair.unwrap();
            assert_eq!((s.markets[&id].samples.len(), s.vague[&id].samples.len()), (20, 60));
            assert!(fair(105) > 250.0 && fair(205) < 200.0, "{} {}", fair(105), fair(205));
        }
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn from_page_to_verdict_and_back_from_disk() {
        let dir = std::env::temp_dir().join(format!("magpie-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let mut s = State::load(dir.clone()).unwrap();
        s.settings.plz = "10117".into();
        let id = s.add_watch(Watch { query: "fernseher 55".into(), name: "TV".into(), radius_km: Some(50), ..Watch::default() });
        let mut page: Vec<_> = (0..30).map(|i| found(100 + i, "Samsung Fernseher 55 Zoll", 300 + i as u32 * 4)).collect();
        page.push(found(1, "Samsung Smart TV 55 Zoll", 130));
        page.push(found(2, "Samsung Fernseher 55 Zoll defekt", 40));
        page.push(found(3, "Wandhalterung für Fernseher 55 Zoll", 10));
        page.push(found(4, "Samsung Fernseher 32 Zoll", 40));
        s.take(id, page, false);
        let grade = |s: &State, ad| s.ads[&(id, ad)].grade();
        assert_eq!(["krass", "normal", "normal", "normal", "normal"], [1, 2, 3, 4, 110].map(|a| grade(&s, a)), "{}", s.ads[&(id, 1)].score);
        // the price of one drops
        assert_eq!(s.take(id, vec![found(110, "Samsung Fernseher 55 Zoll", 150)], false), [110]);
        assert_eq!((grade(&s, 110), s.ads[&(id, 110)].old_price), ("krass", Some(340)));
        assert!(s.take(id, vec![found(110, "Samsung Fernseher 55 Zoll", 150)], false).is_empty());
        s.settings.name = "Alex".into();
        s.save();
        drop(s);
        let s = State::load(dir.clone()).unwrap();
        assert_eq!((s.ads.len(), s.settings.name.as_str(), grade(&s, 110)), (34, "Alex", "krass"));
        assert_eq!(s.deals(None, "deals", false, 9)["deals"].as_array().unwrap().len(), 2);
        fs::remove_dir_all(dir).unwrap();
    }
}

/// How good are the prices? `MAGPIE_BENCH=<data folder> cargo test --release bench -- --ignored --nocapture`
#[cfg(test)]
mod bench {
    use super::*;

    #[test]
    #[ignore]
    fn bench() {
        let dir = std::env::var("MAGPIE_BENCH").unwrap();
        let saved: Saved = serde_json::from_slice(&fs::read(format!("{dir}/magpie.json")).unwrap()).unwrap();
        let mut ads: HashMap<(u32, u64), Ad> = HashMap::new();
        for line in fs::read_to_string(format!("{dir}/ads.jsonl")).unwrap().lines() {
            if let Ok(a) = serde_json::from_str::<Ad>(line) {
                ads.insert((a.watch, a.id), a);
            }
        }
        let at = |v: &mut Vec<f64>, q: f64| {
            v.sort_by(f64::total_cmp);
            v.get((v.len().max(1) - 1) * (q * 100.0) as usize / 100).copied().unwrap_or(0.0)
        };
        let now = when::now();
        let (mut all, mut sure, mut unsure) = (vec![], vec![], vec![]);
        println!("{:<20} {:>5} {:>7} {:>7} {:>6} {:>7} {:>7} {:>7}", "", "n", "err50", "err80", "conf", "hit50%", "hit65%", "flagged");
        let mut sums = [0.0; 4];
        for w in &saved.watches {
            let main = w.category.or_else(|| most(ads.values().filter(|a| a.watch == w.id).map(|a| a.category)));
            let samples: Vec<Sample> = ads.values().filter(|a| a.watch == w.id).filter_map(|a| State::sample(w, a, main)).collect();
            if std::env::var("MAGPIE_OUT").is_ok() {
                for a in ads.values().filter(|a| a.watch == w.id && something_else(w, a, main).is_some()) {
                    println!("OUT {:<10} [{}] {:>6} {:<14} {}", w.name, a.category, a.price.unwrap_or(0), words::accessory(&a.title, &w.query).unwrap_or(if a.wanted || words::wanted(&a.title) { "-gesucht" } else if words::swap_or_rent(&a.title) { "-tausch" } else if words::part_for(&a.text, &w.query) { "-text" } else if words::other_version(&a.title, &w.query) { "-version" } else { "-shelf" }), a.title);
                }
            }
            if std::env::var("MAGPIE_LOST").is_ok() {
                for a in ads.values().filter(|a| a.watch == w.id && something_else(w, a, main).is_none() && main == Some(a.category)) {
                    let read = Ad { checked: Some(1), ..a.clone() };
                    if fits(w, &read, None, main).is_err() {
                        println!("LOST {:<10} {:>6} {:<12} {}", w.name, a.price.unwrap_or(0), words::broken(&a.title, &a.text).unwrap_or("-words"), a.title);
                    }
                }
            }
            let m = Market::of(samples.clone());
            let (mut errors, mut conf, mut hits, mut n) = (vec![], vec![], [0.0; 3], 0.0);
            for s in samples.iter().filter(|s| !s.broken && s.price > 3) {
                let Some(g) = m.worth(s, now) else { continue };
                let p = f64::from(s.price);
                let e = (p / g.fair).ln().abs();
                errors.push(e);
                all.push(e);
                if g.confidence >= 0.4 { sure.push(e) } else { unsure.push(e) }
                conf.push(g.confidence);
                if std::env::var("MAGPIE_SHOW").is_ok_and(|x| x == w.name) && e > 0.45 {
                    println!("{:>5} ~{:<5.0} c{:.2} [{}] {} | {:?}", s.price, g.fair, g.confidence, s.category, ads[&(w.id, s.id)].title, s.words);
                }
                if std::env::var("MAGPIE_DEALS").is_ok() && worth::score(p, &g) >= GUT {
                    println!("DEAL {:<12} {:>5} ~{:<5.0} c{:.2} s{:.0} [{}] {}", w.name, s.price, g.fair, g.confidence, worth::score(p, &g), s.category, ads[&(w.id, s.id)].title);
                }
                n += 1.0;
                // the same thing put in for half, and for two thirds, of what this seller wants
                for (i, x) in [0.5, 0.65, 1.0].into_iter().enumerate() {
                    hits[i] += f64::from(worth::score(p * x, &g) >= GUT);
                }
            }
            println!("{:<20} {:>5} {:>7.3} {:>7.3} {:>6.2} {:>6.0}% {:>6.0}% {:>6.1}%", w.name, n, at(&mut errors, 0.5), at(&mut errors, 0.8), at(&mut conf, 0.5), 100.0 * hits[0] / n, 100.0 * hits[1] / n, 100.0 * hits[2] / n);
            for i in 0..3 {
                sums[i] += hits[i];
            }
            sums[3] += n;
        }
        println!("all: err50 {:.3} err80 {:.3} | sure n={} err50 {:.3} | unsure n={} err50 {:.3} | hit50 {:.1}% hit65 {:.1}% flagged {:.1}%", at(&mut all, 0.5), at(&mut all, 0.8),
            sure.len(), at(&mut sure, 0.5), unsure.len(), at(&mut unsure, 0.5), 100.0 * sums[0] / sums[3], 100.0 * sums[1] / sums[3], 100.0 * sums[2] / sums[3]);
    }
}
