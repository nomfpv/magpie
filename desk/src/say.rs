//! Numbers and times as a person reads them.

pub fn count(n: i64) -> String {
    let digits = n.unsigned_abs().to_string();
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push('.');
        }
        out.push(c);
    }
    if n < 0 { format!("-{out}") } else { out }
}

pub fn eur(n: i64) -> String {
    format!("{} €", count(n))
}

pub fn price(d: &crate::api::Deal) -> String {
    match d.price {
        _ if d.free => "Gratis".into(),
        Some(p) => eur(p),
        None if d.vb => "VB".into(),
        None => "ohne Preis".into(),
    }
}

pub fn off(off: f64) -> String {
    format!("{}{} %", if off >= 0. { "−" } else { "+" }, (off.abs() * 100.).round() as i64)
}

pub fn age(s: i64) -> String {
    match s.max(0) {
        s if s < 60 => "gerade eben".into(),
        s if s < 3600 => format!("vor {} min", s / 60),
        s if s < 86400 => format!("vor {} h", s / 3600),
        s if s < 2 * 86400 => "gestern".into(),
        s => format!("vor {} Tagen", s / 86400),
    }
}

pub fn short(s: i64) -> String {
    match s.max(0) {
        s if s < 120 => format!("{s} s"),
        s if s < 3600 => format!("{} min", (s + 30) / 60),
        s => format!("{} h", (s + 1800) / 3600),
    }
}

pub fn until(s: i64) -> String {
    if s <= 1 { "gleich".into() } else { format!("in {}", short(s)) }
}

pub fn grade(g: &str) -> &'static str {
    match g {
        "krass" => "krass",
        "gut" => "gut",
        "ok" => "okay",
        _ => "normal",
    }
}

pub fn place(d: &crate::api::Deal) -> String {
    let place = if d.place.is_empty() { &d.plz } else { &d.place };
    match d.km {
        Some(km) if !place.is_empty() => format!("{place}, {} km", km.round() as i64),
        Some(km) => format!("{} km", km.round() as i64),
        None => place.clone(),
    }
}

/// What someone typed as a number: empty is none.
pub fn number(text: &str) -> Result<Option<i64>, ()> {
    let text = text.trim().trim_end_matches('€').trim().replace('.', "");
    if text.is_empty() { Ok(None) } else { text.parse::<i64>().ok().filter(|n| (0..=9_999_999).contains(n)).map(Some).ok_or(()) }
}

pub fn words(text: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for w in text.split(',').map(str::trim).filter(|w| !w.is_empty()) {
        if !out.iter().any(|o| o.eq_ignore_ascii_case(w)) {
            out.push(w.to_string());
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn as_read() {
        assert_eq!((eur(1234567), eur(80)), ("1.234.567 €".into(), "80 €".into()));
        assert_eq!((off(0.784), off(-0.1)), ("−78 %".into(), "+10 %".into()));
        assert_eq!((age(59), age(3601), age(100_000), age(900_000)), ("gerade eben".into(), "vor 1 h".into(), "gestern".into(), "vor 10 Tagen".into()));
        assert_eq!((until(0), until(45), until(600)), ("gleich".into(), "in 45 s".into(), "in 10 min".into()));
        assert_eq!((number(" 1.200 €"), number(""), number("abc"), number("-4")), (Ok(Some(1200)), Ok(None), Err(()), Err(())));
        assert_eq!(words("oled, LG ,oled,, 55 zoll"), ["oled", "LG", "55 zoll"]);
    }
}
