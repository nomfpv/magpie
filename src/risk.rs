//! Signs of fraud. They add up to a number from 0 to 100, each with a sentence, so nothing disappears silently.

use crate::{site::Detail, when, words};

pub struct Input<'a> {
    pub title: &'a str,
    pub text: &'a str,
    pub price: Option<u32>,
    pub off: Option<f64>,
    pub fair: Option<f64>,
    pub detail: Option<&'a Detail>,
    pub picture: bool,
    pub shipping: bool,
    /// The same text stands in ads from other places.
    pub copies: usize,
    pub now: i64,
}

pub struct Risk {
    pub points: u32,
    pub reasons: Vec<(bool, String)>,
}

pub const WATCH: u32 = 35;
pub const HIGH: u32 = 65;

const PAYMENT: &[(&str, i32, &str)] = &[
    ("freunde und familie", 40, "Will PayPal „Freunde“: kein Käuferschutz"),
    ("freunde familie", 40, "Will PayPal „Freunde“: kein Käuferschutz"),
    ("paypal freunde", 40, "Will PayPal „Freunde“: kein Käuferschutz"),
    ("paypal friends", 40, "Will PayPal „Freunde“: kein Käuferschutz"),
    ("vorkasse", 18, "Will Vorkasse"),
    ("vorab ueberweis", 22, "Will Geld vorab"),
    ("western union", 60, "Will Geld per Western Union"),
    ("paysafe", 60, "Will Paysafecard"),
    ("gutscheinkarte", 45, "Will Gutscheinkarten"),
    ("treuhand", 40, "Spricht von einem Treuhanddienst"),
    ("spedition", 14, "Lieferung per Spedition"),
    ("im ausland", 30, "Verkäufer angeblich im Ausland"),
    ("whatsapp", 24, "Will über WhatsApp schreiben"),
    ("whats app", 24, "Will über WhatsApp schreiben"),
    ("telegram", 40, "Will über Telegram schreiben"),
    ("bitcoin", 45, "Will Kryptowährung"),
    ("krypto", 40, "Will Kryptowährung"),
    ("zahlungslink", 40, "Schickt einen Zahlungslink"),
    ("bezahllink", 40, "Schickt einen Zahlungslink"),
    ("echtzeitueberweisung", 14, "Will Echtzeitüberweisung"),
    ("kurier", 25, "Ein Kurier soll es abwickeln"),
    ("nur versand", 16, "Nur Versand, keine Abholung"),
    ("keine abholung", 20, "Keine Abholung möglich"),
    ("abholung nicht moeglich", 20, "Keine Abholung möglich"),
];

pub fn look(i: &Input) -> Risk {
    let mut points = 8i32;
    let mut reasons: Vec<(bool, String)> = Vec::new();
    let mut add = |p: i32, s: String| {
        points += p;
        if !reasons.iter().any(|r| r.1 == s) {
            reasons.push((p < 0, s));
        }
    };
    let all = format!("{} {}", i.title, i.detail.map_or(i.text, |d| &d.text));
    let plain = words::tokens(&all).join(" ");
    let mut said = Vec::new();
    for (phrase, p, why) in PAYMENT {
        let Some(at) = plain.find(phrase) else { continue };
        let before: Vec<&str> = plain[..at].split(' ').rev().skip(1).take(2).collect();
        let denied = before.iter().any(|w| matches!(*w, "kein" | "keine" | "nicht" | "ohne"));
        if !denied && !said.contains(why) {
            said.push(*why);
            add(*p, (*why).into());
        }
    }
    if mail(&all) {
        add(35, "E-Mail-Adresse im Text: will weg von Kleinanzeigen".into());
    }
    if iban(&all) {
        add(30, "Kontonummer (IBAN) im Text".into());
    }
    if abroad(&all) {
        add(35, "Telefonnummer aus dem Ausland".into());
    }
    if phone(&all) {
        add(12, "Telefonnummer im Text".into());
    }
    let worth = i.fair.unwrap_or(0.0);
    let off = i.off.unwrap_or(0.0);
    if off > 0.6 && worth > 120.0 && i.price.unwrap_or(0) > 0 {
        add(if off > 0.75 { 30 } else { 18 }, "Verdächtig billig".into());
    }
    if !i.picture {
        add(14, "Kein Bild".into());
    }
    if i.copies > 0 {
        add(38, format!("Gleicher Text steht in {} Anzeigen aus anderen Orten", i.copies));
    }
    if let Some(d) = i.detail {
        if let Some(since) = d.since.as_deref().and_then(when::date) {
            let age = when::day(i.now) - since;
            match age {
                ..=7 => add(30, if age <= 0 { "Konto von heute".into() } else { format!("Konto erst {age} {} alt", if age == 1 { "Tag" } else { "Tage" }) }),
                8..=45 => add(20, format!("Konto erst {age} Tage alt")),
                46..=180 => add(7, "Konto unter einem halben Jahr alt".into()),
                1096.. => add(-14, format!("Konto seit {} Jahren", age / 365)),
                _ => add(-4, "Konto über ein halbes Jahr alt".into()),
            }
        }
        let (bad, good): (Vec<_>, Vec<_>) = d.badges.iter().cloned().partition(|b| b.to_uppercase().starts_with("NA JA"));
        if !bad.is_empty() {
            add(18, "Schlechte Bewertungen: „Na ja“".into());
        }
        if d.badges.is_empty() {
            if worth > 150.0 {
                add(6, "Noch keine Bewertungen".into());
            }
        } else if !good.is_empty() {
            add(-8 * good.len().min(3) as i32, good.join(", "));
        }
        if d.direct_buy {
            add(-10, "Bezahlen mit Käuferschutz möglich".into());
        }
        if d.commercial {
            add(-5, "Gewerblicher Anbieter".into());
        }
        if d.pictures == 1 && worth > 150.0 {
            add(6, "Nur ein Bild".into());
        }
    }
    if !i.shipping && !plain.contains("nur versand") {
        add(-6, "Abholung: ansehen, dann zahlen".into());
    }
    for good in ["rechnung", "vor ort test", "gerne test", "kassenbon"] {
        if plain.contains(good) {
            add(-5, if good == "rechnung" || good == "kassenbon" { "Rechnung vorhanden".into() } else { "Test vor Ort möglich".into() });
            break;
        }
    }
    // the worst first
    reasons.sort_by_key(|r| r.0);
    Risk { points: points.clamp(0, 100) as u32, reasons }
}

fn mail(s: &str) -> bool {
    s.split_whitespace().any(|w| w.split_once('@').is_some_and(|(a, b)| a.len() > 1 && b.contains('.') && b.len() > 4))
}

/// DE12 3456 ...
fn iban(s: &str) -> bool {
    let c: Vec<char> = s.chars().filter(|c| !c.is_whitespace()).collect();
    c.windows(22).enumerate().any(|(i, w)| w[0] == 'D' && w[1] == 'E' && w[2..].iter().all(char::is_ascii_digit) && !(i > 0 && c[i - 1].is_ascii_uppercase()))
}

/// A number of a country nobody here sells from; the neighbours do.
fn abroad(s: &str) -> bool {
    s.match_indices('+').any(|(i, _)| {
        let d: String = s[i + 1..].chars().take_while(|c| c.is_ascii_digit() || matches!(c, ' ' | '/' | '-' | '(' | ')')).filter(char::is_ascii_digit).collect();
        (10..=14).contains(&d.len()) && !["49", "43", "41", "31", "32", "33", "352", "420", "45", "48"].iter().any(|p| d.starts_with(p))
    })
}

fn phone(s: &str) -> bool {
    let mut run = String::new();
    for c in s.chars().chain(['x']) {
        match c {
            '0'..='9' => run.push(c),
            '+' if run.is_empty() => {}
            ' ' | '/' | '-' if !run.is_empty() => {}
            _ => {
                if (10..=14).contains(&run.len()) && ["015", "016", "017", "49"].iter().any(|p| run.starts_with(p)) {
                    return true;
                }
                run.clear();
            }
        }
    }
    false
}

/// A price in the text that makes the one in the ad a decoy ("1 €", text says "VB 350").
pub fn real_price(text: &str, asked: u32) -> Option<u32> {
    let t = text.to_lowercase().replace("euro", "€");
    let mut best = None;
    for (i, _) in t.match_indices('€') {
        let before = t[..i].trim_end();
        let digits: String = before.chars().rev().take_while(|c| c.is_ascii_digit() || *c == '.').collect::<String>().chars().rev().filter(char::is_ascii_digit).collect();
        let Ok(n) = digits.parse::<u32>() else { continue };
        let lead = before.trim_end_matches(|c: char| c.is_ascii_digit() || c == '.' || c == ',');
        let lead = lead.trim_end().rsplit(' ').next().unwrap_or("");
        // what it once cost, what shipping costs
        let ours = ["vb", "preis", "festpreis", "für", "verhandlungsbasis", "vb:", "preis:", "festpreis:", "vhb"].contains(&lead);
        if ours && n <= 100_000 {
            best = best.max(Some(n));
        }
    }
    best.filter(|b| *b >= asked.saturating_mul(3) && *b >= 15)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn seller(since: &str, badges: &[&str], text: &str) -> Detail {
        Detail { since: Some(since.into()), badges: badges.iter().map(|b| b.to_string()).collect(), text: text.into(), pictures: 4, ..Detail::default() }
    }

    fn points(d: &Detail, off: f64, fair: f64) -> u32 {
        look(&Input { title: "LG OLED 55", text: "", price: Some(200), off: Some(off), fair: Some(fair), detail: Some(d), picture: true, shipping: true, copies: 0, now: 1_798_294_865 }).points
    }

    #[test]
    fn adds_up() {
        assert!(points(&seller("21.01.2012", &["TOP Zufriedenheit"], "Läuft super"), 0.65, 600.0) < WATCH);
        assert!(points(&seller("24.12.2026", &[], "Bitte per WhatsApp melden, PayPal Freunde"), 0.7, 600.0) >= HIGH);
        let new = points(&seller("20.12.2026", &[], "Wegen Umzug abzugeben"), 0.4, 600.0);
        assert!((WATCH..HIGH).contains(&new), "{new}");
        assert!(points(&seller("21.01.2012", &[], "Keine Vorkasse, kein WhatsApp"), 0.3, 600.0) < WATCH);
    }

    #[test]
    fn finds_contacts_and_decoys() {
        assert!(phone("Tel 0151 / 234 567 89") && !phone("Modell 42PFL5405 1234567890123456"));
        assert!(iban("Konto DE12 3456 7890 1234 5678 90 bitte") && !iban("Modell DE123456") && abroad("Schreib +44 7911 123456") && !abroad("+49 151 23456789") && !abroad("PS5 +2 Controller"));
        assert!(mail("schreib an kim@example.com") && !mail("50@home"));
        assert_eq!(real_price("Preis 350€, Neupreis 900 €", 1), Some(350));
        assert_eq!(real_price("Neupreis war 900 €", 100), None);
    }
}
