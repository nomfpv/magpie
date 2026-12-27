//! The page and its JSON. Meant for the home network: no login, so requests from foreign websites are refused.

use crate::engine::App;
use crate::state::{Ad, Settings, Watch, hist, shelves};
use crate::{geo, when};
use serde_json::{Value, json};
use std::io::Read;
use tiny_http::{Header, Method, Request, Response, Server};

const CSP: &str = "default-src 'self'; img-src 'self' data: https://img.kleinanzeigen.de; style-src 'self' 'unsafe-inline'; frame-ancestors 'none'; base-uri 'none'";
const BODY_MAX: u64 = 64 << 10;

macro_rules! files {
    ($($name:literal => $kind:literal),* $(,)?) => {
        fn file(name: &str) -> Option<(&'static [u8], &'static str)> {
            match name {
                $($name => Some((include_bytes!(concat!("../web/", $name)), $kind)),)*
                _ => None,
            }
        }
    };
}

files! {
    "index.html" => "text/html; charset=utf-8",
    "app.css" => "text/css; charset=utf-8",
    "app.js" => "text/javascript; charset=utf-8",
    "icon.svg" => "image/svg+xml",
    "icon-180.png" => "image/png",
    "manifest.webmanifest" => "application/manifest+json",
    "mono-regular.woff2" => "font/woff2",
    "mono-medium.woff2" => "font/woff2",
}

type Answer = Result<Value, (u16, String)>;

fn no<T>(line: &str) -> Result<T, (u16, String)> {
    Err((400, line.into()))
}

pub fn run(app: &App, server: &Server) {
    while let Ok(mut r) = server.recv() {
        let answer = route(app, &mut r);
        let head = |k: &str, v: &str| Header::from_bytes(k, v).expect("a valid header");
        let (code, data, kind) = match answer {
            Ok(Some(x)) => x,
            Ok(None) => (404, b"{\"error\":\"Das gibt es hier nicht.\"}".to_vec(), "application/json"),
            Err((code, line)) => (code, json!({"error": line}).to_string().into_bytes(), "application/json"),
        };
        let cache = if kind == "font/woff2" { "max-age=604800" } else { "no-cache" };
        let response = Response::from_data(data).with_status_code(code).with_header(head("Content-Type", kind)).with_header(head("Cache-Control", cache))
            .with_header(head("Content-Security-Policy", CSP)).with_header(head("X-Content-Type-Options", "nosniff")).with_header(head("Referrer-Policy", "no-referrer"));
        let _ = r.respond(response);
    }
}

type Sent = (u16, Vec<u8>, &'static str);

fn route(app: &App, r: &mut Request) -> Result<Option<Sent>, (u16, String)> {
    let url = r.url().to_string();
    let (path, query) = url.split_once('?').unwrap_or((&url, ""));
    if !path.starts_with("/api/") {
        let name = path.trim_start_matches('/');
        let name = if name.is_empty() { "index.html" } else { name };
        // while working on the page: straight from the folder
        if let Ok(dir) = std::env::var("MAGPIE_WEB")
            && let Some((_, kind)) = file(name)
        {
            return Ok(std::fs::read(std::path::Path::new(&dir).join(name)).ok().map(|b| (200, b, kind)));
        }
        return Ok(file(name).map(|(b, k)| (200, b.to_vec(), k)));
    }
    let head = |name: &'static str| r.headers().iter().find(|h| h.field.equiv(name)).map(|h| h.value.as_str().to_string());
    guard(head("Host").as_deref(), head("Origin").as_deref())?;
    let mut body = Value::Null;
    if *r.method() != Method::Get && *r.method() != Method::Delete {
        // a form of another website cannot send this type without asking first
        if !head("Content-Type").is_some_and(|c| c.starts_with("application/json")) {
            return Err((415, "Nur JSON.".into()));
        }
        let mut raw = Vec::new();
        r.as_reader().take(BODY_MAX).read_to_end(&mut raw).map_err(|e| (400, e.to_string()))?;
        body = if raw.is_empty() { json!({}) } else { serde_json::from_slice(&raw).map_err(|_| (400, "Das war kein gültiges JSON.".to_string()))? };
    }
    let parts: Vec<&str> = path["/api/".len()..].split('/').collect();
    let arg = |k: &str| query.split('&').find_map(|p| p.strip_prefix(k)?.strip_prefix('=')).unwrap_or("");
    let answer = match (r.method(), parts.as_slice()) {
        (Method::Get, ["state"]) => {
            let mut v = {
                let mut s = app.lock();
                s.judged = app.judged(&s);
                s.view()
            };
            v["ai"] = app.eye.as_ref().map_or_else(|| json!({"able": false}), |e| e.view(v["settings"]["ai"].as_str().unwrap_or("")));
            Ok(v)
        }
        (Method::Get, ["deals"]) => {
            let mut s = app.lock();
            s.judged = app.judged(&s);
            Ok(s.deals(arg("watch").parse().ok(), arg("view"), arg("order") == "best", arg("limit").parse().unwrap_or(100).min(500)))
        }
        (Method::Get, ["deals", id]) => {
            let s = app.lock();
            id.parse().ok().and_then(|id: u64| best(s.ads.values().filter(|a| a.id == id))).map(|a| json!({"deal": s.deal(a)})).ok_or((404, "Diese Anzeige kenne ich nicht mehr.".into()))
        }
        (Method::Post, ["deals", id]) => status(app, id, &body),
        (Method::Post, ["deals", id, "send"]) => send(app, id, &body),
        (Method::Get, ["account"]) => Ok(app.hand.as_ref().map_or_else(|| json!({"able": false, "login": false, "window": false}), |h| h.view())),
        (Method::Post, ["account", what @ ("login" | "logout")]) => match &app.hand {
            None => no("Der Sende-Dienst ist nicht eingerichtet."),
            Some(h) => h.ask(what, Some(json!({}))).map_err(|e| (502, e)).and_then(|v| {
                if v["ok"] == true { Ok(json!({"port": h.port, "path": v["path"], "secure": v["secure"]})) } else { Err((502, v["line"].as_str().unwrap_or("Ging nicht.").into())) }
            }),
        },
        (Method::Post, ["watches"]) => create(app, &body),
        (Method::Put, ["watches", id]) => change(app, id, &body),
        (Method::Delete, ["watches", id]) => {
            let mut s = app.lock();
            match id.parse().ok().filter(|id| s.watch(*id).is_some()) {
                Some(id) => {
                    s.remove_watch(id);
                    Ok(json!({}))
                }
                None => Err((404, "Diese Suche gibt es nicht mehr.".into())),
            }
        }
        (Method::Post, ["watches", id, "scan"]) => {
            let mut s = app.lock();
            // twice in a row brings nothing
            let now = when::now();
            if let Some(w) = id.parse().ok().and_then(|id| s.watch_mut(id)) {
                w.next = w.last.map_or(now, |l| (l + 15).max(now));
            }
            drop(s);
            app.wake.notify_all();
            Ok(json!({}))
        }
        (Method::Post, ["preview"]) => preview(app, &body),
        (Method::Put, ["settings"]) => settings(app, &body),
        (Method::Post, ["test"]) => match &app.push {
            None => no("Es ist noch kein Empfänger für Benachrichtigungen eingerichtet."),
            Some(door) => {
                let m = json!({"key": "deal:test", "title": "magpie ist verbunden", "body": "So kommen die Deals bei dir an.", "url": "https://www.kleinanzeigen.de/", "copy": null, "hot": false});
                door.send(&m).map(|()| json!({"line": "Test ist raus, schau aufs iPhone."})).map_err(|e| (502, format!("Kam nicht an: {e}")))
            }
        },
        _ => return Ok(None),
    };
    answer.map(|v| Some((200, v.to_string().into_bytes(), "application/json")))
}

/// Only pages that came from here may ask, and only under an address (not a foreign name that was pointed at us).
fn guard(host: Option<&str>, origin: Option<&str>) -> Result<(), (u16, String)> {
    let host = host.unwrap_or("");
    let name = host.rsplit_once(':').map_or(host, |x| x.0).trim_matches(['[', ']']);
    let mine = std::env::var("MAGPIE_HOST").unwrap_or_default();
    let known = name == "localhost" || name.parse::<std::net::IpAddr>().is_ok() || mine.split(',').any(|m| !m.is_empty() && m.trim() == name);
    let same = origin.is_none_or(|o| o.split_once("://").is_some_and(|x| x.1 == host));
    if known && same { Ok(()) } else { Err((403, "Diese Adresse ist nicht freigegeben.".into())) }
}

/// The same ad in several searches: the one that rates it best.
fn best<'a>(v: impl Iterator<Item = &'a Ad>) -> Option<&'a Ad> {
    v.max_by(|a, b| a.fits.cmp(&b.fits).then(a.score.total_cmp(&b.score)))
}

fn status(app: &App, id: &str, body: &Value) -> Answer {
    let new = body["status"].as_str().unwrap_or("");
    if !["new", "saved", "contacted", "hidden"].contains(&new) {
        return no("Diesen Status gibt es nicht.");
    }
    let mut s = app.lock();
    let mine: Vec<Ad> = s.ads.values().filter(|a| id.parse() == Ok(a.id)).cloned().collect();
    if mine.is_empty() {
        return Err((404, "Diese Anzeige kenne ich nicht mehr.".into()));
    }
    for mut a in mine {
        a.status = new.into();
        s.put(a);
    }
    Ok(json!({}))
}

/// Takes over what was sent, leaves the rest. Null clears a limit.
fn apply(w: &mut Watch, b: &Value) -> Result<(), (u16, String)> {
    let text = |v: &Value| v.as_str().map(|s| s.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(80).collect::<String>());
    let list = |v: &Value| v.as_array().map(|a| a.iter().filter_map(&text).filter(|s| !s.is_empty()).take(30).collect::<Vec<_>>());
    let number = |v: &Value| v.as_u64().map(|n| n.min(10_000_000) as u32);
    if let Some(q) = b.get("query").and_then(text) {
        w.query = q;
    }
    if w.query.chars().filter(|c| c.is_alphanumeric()).count() < 2 {
        return no("Wonach soll ich suchen?");
    }
    if let Some(n) = b.get("name").and_then(text) {
        w.name = n;
    }
    if w.name.is_empty() {
        w.name = w.query.clone();
    }
    if let Some(t) = b.get("wish").and_then(Value::as_str) {
        w.wish = t.trim().chars().take(600).collect();
    }
    if let Some(l) = b.get("must").and_then(list) {
        w.must = l;
    }
    if let Some(l) = b.get("not").and_then(list) {
        w.not = l;
    }
    for (k, to) in [("price_min", &mut w.price_min), ("price_max", &mut w.price_max), ("year_min", &mut w.year_min), ("radius_km", &mut w.radius_km), ("category", &mut w.category)] {
        if let Some(v) = b.get(k) {
            *to = number(v);
        }
    }
    for (k, to) in [("shipping", &mut w.shipping), ("defects", &mut w.defects), ("commercial", &mut w.commercial), ("active", &mut w.active)] {
        if let Some(v) = b.get(k).and_then(Value::as_bool) {
            *to = v;
        }
    }
    if let Some(l) = b.get("level").and_then(Value::as_str) {
        if !["krass", "gut", "alles"].contains(&l) {
            return no("Diese Stufe gibt es nicht.");
        }
        w.level = l.into();
    }
    if w.year_min.is_some_and(|y| !(1950..2100).contains(&y)) {
        return no("Das Baujahr ist eine Jahreszahl wie 2021.");
    }
    if w.price_min.zip(w.price_max).is_some_and(|(a, b)| a > b) {
        return no("Der Mindestpreis liegt über dem Höchstpreis.");
    }
    Ok(())
}

/// One press, one message.
fn send(app: &App, id: &str, body: &Value) -> Answer {
    let Some(hand) = &app.hand else { return no("Der Sende-Dienst ist nicht eingerichtet.") };
    let id: u64 = id.parse().map_err(|_| (400, "Diese Anzeige kenne ich nicht.".to_string()))?;
    // the button on the phone sends no words of its own
    let ready = body["text"].is_null().then(|| {
        let s = app.lock();
        best(s.ads.values().filter(|a| a.id == id)).and_then(|a| s.offers(a).into_iter().find(|o| o.recommended)).map(|o| o.text)
    }).flatten().unwrap_or_default();
    let text = body["text"].as_str().unwrap_or(&ready).trim();
    if !(3..=2000).contains(&text.chars().count()) {
        return no("Die Nachricht ist leer oder zu lang.");
    }
    let dry = body["dry"] == true;
    let now = when::now();
    let (url, name) = {
        let mut s = app.lock();
        let Some(a) = best(s.ads.values().filter(|a| a.id == id)).cloned() else { return Err((404, "Diese Anzeige kenne ich nicht mehr.".into())) };
        if a.sent.is_some() && body["again"] != true && !dry {
            return Err((409, "Du hast hier schon geschrieben.".into()));
        }
        let ids: std::collections::HashSet<u64> = s.ads.values().filter(|a| a.sent.is_some_and(|t| now - t < 3600)).map(|a| a.id).collect();
        if ids.len() >= crate::hand::PER_HOUR && !dry {
            return Err((429, "Acht Nachrichten in einer Stunde sind genug, sonst sperrt Kleinanzeigen dein Konto. Kopieren geht weiter.".into()));
        }
        if !dry {
            // before it goes out: a second press, or an answer that gets lost, must not send it twice
            mark(&mut s, id, Some(now), text);
        }
        (a.url(), s.settings.name.clone())
    };
    let r = hand.ask("send", Some(json!({"url": url, "text": text, "name": name, "dry": dry})));
    let Ok(v) = r else {
        // it may be out: stays marked
        return Err((502, "Keine Antwort vom Sende-Dienst. Schau bei Kleinanzeigen nach, ob die Nachricht raus ist.".into()));
    };
    let line = v["line"].as_str().unwrap_or("Ging nicht.").to_string();
    if v["ok"] == true {
        if !dry {
            let mut s = app.lock();
            for mut a in s.ads.values().filter(|a| a.id == id).cloned().collect::<Vec<_>>() {
                a.status = "contacted".into();
                s.put(a);
            }
        }
        return Ok(json!({"sent": v["sent"], "line": line, "picture": v["picture"]}));
    }
    // it stopped before the button: nothing went out
    if !dry && v["pressed"] == false {
        mark(&mut app.lock(), id, None, "");
    }
    Err((if v["why"] == "login" { 401 } else { 502 }, line))
}

fn mark(s: &mut crate::state::State, id: u64, sent: Option<i64>, said: &str) {
    for mut a in s.ads.values().filter(|a| a.id == id).cloned().collect::<Vec<_>>() {
        (a.sent, a.said) = (sent, said.into());
        s.put(a);
    }
}

fn create(app: &App, body: &Value) -> Answer {
    let mut s = app.lock();
    if s.watches.len() >= 40 {
        return no("Mehr als 40 Suchen gehen nicht, das würde zu oft fragen.");
    }
    let mut w = Watch { radius_km: s.settings.radius_km, ..Watch::default() };
    apply(&mut w, body)?;
    let id = s.add_watch(w);
    let view = s.watch(id).map(|w| s.watch_view(w)).unwrap_or_default();
    drop(s);
    app.wake.notify_all();
    Ok(view)
}

fn change(app: &App, id: &str, body: &Value) -> Answer {
    let mut s = app.lock();
    let Some(old) = id.parse().ok().and_then(|id| s.watch(id)).cloned() else { return Err((404, "Diese Suche gibt es nicht mehr.".into())) };
    let mut new = old.clone();
    apply(&mut new, body)?;
    let id = new.id;
    let other_thing = new.query != old.query;
    if other_thing {
        (new.learned, new.last, new.created) = (0, None, crate::when::now());
    }
    // another reach or other prices: what already stands there has to be gone through again
    let reach = |w: &Watch| (w.query.clone(), w.category, w.radius_km, w.shipping, w.price_min, w.price_max);
    if reach(&new) != reach(&old) {
        new.swept = 0;
        s.sweep.remove(&id);
    }
    if other_thing || new.category != old.category || (new.active && !old.active) {
        new.next = 0;
    }
    if let Some(w) = s.watch_mut(id) {
        *w = new;
    }
    s.save();
    if other_thing {
        s.forget(id);
    } else {
        // other rules, other things to compare with
        s.learn(id);
        s.rate_all(id);
    }
    let view = s.watch(id).map(|w| s.watch_view(w)).unwrap_or_default();
    drop(s);
    app.wake.notify_all();
    Ok(view)
}

fn settings(app: &App, body: &Value) -> Answer {
    let mut s = app.lock();
    let mut all = serde_json::to_value(&s.settings).unwrap_or_default();
    for (k, v) in body.as_object().into_iter().flatten() {
        if all.get(k).is_some() {
            all[k] = v.clone();
        }
    }
    let mut new: Settings = serde_json::from_value(all).map_err(|_| (400, "Da stimmt eine Angabe nicht.".to_string()))?;
    new.plz = new.plz.trim().into();
    if !new.plz.is_empty() && !geo::known(&new.plz) {
        return no("Diese Postleitzahl kenne ich nicht.");
    }
    if new.quiet.is_some_and(|q| q.from > 23 || q.to > 23) {
        return no("Ruhezeiten sind volle Stunden von 0 bis 23.");
    }
    if !crate::eye::known(&new.ai) {
        return no("Diese KI kenne ich nicht.");
    }
    new.quiet = new.quiet.filter(|q| q.from != q.to);
    new.name = new.name.trim().chars().take(40).collect();
    new.pickup = new.pickup.trim().chars().take(60).collect();
    let moved = new.plz != s.settings.plz;
    s.settings = new;
    s.save();
    if moved {
        for id in s.watches.iter().map(|w| w.id).collect::<Vec<_>>() {
            s.rate_all(id);
        }
    }
    let out = serde_json::to_value(&s.settings).unwrap_or_default();
    drop(s);
    app.wake.notify_all();
    Ok(out)
}

fn preview(app: &App, body: &Value) -> Answer {
    let query = body["query"].as_str().unwrap_or("").trim();
    if query.chars().count() < 3 {
        return no("Gib mindestens drei Zeichen ein.");
    }
    let page = app.ask(query).map_err(|e| (503, e.to_string()))?;
    let real = |a: &&crate::site::Found| crate::words::accessory(&a.title, query).is_none() && !a.wanted && crate::words::broken(&a.title, &a.text).is_none();
    let mut prices: Vec<u32> = page.ads.iter().filter(real).filter_map(|a| a.price.euro).filter(|p| *p > 3).collect();
    prices.sort_unstable();
    let at = |q: f64| (!prices.is_empty()).then(|| prices[((prices.len() - 1) as f64 * q).round() as usize]);
    let samples: Vec<Value> = page.ads.iter().filter(real).filter(|a| a.price.euro.is_some()).take(5).map(|a| json!({"title": a.title, "price": a.price.euro, "image": a.image})).collect();
    Ok(json!({"n": prices.len(), "total": page.total, "median": at(0.5), "low": at(0.2), "high": at(0.8), "hist": hist(&prices), "categories": shelves(page.ads.iter().map(|a| a.category)), "samples": samples}))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strangers_stay_out() {
        assert!(guard(Some("192.0.2.1:3131"), None).is_ok());
        assert!(guard(Some("192.0.2.1:3131"), Some("http://192.0.2.1:3131")).is_ok());
        assert!(guard(Some("192.0.2.1:3131"), Some("https://evil.example")).is_err());
        assert!(guard(Some("evil.example:3131"), Some("http://evil.example:3131")).is_err());
    }

    #[test]
    fn rules_are_checked() {
        let mut w = Watch::default();
        assert!(apply(&mut w, &json!({"query": " "})).is_err());
        apply(&mut w, &json!({"query": "oled  55", "price_max": 600, "must": ["oled", " "], "radius_km": null})).unwrap();
        assert_eq!((w.name.as_str(), w.price_max, w.must.len(), w.radius_km), ("oled 55", Some(600), 1, None));
        assert!(apply(&mut w, &json!({"price_min": 700})).is_err());
    }
}
