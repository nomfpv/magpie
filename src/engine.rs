//! The one thread that looks. It asks as often as new ads really come in, reads an ad's own page only when the price
//! already looks good, and sleeps the rest of the time.

use crate::site::{Client, Detail, Found, Page, Trouble};
use crate::state::{Ad, OK, Seller, State};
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
const HOUR: i64 = 3600;
/// From here on an ad is read at once.
const HOT: f64 = 48.0;

pub struct App {
    pub state: Mutex<State>,
    pub wake: Condvar,
    pub client: Mutex<Client>,
    pub push: Option<push::Door>,
    pub hand: Option<crate::hand::Hand>,
}

#[derive(Debug)]
enum Job {
    Newest(u32),
    Learn(u32, u32),
    /// What does this very model cost elsewhere?
    Compare(u32, u64, String),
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
        let r = self.client().search(query, None, false, 1);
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
    let best = |old: bool| mine().filter(|a| a.checked.is_none() && a.score >= OK && a.old_news == old && now - a.t < 7 * 86_400).max_by(|a, b| a.score.total_cmp(&b.score));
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
    let rare = mine().filter(|a| a.confidence < 0.45 && a.price.is_none_or(|p| p >= 20) && (!a.old_news && now - a.t < 86_400 || a.score >= OK))
        .filter_map(|a| words::essence(&a.title, &a.text).filter(|e| s.asked.get(e).is_none_or(|t| now - t > 7 * 86_400)).map(|e| (a, e)))
        .max_by_key(|(a, _)| a.t);
    if let Some((a, e)) = rare {
        return Ok(Job::Compare(a.watch, a.id, e));
    }
    // prices fall and nobody says so: ads that are nearly a bargain are read again, ever less often
    let again = mine().filter(|a| a.status == "saved" || a.score >= 12.0 && now - a.t < 14 * 86_400)
        .filter(|a| now >= a.checked.unwrap_or(a.t) + (a.checked.unwrap_or(a.t) - a.t).clamp(3 * HOUR, 48 * HOUR))
        .max_by(|a, b| a.score.total_cmp(&b.score));
    if let Some(a) = again {
        return read(a);
    }
    Err(wait)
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
            if matches!(job, Job::Compare(..) | Job::Detail(..)) {
                s.spare = when::now();
            }
            let (Job::Newest(w) | Job::Learn(w, _) | Job::Compare(w, ..) | Job::Detail(w, ..)) = &job;
            let Some(w) = s.watch(*w) else { continue };
            (job, w.query.clone(), w.category)
        };
        if trace {
            eprintln!("{} {query}: {job:?}", when::now());
        }
        let result = match job {
            Job::Newest(w) => look(app, w, &query, category),
            Job::Learn(w, page) => {
                let r = app.client().search(&query, category, false, page);
                r.map(|p| learn(app, w, page, p.ads, &query))
            }
            Job::Compare(w, id, model) => {
                let r = app.client().search(&model, category, false, 1);
                r.map(|p| compare(app, w, id, model, p.ads))
            }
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
fn look(app: &App, w: u32, query: &str, category: Option<u32>) -> Result<(), Trouble> {
    let (words, shelf, way, since) = {
        let s = app.lock();
        let Some(x) = s.watch(w) else { return Ok(()) };
        let shelf = s.category(x).filter(|_| !x.crowded);
        let mut ways: Vec<Option<String>> = words::phrasings(query).into_iter().map(Some).collect();
        if shelf.is_some() {
            ways.push(None);
        }
        let others = ways.len() - 1;
        let way = if x.turn % 2 == 0 || others == 0 { 0 } else { 1 + (x.turn / 2) as usize % others };
        // where the last look ended, also when that was before a restart
        let seen = || s.ads.values().filter(|a| a.watch == w).map(|a| a.seen).max();
        let since = s.looked.get(&(w, way)).copied().or_else(seen).unwrap_or(x.created);
        (ways[way].clone(), shelf, way, since)
    };
    let started = when::now();
    for page in 1..=BACK_PAGES {
        let found = match &words {
            Some(q) => app.client().search(q, category, true, page)?,
            None => app.client().search("", shelf, true, page)?,
        };
        // the last one is the oldest; paid places are at the top
        let oldest = found.ads.last().and_then(|a| a.t);
        let more = found.ads.len() >= 20 && oldest.is_some_and(|t| t > since + 60 && t > started - 2 * 86_400);
        if !newest(app, w, found.ads, query, page == 1, words.is_none()) || !more {
            break;
        }
    }
    let mut s = app.lock();
    s.looked.insert((w, way), started);
    drop(s);
    app.wake.notify_all();
    Ok(())
}

/// False when the search was edited or removed while we were asking.
fn newest(app: &App, w: u32, ads: Vec<Found>, query: &str, first: bool, shelf: bool) -> bool {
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
    let fresh = s.take(w, ads);
    s.scanned();
    let several = words::phrasings(query).len() > 1 || s.watch(w).is_some_and(|x| !x.crowded);
    let active = s.watches.iter().filter(|w| w.active).count() as i64;
    let night = (1..6).contains(&when::hour(now));
    if let Some(x) = s.watch_mut(w).filter(|_| first) {
        x.last = Some(now);
        x.turn = x.turn.wrapping_add(1);
        if shelf {
            // more comes in here than we could ever read
            x.crowded = span < 60;
        } else {
            // about six new ads per look: a busy search every minute, a quiet one every few
            x.every = (6 * span / times.len().max(1) as i64).clamp(60, 240) / if several { 2 } else { 1 } * if night { 2 } else { 1 };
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
    let fresh = s.take(w, ads);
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
    s.take(w, ads);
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
            a.gone = true;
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
fn decide(s: &mut State, mut a: Ad) {
    let good = match s.watch(a.watch).map_or("gut", |w| w.level.as_str()) {
        "krass" => a.grade() == "krass",
        "alles" => a.fits,
        _ => matches!(a.grade(), "krass" | "gut"),
    };
    // what was there before the search is no news, unless it just got cheaper
    let now = when::now();
    let news = !a.old_news && now - a.t < 3 * 86_400 || a.dropped.is_some_and(|t| now - t < 86_400);
    if good && news && !a.alerted && !a.tell && !a.gone && a.status == "new" && a.risk < risk::HIGH && !s.told_before(&a) {
        a.tell = true;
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
        assert_eq!(job(&s), "wait long");

        s.take(w, (0..40).map(|i| found(100 + i, "Samsung Fernseher 55 Zoll", 300 + i as u32 * 4, 40 * 86_400)).collect());
        // a steal is read at once, even when a look is just due; one that is long due goes first
        let fresh = s.take(w, vec![found(1, "Samsung Fernseher 55 Zoll", 120, 60)]);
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

        // a rare model: asked for once
        s.take(w, vec![found(2, "LG Fernseher OLED55G45LW 55 Zoll", 700, 60)]);
        assert_eq!(job(&s), "compare 2 lg oled55g45lw");
        s.asked.insert("lg oled55g45lw".into(), now);
        assert_eq!(job(&s), "wait long");
        s.spare = now;

        // an old ad, a little cheap, is looked at again after a while; when it got cheaper that is news
        s.take(w, vec![found(3, "Samsung Fernseher 55 Zoll", 320, 6 * HOUR)]);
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
        std::fs::remove_dir_all(dir).unwrap();
    }
}
