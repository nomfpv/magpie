//! The one thread that looks. It asks as often as new ads really come in, reads an ad's own page only when the price
//! already looks good, and sleeps the rest of the time.

use crate::site::{Client, Detail, Found, Page, Trouble};
use crate::state::{Ad, OK, Seller, State};
use crate::{push, risk, when, words};
use std::sync::{Condvar, Mutex, MutexGuard};
use std::time::Duration;

/// Result pages read once per search to learn the prices.
const LEARN_PAGES: u32 = 6;

pub struct App {
    pub state: Mutex<State>,
    pub wake: Condvar,
    pub client: Mutex<Client>,
    pub push: Option<push::Door>,
}

enum Job {
    Newest(u32),
    Learn(u32, u32),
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
    let unread = |a: &&Ad| a.checked.is_none() && a.fits && a.score >= OK && !a.gone && a.status != "hidden" && now - a.t < 7 * 86_400;
    let hot = s.ads.values().filter(unread).filter(|a| s.watch(a.watch).is_some_and(|w| w.active))
        .max_by(|a, b| b.old_news.cmp(&a.old_news).then(a.score.total_cmp(&b.score)));
    let due = s.watches.iter().filter(|w| w.active && w.next <= now).min_by_key(|w| w.next);
    // a good price first, seconds count there; a long list of old bargains must not hold up the news
    if let Some(a) = hot.filter(|a| !a.old_news || due.is_none()) {
        return Ok(Job::Detail(a.watch, a.id, a.path.clone()));
    }
    if let Some(w) = due {
        return Ok(Job::Newest(w.id));
    }
    if let Some(w) = s.watches.iter().find(|w| w.active && w.learned < LEARN_PAGES) {
        return Ok(Job::Learn(w.id, w.learned + 1));
    }
    Err(s.watches.iter().filter(|w| w.active).map(|w| w.next - now).min().unwrap_or(3600))
}

pub fn run(app: &App) {
    let mut day = when::day(when::now());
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
            let (Job::Newest(w) | Job::Learn(w, _) | Job::Detail(w, ..)) = &job;
            let Some(w) = s.watch(*w) else { continue };
            (job, w.query.clone(), w.category)
        };
        let result = match job {
            Job::Newest(w) => look(app, w, &query, category),
            Job::Learn(w, page) => {
                let r = app.client().search(&query, category, false, page);
                r.map(|p| learn(app, w, page, p.ads, &query))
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

/// One look at the newest ads; at the second page too when more came in than one holds.
fn look(app: &App, w: u32, query: &str, category: Option<u32>) -> Result<(), Trouble> {
    let page = app.client().search(query, category, true, 1)?;
    if newest(app, w, page.ads, query) {
        let more = app.client().search(query, category, true, 2)?;
        let mut s = app.lock();
        if s.watch(w).is_some_and(|x| x.query == query) {
            let fresh = s.take(w, more.ads, false);
            decide_all(&mut s, w, fresh);
        }
    }
    app.wake.notify_all();
    Ok(())
}

/// True when nothing on the page was known: there may be more behind it.
fn newest(app: &App, w: u32, ads: Vec<Found>, query: &str) -> bool {
    let now = when::now();
    let mut s = app.lock();
    fine(&mut s);
    // edited or removed while we were asking
    let Some(x) = s.watch(w).filter(|x| x.query == query) else { return false };
    let first = x.last.is_none() && x.learned == 0;
    let missed = !first && ads.len() >= 20 && ads.iter().all(|a| !s.ads.contains_key(&(w, a.id)));
    let mut times: Vec<i64> = ads.iter().filter_map(|a| a.t).collect();
    times.sort_unstable();
    let fresh = s.take(w, ads, first);
    s.scanned();
    let night = (1..6).contains(&when::hour(now));
    if let Some(x) = s.watch_mut(w) {
        x.last = Some(now);
        // about six new ads per look: a busy search every minute, a quiet one every few
        let span = times.last().zip(times.first()).map_or(3600, |(b, a)| b - a).max(30);
        x.every = (6 * span / times.len().max(1) as i64).clamp(60, 240) * if night { 2 } else { 1 };
        x.next = now + x.every;
    }
    decide_all(&mut s, w, fresh);
    s.rev += 1;
    missed
}

fn learn(app: &App, w: u32, page: u32, ads: Vec<Found>, query: &str) {
    let mut s = app.lock();
    fine(&mut s);
    if s.watch(w).is_none_or(|x| x.query != query) {
        return;
    }
    let last = ads.len() < 20 || page >= LEARN_PAGES;
    s.take(w, ads, true);
    if last {
        s.rate_all(w);
    }
    if let Some(x) = s.watch_mut(w) {
        x.learned = if last { LEARN_PAGES } else { page };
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
        a.price = d.price.euro;
        a.vb = d.price.vb;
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
    let news = !a.old_news || a.old_price.is_some() && a.t > when::now() - 86_400;
    if good && news && !a.alerted && !a.tell && !a.gone && a.status == "new" && a.risk < risk::HIGH && !s.told_before(&a) {
        a.tell = true;
        s.put(a);
    }
}
