//! Three ready messages: take it, fair, bold. Which one is suggested depends on how fast it will be gone.

#[derive(Clone, Copy)]
pub struct Input<'a> {
    pub id: u64,
    pub title: &'a str,
    pub price: Option<u32>,
    pub vb: bool,
    pub free: bool,
    pub fair: Option<f64>,
    pub score: f64,
    pub days: i64,
    pub lowered: bool,
    pub near: bool,
    pub shipping: bool,
    pub seller: &'a str,
    pub me: &'a str,
    pub pickup: &'a str,
}

pub struct Offer {
    pub kind: &'static str,
    pub price: Option<u32>,
    pub text: String,
    pub recommended: bool,
}

/// A sum somebody would really say.
fn round(x: f64) -> u32 {
    let step = match x {
        ..20.0 => 1.0,
        ..100.0 => 5.0,
        ..500.0 => 10.0,
        ..1500.0 => 25.0,
        _ => 50.0,
    };
    ((x / step).round() * step).max(1.0) as u32
}

pub fn offers(i: &Input) -> Vec<Offer> {
    // initials, shops and "Privat" are no names to greet
    let name = i.seller.split_whitespace().next().filter(|n| n.chars().count() > 2 && n.chars().all(char::is_alphabetic) && !n.to_lowercase().starts_with("privat"));
    let hello = name.map_or("Hallo".into(), |n| format!("Hallo {n}"));
    let bye = if i.me.is_empty() { "Viele Grüße".to_string() } else { format!("Viele Grüße\n{}", i.me) };
    let pickup = if i.pickup.is_empty() { "kurzfristig" } else { i.pickup };
    let title = short(i.title);
    let pick = |v: &[&'static str]| v[(i.id % v.len() as u64) as usize];
    let how = if i.near {
        format!("Ich kann es {pickup} abholen und zahle bar.")
    } else if i.shipping {
        "Versand wäre super, bezahlen gern über „Sicher bezahlen“.".to_string()
    } else {
        format!("Ich kann es {pickup} abholen und zahle bar.")
    };
    let Some(price) = i.price.filter(|p| *p > 1 && !i.free) else {
        let ask = if i.free { "Ich würde es gern nehmen." } else { "Was möchtest du dafür haben?" };
        return vec![Offer { kind: "sofort", price: None, text: format!("{hello},\n\nist „{title}“ noch da? {ask} {how}\n\n{bye}"), recommended: true }];
    };
    let p = f64::from(price);
    // the longer it lies there, the more can be asked for
    let patience = if i.days >= 7 { 0.07 } else if i.days >= 3 { 0.04 } else { 0.0 } + if i.lowered { 0.03 } else { 0.0 };
    let (fair, bold) = if i.vb { (0.88, 0.70) } else { (0.92, 0.80) };
    // never more than the thing is worth
    let cap = i.fair.unwrap_or(p);
    let fair = round((p * (fair - patience)).min(cap)).min(price);
    let bold = round((p * (bold - patience)).min(cap * 0.8)).min(fair);
    let kind = if i.score >= 72.0 { "sofort" } else if i.days >= 3 || i.lowered || i.score < 30.0 { "dreist" } else { "fair" };
    let mut out = vec![Offer {
        kind: "sofort",
        price: Some(price),
        text: format!("{hello},\n\nist „{title}“ noch da? Ich nehme es für {price} €, ohne Handeln. {how} {}\n\n{bye}", pick(&["Sag einfach, wann es dir passt.", "Wann passt es dir?", "Wenn du magst, machen wir es direkt fest."])),
        recommended: kind == "sofort",
    }];
    if fair < price {
        out.push(Offer {
            kind: "fair",
            price: Some(fair),
            text: format!("{hello},\n\nich hätte Interesse an „{title}“. {} {how}\n\n{bye}", pick(&["Würdest du es für {} € abgeben?", "Wären {} € für dich in Ordnung?", "Können wir uns auf {} € einigen?"]).replace("{}", &fair.to_string())),
            recommended: kind == "fair",
        });
    }
    if bold < fair {
        let push = pick(&["Dann ist es sofort weg und du hast keine Arbeit mehr damit.", "Dafür gibt es kein Hin und Her.", "Zusage reicht, dann ist es für dich erledigt."]);
        out.push(Offer {
            kind: "dreist",
            price: Some(bold),
            text: format!("{hello},\n\nich weiß, es ist weniger als du wolltest: {bold} € für „{title}“? {how} {push}\n\n{bye}"),
            recommended: kind == "dreist",
        });
    }
    if !out.iter().any(|o| o.recommended) {
        out[0].recommended = true;
    }
    out
}

/// A title as one would type it.
fn short(t: &str) -> String {
    let t = t.trim();
    if t.chars().count() <= 48 {
        return t.into();
    }
    let mut out = String::new();
    for w in t.split_whitespace() {
        if out.chars().count() + w.chars().count() > 44 {
            break;
        }
        if !out.is_empty() {
            out.push(' ');
        }
        out.push_str(w);
    }
    if out.is_empty() { t.chars().take(44).collect() } else { out.trim_end_matches([',', '-', '–', '|', '/', '(']).trim_end().into() }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn three_steps() {
        let i = Input { id: 1, title: "LG OLED 55 C2", price: Some(400), vb: true, free: false, fair: Some(420.0), score: 40.0, days: 0, lowered: false, near: true, shipping: false, seller: "Kim", me: "Alex", pickup: "heute" };
        let o = offers(&i);
        assert_eq!(o.iter().map(|o| o.price.unwrap()).collect::<Vec<_>>(), [400, 350, 280]);
        assert!(o[1].recommended && o[2].text.contains("280 €") && o[2].text.contains("heute"));
        // a steal: haggling would only lose it
        assert!(offers(&Input { score: 90.0, ..i })[0].recommended);
        assert!(offers(&Input { days: 9, ..i })[2].recommended);
        assert_eq!(offers(&Input { free: true, price: None, ..i }).len(), 1);
    }
}
