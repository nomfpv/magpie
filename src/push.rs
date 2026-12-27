//! Tells the phone. One JSON request to an address of your own (`MAGPIE_PUSH_URL`), signed with a token from a file.

use crate::engine::App;
use crate::state::{Ad, Quiet, State};
use crate::{risk, when};
use serde_json::{Value, json};
use std::time::Duration;
use ureq::tls::{Certificate, RootCerts, TlsConfig};

pub struct Door {
    url: String,
    token: String,
    agent: ureq::Agent,
}

/// More than this per hour is noise, not news. The best go first.
const PER_HOUR: usize = 10;

impl Door {
    pub fn from_env() -> Result<Option<Door>, String> {
        let Ok(url) = std::env::var("MAGPIE_PUSH_URL") else { return Ok(None) };
        let read = |name: &str| std::env::var(name).ok().map(|f| std::fs::read(&f).map_err(|e| format!("{f}: {e}"))).transpose();
        let token = read("MAGPIE_PUSH_TOKEN_FILE")?.map(|b| String::from_utf8_lossy(&b).trim().to_string()).unwrap_or_default();
        let mut tls = TlsConfig::builder();
        // the certificate of a server at home, trusted for this one address only
        if let Some(pem) = read("MAGPIE_PUSH_CERT")? {
            let cert = Certificate::from_pem(&pem).map_err(|e| e.to_string())?;
            tls = tls.root_certs(RootCerts::from(std::iter::once(cert)));
        }
        let agent = ureq::Agent::config_builder().timeout_global(Some(Duration::from_secs(15))).http_status_as_error(false).tls_config(tls.build()).build().new_agent();
        Ok(Some(Door { url, token, agent }))
    }

    pub fn send(&self, args: &Value) -> Result<(), String> {
        let mut r = self.agent.post(&self.url).header("X-Magpie", &self.token).send_json(json!({"verb": "do", "name": "deal", "args": args})).map_err(|e| e.to_string())?;
        let answer: Value = r.body_mut().read_json().map_err(|_| format!("HTTP {}", r.status().as_u16()))?;
        if answer["ok"] == true { Ok(()) } else { Err(answer["error"].as_str().unwrap_or("abgelehnt").into()) }
    }
}

fn is_quiet(q: Option<Quiet>, hour: u32) -> bool {
    q.is_some_and(|q| if q.from <= q.to { (q.from..q.to).contains(&hour) } else { hour >= q.from || hour < q.to })
}

/// Few lines that say everything: price against worth, where, what to watch out for.
fn message(s: &State, a: &Ad) -> Value {
    let asked = f64::from(a.price.unwrap_or(0));
    let price = if a.free { "Geschenkt".into() } else { a.price.map_or("VB".into(), |p| format!("{p} €{}", if a.vb { " VB" } else { "" })) };
    let worth = a.fair.filter(|f| a.confidence >= 0.25 && *f > asked && (a.free || a.price.is_some()));
    let mut body = match worth {
        Some(f) if a.resale.is_some() => {
            let year = if a.year > 0 { format!("Von {}, b", a.year) } else { "B".into() };
            let new = s.seen(a).and_then(|l| l.new).map_or(String::new(), |n| format!(", neu {n} €"));
            format!("{year}ringt gebraucht {f:.0} €{new} (-{:.0} %)\n{}", 100.0 * (1.0 - asked / f), a.place)
        }
        Some(f) => format!("{price} statt etwa {f:.0} € (-{:.0} %)\n{}", 100.0 * (1.0 - asked / f), a.place),
        None => format!("{price}\n{}", a.place),
    };
    if let Some(km) = s.km(a) {
        body.push_str(&format!(", {km} km"));
    }
    if a.shipping {
        body.push_str(", Versand möglich");
    }
    if a.risk >= risk::WATCH
        && let Some((_, why)) = a.reasons.iter().find(|r| !r.0 && !r.1.starts_with(crate::eye::SAYS))
    {
        body.push_str(&format!("\nVorsicht: {why}"));
    }
    if let Some(l) = s.seen(a) {
        body.push_str(&format!("\n{}{}", crate::eye::SAYS, l.line));
    } else if s.judged {
        body.push_str("\nNoch ungeprüft, die KI hat nicht rechtzeitig geantwortet");
    }
    let hot = s.grade(a) == "krass";
    // which one it is says more than whatever the seller wrote above it
    let title = if !a.model.is_empty() && a.resale.is_some() { format!("{} für {price}", a.model) } else { a.title.clone() };
    let offer = s.offers(a).into_iter().find(|o| o.recommended).map(|o| o.text);
    json!({"key": format!("deal:{}", a.id), "title": title, "body": body, "url": a.url(), "copy": offer, "hot": hot})
}

pub fn run(app: &App) {
    let Some(door) = &app.push else { return };
    let mut sent: Vec<i64> = Vec::new();
    let mut pause = 5;
    loop {
        let now = when::now();
        sent.retain(|t| now - t < 3600);
        let next = {
            let mut s = app.lock();
            let quiet = is_quiet(s.settings.quiet, when::hour(now));
            // what waited too long is no news any more
            let stale: Vec<Ad> = s.ads.values().filter(|a| a.tell && (now - a.seen.max(a.checked.unwrap_or(0)) > 14 * 3600 || !s.settings.push || a.gone || a.status != "new")).cloned().collect();
            for mut a in stale {
                a.tell = false;
                s.put(a);
            }
            // a moment for the second look, so that nobody runs for a remote control
            let held = |a: &Ad| app.eye.as_ref().zip(s.watch(a.watch)).is_some_and(|(e, w)| s.seen(a).is_none() && e.awaited(&s.settings.ai, w, a));
            let holding = s.ads.values().any(|a| a.tell && held(a));
            let best = s.ads.values().filter(|a| a.tell && !held(a)).max_by(|a, b| a.score.total_cmp(&b.score));
            match best {
                Some(a) if !quiet && sent.len() < PER_HOUR => ((a.watch, a.id), a.price, message(&s, a), s.offers(a).into_iter().find(|o| o.recommended).and_then(|o| o.price)),
                _ => {
                    // a finished check wakes us; the clock alone is enough for the end of the quiet hours
                    let wait = if holding && !quiet { 5 } else if best.is_some() { 60 } else { 3600 };
                    drop(app.wake.wait_timeout(s, Duration::from_secs(wait)));
                    continue;
                }
            }
        };
        let (key, price, mut message, offer) = next;
        // the button to send it only where sending works
        if let Some(o) = offer.filter(|_| app.hand.as_ref().is_some_and(|h| h.view()["login"] == true)) {
            message["offer"] = key.1.into();
            message["body"] = format!("{}\nDein Angebot: {o} €", message["body"].as_str().unwrap_or("")).into();
        }
        match door.send(&message) {
            Ok(()) => {
                pause = 5;
                sent.push(now);
                let mut s = app.lock();
                if let Some(mut a) = s.ads.get(&key).cloned() {
                    a.tell = false;
                    // cheaper again in the meantime: that is another message
                    a.alerted = a.price == price;
                    s.put(a);
                }
            }
            Err(e) => {
                eprintln!("the phone could not be told: {e}");
                std::thread::sleep(Duration::from_secs(pause));
                pause = (pause * 2).min(600);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quiet_hours() {
        let q = |f, t| Some(Quiet { from: f, to: t });
        assert!(is_quiet(q(23, 7), 2) && is_quiet(q(23, 7), 23) && !is_quiet(q(23, 7), 7));
        assert!(is_quiet(q(1, 6), 3) && !is_quiet(q(1, 6), 6) && !is_quiet(None, 3));
    }
}
