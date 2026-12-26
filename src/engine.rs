//! The one thread that looks. It asks as often as new ads really come in, reads an ad's own page only when the price
//! already looks good, and sleeps the rest of the time.

use crate::site::{Ask, Client, Detail, Found, Page, Trouble};
use crate::state::{Ad, GIVEAWAY, GUT, OK, Seller, State};
use crate::{push, risk, when, words};
use std::sync::{Condvar, Mutex, MutexGuard};
use std::time::Duration;

/// Result pages read once per search to learn the prices.
const LEARN_PAGES: u32 = 6;
/// And later on the side, because more ads make better prices.
const DEEP_PAGES: u32 = 24;
/// So far back a look goes when more came in than one page holds: after a pause, a night without power, a busy hour.
const BACK_PAGES: u32 = 8;
/// Seconds between two questions that can wait: comparing a rare model, looking again at an ad already known.
const SPARE: i64 = 12;
/// So many pages of cheap ads are gone through, and so often: whose price fell stands nowhere at the top.
const SWEEP_PAGES: u32 = 40;
const SWEEP_EVERY: i64 = 6 * HOUR;
const HOUR: i64 = 3600;
const DAY: i64 = 86_400;
/// From here on an ad is read at once.
const HOT: f64 = 48.0;

pub struct App {
    pub state: Mutex<State>,
    pub wake: Condvar,
    pub client: Mutex<Client>,
    pub push: Option<push::Door>,
    pub hand: Option<crate::hand::Hand>,
    pub eye: Option<crate::eye::Eye>,
}

#[derive(Debug)]
enum Job {
    Newest(u32),
    Learn(u32, u32),
    /// What does this very model cost elsewhere?
    Compare(u32, u64, String),
    /// The search once more, in a wrong spelling.
    Typo(u32, String),
    /// A page of everything cheap.
    Sweep(u32, u32),
    Detail(u32, u64, String),
}

impl App {
    pub fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn client(&self) -> MutexGuard<'_, Client> {
        self.client.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// For the page's own questions; shares the pace of everything else.
    pub fn ask(&self, query: &str) -> Result<Page, &'static str> {
        if self.lock().blocked_until.is_some_and(|b| b > when::now()) {
            return Err("Kleinanzeigen bremst gerade, versuch es später.");
        }
        let r = self.client().search(&Ask { query: query.into(), page: 1, ..Ask::default() });
        r.map_err(|t| {
            self.trouble(&t);
            match t {
                Trouble::Refused(_) => "Kleinanzeigen lässt das gerade nicht zu.",
                _ => "Kleinanzeigen antwortet nicht.",
            }
        })
    }

    fn trouble(&self, t: &Trouble) {
        let mut s = self.lock();
        match t {
            Trouble::Refused(code) => {
                s.refusals += 1;
                // 5, 10, 20 ... minutes, six hours at most. Waiting is the only answer to a no.
                let pause = (300i64 << (s.refusals - 1).min(7)).min(6 * 3600);
                s.blocked_until = Some(when::now() + pause);
                eprintln!("the site asks for a pause ({code}), waiting {} min", pause / 60);
            }
            Trouble::Net(e) => {
                s.offline = true;
                eprintln!("no answer: {e}");
            }
            Trouble::Gone => {}
        }
        s.rev += 1;
    }
}

fn fine(s: &mut State) {
    s.refusals = 0;
    s.blocked_until = None;
    s.offline = false;
}

/// What is due, or how long nothing is.
fn next(s: &State) -> Result<Job, i64> {
    let now = when::now();
    if let Some(b) = s.blocked_until.filter(|b| *b > now) {
        return Err(b - now);
    }
    let mine = || s.ads.values().filter(|a| a.fits && !a.gone && a.status != "hidden" && s.watch(a.watch).is_some_and(|w| w.active));
    let read = |a: &Ad| Ok(Job::Detail(a.watch, a.id, a.path.clone()));
    let best = |old: bool| mine().filter(|a| a.checked.is_none() && a.score >= OK && a.old_news == old && now - a.t < 30 * DAY).max_by(|a, b| a.score.total_cmp(&b.score));
    // only who knows the prices can judge: a new search learns them in half a minute
    if let Some(w) = s.watches.iter().find(|w| w.active && w.learned < LEARN_PAGES) {
        return Ok(Job::Learn(w.id, w.learned + 1));
    }
    // a good price first, seconds count there; but a crowd of them must not keep us from looking
    let due = s.watches.iter().filter(|w| w.active && w.next <= now).min_by_key(|w| w.next);
    let promising = best(false);
    if let Some(a) = promising.filter(|a| a.score >= HOT && due.is_none_or(|w| w.last.is_some() && now - w.next < 45)) {
        return read(a);
    }
    if let Some(w) = due {
        return Ok(Job::Newest(w.id));
    }
    if let Some(w) = s.watches.iter().filter(|w| w.active && w.learned < DEEP_PAGES).min_by_key(|w| w.learned) {
        return Ok(Job::Learn(w.id, w.learned + 1));
    }
    if let Some(a) = promising.or_else(|| best(true)) {
        return read(a);
    }
    let wait = s.watches.iter().filter(|w| w.active).map(|w| w.next - now).min().unwrap_or(HOUR);
    if now - s.spare < SPARE {
        return Err(wait.min(SPARE - (now - s.spare)));
    }
    // a rare model at an ordinary price looks dear among ordinary things: ask what it costs elsewhere
    let rare = || {
        mine().filter(|a| a.confidence < 0.45 && a.price.is_none_or(|p| p >= 20) && (!a.old_news && now - a.t < DAY || a.score >= OK))
            .filter_map(|a| words::essence(&a.title, &a.text).filter(|e| s.asked.get(e).is_none_or(|t| now - t > 7 * DAY)).map(|e| (a, e)))
            .max_by_key(|(a, _)| a.t).map(|(a, e)| Job::Compare(a.watch, a.id, e))
    };
    // nobody can tell what it is worth from the numbers: the page is for the second look
    let vague = || {
        mine().filter(|a| s.settings.ai != "off" && a.checked.is_none() && a.unsure() && now - a.t < 30 * DAY)
            .max_by_key(|a| a.t).map(|a| Job::Detail(a.watch, a.id, a.path.clone()))
    };
    // what the seller misspelt nobody else finds
    let typo = || {
        s.watches.iter().filter(|w| w.active).flat_map(|w| words::typos(&w.query).into_iter().map(|q| (w.id, q)))
            .map(|k| (s.typos.get(&k).copied().unwrap_or(0), k)).filter(|(t, _)| *t <= now).min_by_key(|(t, _)| *t).map(|(_, (w, q))| Job::Typo(w, q))
    };
    let sweep = || {
        s.watches.iter().filter(|w| w.active && s.cheap(w).is_some()).map(|w| (s.sweep.get(&w.id).copied().unwrap_or((1, 0)), w.id))
            .filter(|((_, t), _)| *t <= now).min_by_key(|((_, t), _)| *t).map(|((page, _), w)| Job::Sweep(w, page))
    };
    // prices fall and nobody says so: ads that are nearly a bargain are read again, ever less often
    let again = || {
        mine().filter(|a| a.status == "saved" || a.score >= 12.0 && now - a.t < 14 * DAY)
            .filter(|a| now >= a.checked.unwrap_or(a.t) + (a.checked.unwrap_or(a.t) - a.t).clamp(3 * HOUR, 48 * HOUR))
            .max_by(|a, b| a.score.total_cmp(&b.score)).map(|a| Job::Detail(a.watch, a.id, a.path.clone()))
    };
    // half of those who reserve never come
    let free_again = || {
        s.ads.values().filter(|a| a.reserved && a.score >= GUT && a.status != "hidden" && now - a.t < 10 * DAY && a.checked.is_none_or(|t| now - t >= HOUR))
            .filter(|a| s.watch(a.watch).is_some_and(|w| w.active)).min_by_key(|a| a.checked).map(|a| Job::Detail(a.watch, a.id, a.path.clone()))
    };
    // in turn, so that none keeps the others waiting
    let jobs: [&dyn Fn() -> Option<Job>; 6] = [&rare, &vague, &typo, &free_again, &sweep, &again];
    (0..jobs.len()).find_map(|i| jobs[(s.spares as usize + i) % jobs.len()]()).ok_or(wait)
}

pub fn run(app: &App) {
    let mut day = when::day(when::now());
    let trace = std::env::var_os("MAGPIE_TRACE").is_some();
    loop {
        let (job, query, category) = {
            let mut s = app.lock();
            let today = when::day(when::now());
            if today != day {
                day = today;
                if let Err(e) = s.tidy() {
                    eprintln!("could not tidy up: {e}");
                }
            }
            let job = match next(&s) {
                Ok(j) => j,
                Err(wait) => {
                    drop(app.wake.wait_timeout(s, Duration::from_secs(wait.clamp(1, 3600) as u64)));
                    continue;
                }
            };
            if !matches!(job, Job::Newest(..) | Job::Learn(..)) {
                s.spare = when::now();
                s.spares = s.spares.wrapping_add(1);
            }
            let (Job::Newest(w) | Job::Learn(w, _) | Job::Compare(w, ..) | Job::Typo(w, _) | Job::Sweep(w, _) | Job::Detail(w, ..)) = &job;
            let Some(w) = s.watch(*w) else { continue };
            (job, w.query.clone(), w.category)
        };
        if trace {
            eprintln!("{} {query}: {job:?}", when::now());
        }
        let result = match job {
            Job::Newest(w) => look(app, w, &query),
            Job::Learn(w, page) => {
                let r = app.client().search(&Ask { query: query.clone(), category, page, ..Ask::default() });
                r.map(|p| learn(app, w, page, p.ads, &query))
            }
            Job::Compare(w, id, model) => {
                let r = app.client().search(&Ask { query: model.clone(), category, page: 1, ..Ask::default() });
                r.map(|p| compare(app, w, id, model, p.ads))
            }
            Job::Typo(w, wrong) => {
                let r = app.client().search(&Ask { query: wrong.clone(), category, newest: true, page: 1, ..Ask::default() });
                r.map(|p| typo(app, w, wrong, p.ads, &query))
            }
            Job::Sweep(w, page) => sweep(app, w, page, &query),
            Job::Detail(w, id, path) => {
                let r = app.client().detail(&path);
                read(app, w, id, r)
            }
        };
        if let Err(t) = result {
            app.trouble(&t);
            if matches!(t, Trouble::Net(_)) {
                std::thread::sleep(Duration::from_secs(20));
            }
        }
    }
}

/// One look at the newest ads: in turn with the owner's words, with others for the same thing, and along the whole
/// shelf, where also those stand that nobody finds because of a typing error.
fn look(app: &App, w: u32, query: &str) -> Result<(), Trouble> {
    let (mut ask, shelf, way, since) = {
        let s = app.lock();
        let Some(x) = s.watch(w) else { return Ok(()) };
        let ask = |query: String, category, price| Ask { query, category, newest: true, price, page: 1 };
        let mut ways: Vec<Ask> = words::phrasings(query).into_iter().map(|q| ask(q, x.category, None)).collect();
        // what is given away stands on a shelf of its own
        if x.category.is_some_and(|c| c != GIVEAWAY) {
            ways.push(ask(query.into(), Some(GIVEAWAY), None));
        }
        let given = ways.len();
        if let Some(c) = s.category(x) {
            // on a busy one only what is cheap
            let price = if x.crowded { s.cheap(x) } else { None };
            if !x.crowded || price.is_some() {
                ways.push(ask(String::new(), Some(c), price));
            }
        }
        let others = ways.len() - 1;
        let way = if x.turn % 2 == 0 || others == 0 { 0 } else { 1 + (x.turn / 2) as usize % others };
        // where the last look ended, also when that was before a restart
        let seen = || s.ads.values().filter(|a| a.watch == w).map(|a| a.seen).max();
        let since = s.looked.get(&(w, way)).copied().or_else(seen).unwrap_or(x.created);
        (ways.swap_remove(way), way >= given, way, since)
    };
    let started = when::now();
    for page in 1..=BACK_PAGES {
        ask.page = page;
        let found = app.client().search(&ask)?;
        // the last one is the oldest; paid places are at the top
        let oldest = found.ads.last().and_then(|a| a.t);
        let more = found.ads.len() >= 20 && oldest.is_some_and(|t| t > since + 60 && t > started - 2 * DAY);
        if !newest(app, w, found.ads, query, (page == 1).then_some(if shelf { Way::Shelf } else if way == 0 { Way::Main } else { Way::Other }), ask.price.is_some()) || !more {
            break;
        }
    }
    let mut s = app.lock();
    s.looked.insert((w, way), started);
    drop(s);
    app.wake.notify_all();
    Ok(())
}

/// Ads in a wrong spelling: asked for as often as somebody makes that very mistake.
fn typo(app: &App, w: u32, wrong: String, ads: Vec<Found>, query: &str) {
    let now = when::now();
    let mut s = app.lock();
    fine(&mut s);
    if s.watch(w).is_none_or(|x| x.query != query) {
        return;
    }
    let lately: Vec<i64> = ads.iter().filter_map(|a| a.t).filter(|t| now - t < 14 * DAY).collect();
    let pause = match lately.iter().min() {
        Some(oldest) => {
            let over = if ads.len() < 20 { 14 * DAY } else { now - oldest };
            (over / lately.len() as i64 / 3).clamp(600, 8 * HOUR)
        }
        None => 2 * DAY,
    };
    s.typos.insert((w, wrong), now + pause);
    let fresh = s.take(w, ads, false);
    decide_all(&mut s, w, fresh);
    drop(s);
    app.wake.notify_all();
}

/// One page of what is cheap enough to be a bargain, old ads too.
fn sweep(app: &App, w: u32, page: u32, query: &str) -> Result<(), Trouble> {
    let ask = {
        let s = app.lock();
        let Some(x) = s.watch(w) else { return Ok(()) };
        Ask { query: query.into(), category: s.category(x), newest: true, price: s.cheap(x), page }
    };
    let ads = app.client().search(&ask)?.ads;
    let mut s = app.lock();
    fine(&mut s);
    if s.watch(w).is_none_or(|x| x.query != query) {
        return Ok(());
    }
    let next = if ads.len() < 20 || page >= SWEEP_PAGES { (1, when::now() + SWEEP_EVERY) } else { (page + 1, 0) };
    s.sweep.insert(w, next);
    let fresh = s.take(w, ads, true);
    decide_all(&mut s, w, fresh);
    drop(s);
    app.wake.notify_all();
    Ok(())
}

enum Way {
    Main,
    Other,
    Shelf,
}

/// `first`: what the first page of a look was asked with.
/// False when the search was edited or removed while we were asking.
fn newest(app: &App, w: u32, ads: Vec<Found>, query: &str, first: Option<Way>, aside: bool) -> bool {
    let now = when::now();
    let mut s = app.lock();
    fine(&mut s);
    if s.watch(w).is_none_or(|x| x.query != query) {
        return false;
    }
    let mut times: Vec<i64> = ads.iter().filter_map(|a| a.t).collect();
    times.sort_unstable();
    // a paid place at the top may be weeks old
    let times = &times[times.len() / 5..];
    let span = times.last().zip(times.first()).map_or(HOUR, |(b, a)| b - a).max(30);
    let fresh = s.take(w, ads, aside);
    s.scanned();
    let several = words::phrasings(query).len() > 1 || s.watch(w).is_some_and(|x| s.category(x).is_some());
    let active = s.watches.iter().filter(|w| w.active).count() as i64;
    let night = (1..6).contains(&when::hour(now));
    if let Some((x, way)) = s.watch_mut(w).zip(first) {
        x.last = Some(now);
        x.turn = x.turn.wrapping_add(1);
        match way {
            // more comes in here than we could ever read
            Way::Shelf => x.crowded |= span < 60,
            // about six new ads per look: a busy search every minute, a quiet one every few. A rare name for the thing
            // must not slow down the common one
            Way::Main => x.every = (6 * span / times.len().max(1) as i64).clamp(60, 240) / if several { 2 } else { 1 } * if night { 2 } else { 1 },
            Way::Other => {}
        }
        // all searches share one slow pace; a third of it stays free for reading and comparing
        x.every = x.every.max(30).max(10 * active);
        x.next = now + x.every;
    }
    decide_all(&mut s, w, fresh);
    s.rev += 1;
    true
}

/// More of the same model, and then another look at the one that made us ask.
fn compare(app: &App, w: u32, id: u64, model: String, ads: Vec<Found>) {
    let mut s = app.lock();
    fine(&mut s);
    let fresh = s.take(w, ads, false);
    s.asked.insert(model.clone(), when::now());
    let same: Vec<u64> = s.ads.values().filter(|a| a.watch == w && a.fits && !fresh.contains(&a.id) && (a.id == id || words::essence(&a.title, &a.text).as_ref() == Some(&model))).map(|a| a.id).collect();
    for a in &same {
        s.rate(w, *a);
    }
    decide_all(&mut s, w, fresh.into_iter().chain(same).collect());
    drop(s);
    app.wake.notify_all();
}

fn learn(app: &App, w: u32, page: u32, ads: Vec<Found>, query: &str) {
    let mut s = app.lock();
    fine(&mut s);
    if s.watch(w).is_none_or(|x| x.query != query) {
        return;
    }
    let end = ads.len() < 20;
    s.take(w, ads, false);
    if end || page == LEARN_PAGES || page == DEEP_PAGES {
        // now that the prices are known: what came in just before the search was set up
        s.rate_all(w);
        let news = s.ads.values().filter(|a| a.watch == w && !a.old_news).map(|a| a.id).collect();
        decide_all(&mut s, w, news);
    }
    if let Some(x) = s.watch_mut(w) {
        x.learned = if end { DEEP_PAGES } else { page };
    }
    s.save();
}

/// What the ad's own page says.
fn read(app: &App, w: u32, id: u64, r: Result<Detail, Trouble>) -> Result<(), Trouble> {
    let mut s = app.lock();
    let Some(mut a) = s.ads.get(&(w, id)).cloned() else { return Ok(()) };
    let d = match r {
        Ok(d) => d,
        Err(Trouble::Gone) => {
            (a.gone, a.reserved) = (true, false);
            a.checked = Some(when::now());
            s.put(a);
            return Ok(());
        }
        Err(t) => {
            // too good to keep quiet about only because the seller could not be looked at
            if a.grade() == "krass" && !a.tell && !a.alerted {
                a.reasons.insert(0, (false, "Verkäufer noch nicht geprüft".into()));
                decide(&mut s, a);
            }
            drop(s);
            app.wake.notify_all();
            return Err(t);
        }
    };
    fine(&mut s);
    a.checked = Some(when::now());
    a.gone = d.reserved;
    if a.reserved && !d.reserved {
        a.back = a.checked;
        a.alerted = false;
    }
    a.reserved = d.reserved;
    if !d.text.is_empty() {
        a.text = d.text.chars().take(3000).collect();
    }
    if !d.title.is_empty() {
        a.title = d.title;
    }
    if d.price.euro.is_some() {
        a.reprice(d.price.euro, d.price.vb);
    }
    if words::pickup_only(&a.text) {
        a.shipping = false;
    }
    a.pictures = d.pictures;
    a.photos = d.photos;
    a.direct_buy |= d.direct_buy;
    a.details = d.details;
    a.seller = Some(Seller { name: d.seller, since: d.since, badges: d.badges, ads: d.ads, commercial: d.commercial });
    s.ads.insert((w, id), a);
    // now with the whole text, the condition and the seller
    s.rate(w, id);
    if let Some(a) = s.ads.get(&(w, id)).cloned() {
        decide(&mut s, a);
    }
    drop(s);
    app.wake.notify_all();
    Ok(())
}

/// Good ones wait until their own page was read, see `read`.
fn decide_all(s: &mut State, w: u32, fresh: Vec<u64>) {
    for id in fresh {
        if let Some(a) = s.ads.get(&(w, id)).cloned().filter(|a| a.score < OK || a.checked.is_some()) {
            decide(s, a);
        }
    }
}

/// Is this worth a buzz on the phone?
pub fn decide(s: &mut State, mut a: Ad) {
    let good = s.watch(a.watch).is_some_and(|w| a.good_for(w));
    // what was there before the search is no news, unless it just got cheaper
    let now = when::now();
    let (age, lately) = (now - a.t, |t: Option<i64>| t.is_some_and(|t| now - t < DAY));
    let news = !a.old_news && age < if a.grade() == "krass" { 14 } else { 3 } * DAY || lately(a.dropped) || lately(a.back)
        // nobody else found it either
        || a.slip.is_some() && age < 30 * DAY;
    if good && news && !a.alerted && !a.tell && !a.gone && a.status == "new" && a.risk < risk::HIGH && !s.told_before(&a) {
        a.tell = true;
        a.tell_since = now;
        s.put(a);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::site::Price;
    use crate::state::Watch;

    fn found(id: u64, title: &str, price: u32, ago: i64) -> Found {
        Found {
            id, path: format!("/s-anzeige/x/{id}-175-1"), category: 175, title: title.into(), text: "Läuft einwandfrei, wegen Umzug abzugeben".into(),
            price: Price { euro: Some(price), vb: false, free: false }, plz: "10115".into(), t: Some(when::now() - ago),
            image: Some("https://img.kleinanzeigen.de/x".into()), ..Found::default()
        }
    }

    fn job(s: &State) -> String {
        match next(s) {
            Ok(Job::Newest(_)) => "newest".into(),
            Ok(Job::Learn(_, p)) => format!("learn {p}"),
            Ok(Job::Compare(_, id, m)) => format!("compare {id} {m}"),
            Ok(Job::Typo(_, q)) => format!("typo {q}"),
            Ok(Job::Sweep(_, p)) => format!("sweep {p}"),
            Ok(Job::Detail(_, id, _)) => format!("read {id}"),
            Err(wait) => format!("wait {}", if wait > 60 { "long" } else { "short" }),
        }
    }

    #[test]
    fn what_comes_first() {
        let dir = std::env::temp_dir().join(format!("magpie-engine-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut s = State::load(dir.clone()).unwrap();
        s.settings.plz = "10117".into();
        assert_eq!(job(&s), "wait long");
        let w = s.add_watch(Watch { query: "fernseher 55".into(), radius_km: Some(50), ..Watch::default() });
        assert_eq!(job(&s), "learn 1");
        s.watch_mut(w).unwrap().learned = LEARN_PAGES;
        assert_eq!(job(&s), "newest");
        let now = when::now();
        let x = s.watch_mut(w).unwrap();
        (x.last, x.next) = (Some(now), now + 500);
        assert_eq!(job(&s), "learn 7");
        s.watch_mut(w).unwrap().learned = DEEP_PAGES;
        // wrong spellings, one after the other
        assert!(job(&s).starts_with("typo fe") && words::typos("fernseher 55").len() > 20, "{}", job(&s));
        for q in words::typos("fernseher 55") {
            s.typos.insert((w, q), now + HOUR);
        }
        assert_eq!(job(&s), "wait long");

        s.take(w, (0..40).map(|i| found(100 + i, "Samsung Fernseher 55 Zoll", 300 + i as u32 * 4, 40 * 86_400)).collect(), false);
        // a steal is read at once, even when a look is just due; one that is long due goes first
        let fresh = s.take(w, vec![found(1, "Samsung Fernseher 55 Zoll", 120, 60)], false);
        decide_all(&mut s, w, fresh);
        assert!(!s.ads[&(w, 1)].tell, "told before its page was read");
        s.watch_mut(w).unwrap().next = now - 10;
        assert_eq!(job(&s), "read 1");
        s.watch_mut(w).unwrap().next = now - 100;
        assert_eq!(job(&s), "newest");
        s.watch_mut(w).unwrap().next = now + 500;
        let mut a = s.ads[&(w, 1)].clone();
        a.checked = Some(now);
        decide(&mut s, a);
        assert!(s.ads[&(w, 1)].tell);

        // the cheap ones, page by page
        assert_eq!(job(&s), "sweep 1");
        s.sweep.insert(w, (2, 0));
        assert_eq!(job(&s), "sweep 2");
        s.sweep.insert(w, (1, now + HOUR));

        // a rare model: asked for once
        s.take(w, vec![found(2, "LG Fernseher OLED55G45LW 55 Zoll", 700, 60)], false);
        assert_eq!(job(&s), "compare 2 lg oled55g45lw");
        s.asked.insert("lg oled55g45lw".into(), now);
        assert_eq!(job(&s), "read 2");
        s.settings.ai = "off".into();
        assert_eq!(job(&s), "wait long");
        s.spare = now;

        // an old ad, a little cheap, is looked at again after a while; when it got cheaper that is news
        s.take(w, vec![found(3, "Samsung Fernseher 55 Zoll", 320, 6 * HOUR)], false);
        assert!(s.ads[&(w, 3)].old_news && s.ads[&(w, 3)].score >= 12.0, "{}", s.ads[&(w, 3)].score);
        assert_eq!(job(&s), "wait short", "{} {}", s.ads[&(w, 3)].score, s.ads[&(w, 3)].fair.unwrap());
        s.spare = 0;
        assert_eq!(job(&s), "read 3");
        let mut a = s.ads[&(w, 3)].clone();
        a.reprice(Some(110), false);
        a.checked = Some(now);
        s.ads.insert((w, 3), a);
        s.rate(w, 3);
        let a = s.ads[&(w, 3)].clone();
        decide(&mut s, a);
        assert!(s.ads[&(w, 3)].tell && s.ads[&(w, 3)].old_price == Some(320));

        // reserved, then free again: told once more
        let mut a = s.ads[&(w, 3)].clone();
        (a.tell, a.alerted, a.gone, a.reserved, a.dropped, a.checked) = (false, true, true, true, None, Some(now - 2 * HOUR));
        s.ads.insert((w, 3), a);
        assert_eq!(job(&s), "read 3");

        // a wrong spelling is news even when it stood there before the search
        let fresh = s.take(w, vec![found(4, "Samsung Fehrnseher 55 Zoll", 120, 5 * DAY)], false);
        let mut a = s.ads[&(w, fresh[0])].clone();
        assert_eq!((a.old_news, a.slip.as_deref(), a.grade()), (true, Some("fehrnseher"), "krass"), "{}", a.score);
        a.checked = Some(now);
        decide(&mut s, a);
        assert!(s.ads[&(w, 4)].tell);

        // only seen among cheap ones: known, but no measure for the others
        let n = s.markets[&w].samples.len();
        s.take(w, vec![found(5, "Samsung Fernseher 55 Zoll", 90, 60)], true);
        assert_eq!(s.markets[&w].samples.len(), n);
        s.take(w, vec![found(5, "Samsung Fernseher 55 Zoll", 90, 60)], false);
        assert_eq!(s.markets[&w].samples.len(), n + 1);
        std::fs::remove_dir_all(dir).unwrap();
    }
}
