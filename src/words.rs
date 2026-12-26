//! What an ad is about, read from its words: tokens for comparing, size and storage, broken, accessory, wanted.

/// Lower case, umlauts written out, split at everything that is no letter or digit.
pub fn tokens(s: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut w = String::new();
    for c in s.chars().flat_map(char::to_lowercase).chain([' ']) {
        match c {
            'ä' => w.push_str("ae"),
            'ö' => w.push_str("oe"),
            'ü' => w.push_str("ue"),
            'ß' => w.push_str("ss"),
            c if c.is_alphanumeric() => w.push(c),
            _ if !w.is_empty() => out.push(std::mem::take(&mut w)),
            _ => {}
        }
    }
    out
}

const FILLER: &[&str] = &["und", "mit", "in", "der", "die", "das", "zu", "von", "fuer", "inkl", "ein", "eine", "einen", "verkaufe", "verkauf", "im", "am", "ist",
    "sehr", "guter", "gut", "gutem", "top", "zustand", "neu", "neuwertig", "gebraucht", "ovp", "kaum", "wie", "oder", "vb", "euro", "nur", "abholung", "versand", "stk", "stueck"];

/// The words of a title that say what the thing is. Sizes and storage are compared on their own.
pub fn telling(title: &str) -> Vec<String> {
    let mut t = tokens(title);
    t.retain(|w| !FILLER.contains(&w.as_str()) && (w.len() > 1 || w.as_bytes()[0].is_ascii_digit()));
    t.sort();
    t.dedup();
    t
}

/// Everything about an ad that may move its price, for `fit`: words, pairs that belong together ("gen 9", "x1 carbon"),
/// and what can be measured.
pub fn traits(title: &str, text: &str, category: u32, inches: Option<u32>, gb: Option<u32>, new: bool, screen: bool) -> crate::fit::Traits {
    let raw = tokens(title);
    let mut t: Vec<String> = Vec::with_capacity(raw.len());
    for w in raw {
        // "16 gb" and "16GB" are one word
        match t.last_mut() {
            Some(l) if matches!(w.as_str(), "gb" | "tb" | "zoll") && l.bytes().all(|b| b.is_ascii_digit()) => l.push_str(&w),
            _ => t.push(w),
        }
    }
    let mut words: Vec<String> = t.windows(2).filter(|p| p.iter().all(|w| w.len() <= 12 && !FILLER.contains(&w.as_str()))).map(|p| format!("{} {}", p[0], p[1])).collect();
    let number = |w: &String| w.bytes().all(|b| b.is_ascii_digit());
    words.extend(t.iter().filter(|w| !number(w) && w.len() > 1).cloned());
    words.extend(told_in_text(text));
    words.push(format!("@{category}"));
    if new {
        words.push("@new".into());
    }
    let below = tokens(text);
    // what the text says counts as its own word: "akku" there is something else than in the title
    words.extend(below.iter().take(60).filter(|w| w.len() > 3 && !number(w)).map(|w| format!("~{w}")));
    words.sort();
    words.dedup();
    let mut numbers = Vec::new();
    let mut put = |name: &'static str, none: &'static str, x: Option<f64>| match x {
        Some(x) => numbers.push((name, x)),
        None => numbers.push((none, 1.0)),
    };
    if screen {
        let size = inches.map(|i| (f64::from(i) / 45.0).ln() * 2.0);
        put("size", "no size", size);
        put("size2", "no size", size.map(|x| x * x));
    }
    put("gb", "no gb", gb.map(|g| (f64::from(g) / 256.0).ln() / 2.0));
    put("cpu", "no cpu", cpu_generation(&t).or_else(|| cpu_generation(&below)).map(|g| (f64::from(g) - 9.0) / 4.0));
    put("age", "no age", age(&t).or_else(|| age(&below)).map(|a| (f64::from(a) - 4.0) / 4.0));
    crate::fit::Traits { words, numbers }
}

/// i5-8250U: 8, i7-1185G7: 11, i9-13900: 13.
fn cpu_generation(t: &[String]) -> Option<u32> {
    let i = t.iter().position(|w| matches!(w.as_str(), "i3" | "i5" | "i7" | "i9"))?;
    t[i + 1..].iter().take(3).find_map(|w| {
        let digits = w.bytes().take_while(u8::is_ascii_digit).count();
        let n: u32 = w[..digits].parse().ok()?;
        match digits {
            3 if w.len() <= 4 => Some(1),
            // 1185G7 and 1235U are of the 11th and 12th, 8250U of the 8th
            4 if (1000..1500).contains(&n) => Some(n / 100),
            4 => Some(n / 1000),
            5 => Some(n / 1000),
            _ if w.ends_with("th") => Some(n),
            _ => None,
        }
    }).filter(|g| (1..=16).contains(g))
}

/// Years since it was built or bought: "3 Jahre alt", "Baujahr 2019", "von 2021".
fn age(t: &[String]) -> Option<u32> {
    let now = 1970 + (crate::when::now() / 31_556_952) as u32;
    let old = t.windows(3).find_map(|w| (w[1].starts_with("jahre") && w[2] == "alt").then(|| w[0].parse().ok())?);
    old.or_else(|| t.iter().filter_map(|w| w.parse::<u32>().ok()).find(|y| (2005..=now).contains(y)).map(|y| now - y)).filter(|a| *a <= 25)
}

/// Size and models that only the text names: "Samsung TV" says little, "UE55JU6050" below it everything.
pub fn told_in_text(text: &str) -> Vec<String> {
    let mut t: Vec<String> = tokens(text).into_iter().take(80).filter(|w| {
        let digits = w.bytes().filter(u8::is_ascii_digit).count();
        // no "2x", no "100hz", no serial numbers
        (4..=16).contains(&w.len()) && digits >= 2 && is_model(w) && w.as_bytes()[0].is_ascii_alphabetic()
    }).take(2).collect();
    t.dedup();
    t
}

/// Never used, still in its box.
pub fn unused(title: &str, text: &str) -> bool {
    let t = tokens(&format!("{title} {}", text.chars().take(300).collect::<String>()));
    t.iter().enumerate().any(|(i, w)| match w.as_str() {
        "neu" | "nagelneu" | "brandneu" => !t[i.saturating_sub(2)..i].iter().any(|p| matches!(p.as_str(), "wie" | "fast" | "quasi" | "nicht" | "so")) && !t.get(i + 1).is_some_and(|n| matches!(n.as_str(), "gekauft" | "preis" | "wertig")),
        "versiegelt" | "unbenutzt" | "ungeoeffnet" | "originalverpackt" | "unausgepackt" => !t[i.saturating_sub(2)..i].iter().any(|p| p == "nicht"),
        _ => false,
    })
}

/// Letters and digits in one word: nearly always a model.
pub fn is_model(w: &str) -> bool {
    w.len() >= 2 && w.bytes().any(|b| b.is_ascii_digit()) && w.bytes().any(|b| b.is_ascii_alphabetic()) && !w.ends_with("zoll") && !w.ends_with("cm")
        && !w.ends_with("gb") && !w.ends_with("tb") && !matches!(w, "4k" | "8k" | "3d" | "2x" | "1x" | "2k" | "5g" | "4g")
}

const INCHES: &[u32] = &[19, 20, 22, 23, 24, 26, 27, 28, 29, 31, 32, 34, 37, 38, 39, 40, 42, 43, 45, 46, 47, 48, 49, 50, 51, 52, 55, 58, 59, 60, 61, 63, 64, 65, 70, 74, 75, 77, 78, 82, 83, 85, 86, 98, 100];

/// Diagonal in inches, said openly or hidden in a television's model name (GQ65Q800, OLED55C2, 55PUS8007, KD-55XE80).
pub fn inches(title: &str, screen: bool) -> Option<u32> {
    let low = title.to_lowercase();
    let b = low.as_bytes();
    let mut i = 0;
    let mut hidden = None;
    while i < b.len() {
        if !b[i].is_ascii_digit() {
            i += 1;
            continue;
        }
        let from = i;
        while i < b.len() && b[i].is_ascii_digit() {
            i += 1;
        }
        let Ok(n) = low[from..i].parse::<u32>() else { continue };
        let mut rest = &low[i..];
        // 27,5 zoll
        if let Some(r) = rest.strip_prefix([',', '.']) {
            let r = r.trim_start_matches(|c: char| c.is_ascii_digit());
            if r.len() < rest.len() - 1 {
                rest = r;
            }
        }
        let unit = rest.trim_start_matches([' ', '-']);
        if (10..=110).contains(&n) && (unit.starts_with("zoll") || unit.starts_with("inch") || rest.starts_with(['"', '”', '″', '“']) || rest.starts_with("''")) {
            return Some(n);
        }
        let glued = from > 0 && b[from - 1].is_ascii_alphabetic() || i < b.len() && b[i].is_ascii_alphabetic();
        if screen && hidden.is_none() && i - from == 2 && INCHES.contains(&n) && !unit.starts_with("cm") && !unit.starts_with("hz") && !unit.starts_with("euro") && !unit.starts_with('€') {
            hidden = Some((n, glued));
        }
    }
    hidden.map(|h| h.0)
}

/// Storage in GB: "256GB", "1 TB".
pub fn storage(title: &str) -> Option<u32> {
    let t = tokens(title);
    let mut best = None;
    for (i, w) in t.iter().enumerate() {
        let digits = w.bytes().take_while(u8::is_ascii_digit).count();
        if digits == 0 {
            continue;
        }
        let unit = if digits < w.len() { &w[digits..] } else { t.get(i + 1).map_or("", String::as_str) };
        let Ok(n) = w[..digits].parse::<u32>() else { continue };
        let gb = match unit {
            "gb" => n,
            "tb" if n <= 64 => n * 1000,
            _ => continue,
        };
        // the larger one is the drive, the smaller one the memory
        best = best.max(Some(gb));
    }
    best
}

const BROKEN: &[&str] = &["defekt", "defekte", "defekter", "defektes", "kaputt", "bastler", "ersatzteile", "ersatzteilspender", "displaybruch", "displayschaden", "wasserschaden",
    "panelschaden", "sturzschaden", "gebrochen", "gerissen", "funktionslos", "ausschlachten", "reparaturbeduerftig", "displayriss", "fehlerhaft", "teildefekt"];
const NOT: &[&str] = &["nicht", "kein", "keine", "keinerlei", "keinen", "ohne", "nie", "weder", "nichts", "null"];

/// The word that says it is broken. "keine Defekte" does not count.
pub fn broken(title: &str, text: &str) -> Option<&'static str> {
    for s in [title, text] {
        let t = tokens(s);
        for (i, w) in t.iter().enumerate() {
            let Some(hit) = BROKEN.iter().find(|b| w == *b || (b.len() > 8 && w.starts_with(*b))) else { continue };
            let denied = t[i.saturating_sub(3)..i].iter().any(|p| NOT.contains(&p.as_str()));
            // "Ersatz, da der alte defekt war": the seller's reason, not this thing
            let other = t[i.saturating_sub(4)..i].iter().any(|p| matches!(p.as_str(), "alte" | "alter" | "altes" | "vorherige" | "falls" | "wenn"));
            if !denied && !other {
                return Some(hit);
            }
        }
        for (words, say) in [(&["geht", "nicht", "an"][..], "geht nicht an"), (&["ohne", "funktion"], "ohne Funktion"), (&["funktioniert", "nicht"], "funktioniert nicht"),
            (&["an", "bastler"], "an Bastler"), (&["startet", "nicht"], "startet nicht"), (&["streifen", "im", "bild"], "Streifen im Bild"), (&["icloud", "gesperrt"], "gesperrt"), (&["icloud", "sperre"], "gesperrt")]
        {
            if t.windows(words.len()).any(|w| w.iter().zip(words).all(|(a, b)| a == b)) {
                return Some(say);
            }
        }
    }
    None
}

/// Works, but not as it should. Found in the small print of most "bargains".
const FAULTS: &[(&str, &str)] = &[
    ("fleck", "Flecken"), ("streifen", "Streifen"), ("strich", "Strich im Bild"), ("bildfehler", "Bildfehler"), ("pixelfehler", "Pixelfehler"), ("farbproblem", "Farbprobleme"), ("farbstich", "Farbstich"),
    ("verfaerb", "Verfärbung"), ("hintergrundbeleuchtung", "Hintergrundbeleuchtung"), ("einbrenn", "Einbrennen"), ("eingebrannt", "Einbrennen"), ("burnin", "Einbrennen"), ("flacker", "Flackern"),
    ("wackelkontakt", "Wackelkontakt"), ("riss", "Riss"), ("sprung", "Sprung"), ("gesprungen", "Sprung"), ("aussetzer", "Aussetzer"), ("roststelle", "Rost"), ("durchgerostet", "Rost"), ("undicht", "undicht"),
    ("artefakte", "Bildfehler"), ("tonprobleme", "Tonprobleme"), ("ueberhitz", "überhitzt"), ("schimmel", "Schimmel"), ("lichthof", "Lichthof"), ("displayfehler", "Displayfehler"), ("schatten", "Schatten im Bild"),
];
const MARKS: &[(&str, &str)] = &[("kratzer", "Kratzer"), ("delle", "Delle"), ("macke", "Macken"), ("schramme", "Schrammen"), ("abplatz", "Abplatzer"), ("gebrauchsspuren", "Gebrauchsspuren")];

/// What the seller admits: the word for it, and how much of the price is left.
pub fn flaw(title: &str, text: &str) -> Option<(&'static str, f64)> {
    let t = tokens(&format!("{title} . {text}"));
    let admits = |list: &'static [(&str, &str)]| {
        t.iter().enumerate().find_map(|(i, w)| {
            let hit = list.iter().find(|(k, _)| w.starts_with(k) || (k.len() > 5 && w.contains(k)))?;
            // "keine Kratzer oder Flecken", "Kratzer: keine"
            let denied = t[i.saturating_sub(5)..i].iter().any(|p| NOT.contains(&p.as_str())) || t.get(i + 1).is_some_and(|n| n == "keine" || n == "frei" || n == "nicht");
            (!denied).then_some(hit.1)
        })
    };
    if let Some(f) = admits(FAULTS) {
        return Some((f, 0.5));
    }
    admits(MARKS).map(|m| (m, if m == "Gebrauchsspuren" { 0.97 } else { 0.9 }))
}

/// One word that makes it another model: a 3080 Ti is no 3080, an iPhone Pro no iPhone.
pub const VARIANTS: &[&str] = &["ti", "super", "pro", "max", "plus", "mini", "ultra", "lite", "xt", "xtx", "air", "fe", "slim", "digital", "se"];

const PARTS: &[&str] = &["huelle", "huellen", "case", "cover", "schutzhuelle", "schutzfolie", "panzerglas", "schutzglas", "ladekabel", "netzteil", "ladegeraet", "fernbedienung", "wandhalterung", "halterung",
    "tvhalterung", "standfuss", "standfuesse", "staender", "mainboard", "motherboard", "tcon", "backlight", "powerboard", "ersatzteil", "ersatzteile", "karton", "leerkarton", "originalverpackung", "verpackung", "anleitung",
    "bedienungsanleitung", "adapter", "kabel", "armband", "ersatzakku", "gehaeuse", "dockingstation", "kopfpolster", "ohrpolster", "aufkleber", "poster", "schrank", "lowboard", "sideboard", "sessel",
    "kuehler", "kuehlkoerper", "backplate", "wasserblock", "waterblock", "luefter", "riser", "tisch", "kommode", "regal", "moebel", "attrappe", "dummy", "reparatur", "wartung", "reparaturservice",
];
const WITH: &[&str] = &["inkl", "inklusive", "incl", "mit", "samt", "plus", "und", "nebst", "zzgl", "ohne", "integriertem", "ink"];

/// These are sold alone as often as together with the thing: "PS5 Controller", but also "PS5 2 Controller 3 Spiele".
const EXTRAS: &[&str] = &["controller", "gamepad", "dualsense", "headset", "spiel", "spiele", "game", "games", "laufwerk", "drive", "dock", "stift", "eingabestift", "palmrest", "tastatur", "faceplate", "faceplates", "ladestation",
    "lenkrad", "joystick", "akku", "batterie", "ram", "festplatte", "ssd", "buersten", "filter", "duese", "aufsatz", "ladeschale", "steelbook", "steering", "joycon", "ersatzfilter", "sattel", "laufrad", "laufraeder", "laufradsatz", "reifen", "bezug", "kissen"];
/// Words that say the whole thing is there.
const WHOLE: &[&str] = &["konsole", "bundle", "komplett", "komplettset", "set", "paket", "edition", "digital", "disc", "disk", "laptop", "notebook", "fernseher", "rennrad", "fahrrad", "staubsauger", "akkustaubsauger", "maschine", "vollautomat", "kaffeevollautomat", "sofa", "couch"];

fn extra(t: &[String], asked: &[String], title: &str) -> Option<&'static str> {
    if storage(title).is_some() || t.iter().any(|w| WHOLE.contains(&w.as_str())) {
        return None;
    }
    t.iter().enumerate().find_map(|(i, w)| {
        let hit = EXTRAS.iter().find(|e| w == *e)?;
        let along = t[i.saturating_sub(3)..i].iter().any(|p| WITH.contains(&p.as_str())) || i > 0 && (t[i - 1].len() <= 2 && t[i - 1].parse::<u32>().is_ok_and(|n| n > 1 && n < 5) && i > 1 && is_named(&t[..i - 1], asked) || matches!(t[i - 1].as_str(), "zwei" | "drei" | "viele"));
        (!along && !asked.contains(w)).then_some(*hit)
    })
}

/// The thing itself was named in full before the number: "PS5 2 Controller", not "PlayStation 5 Controller".
fn is_named(before: &[String], asked: &[String]) -> bool {
    asked.iter().all(|a| before.contains(a)) || before.iter().any(|w| *w == asked.concat() || phrasings(&asked.join(" ")).contains(w))
}

/// The accessory the ad is really about, unless the search asked for one.
pub fn accessory(title: &str, query: &str) -> Option<&'static str> {
    let asked = tokens(query);
    // everything behind "+", "&" or a bracket comes along with the thing
    let main = title.split(['+', '&', '(', '|']).next().filter(|m| m.trim().len() > 3).unwrap_or(title);
    let t = tokens(main);
    if let Some(e) = extra(&t, &asked, title) {
        return Some(e);
    }
    for (i, w) in t.iter().enumerate() {
        let hit = PARTS.iter().find(|p| w == *p || (p.len() >= 5 && w.len() > p.len() && w.ends_with(*p)));
        let Some(hit) = hit else { continue };
        if asked.iter().any(|a| a.contains(hit) || w.contains(a.as_str()) && a.len() > 4 && a.ends_with(hit)) {
            continue;
        }
        if !t[i.saturating_sub(3)..i].iter().any(|p| WITH.contains(&p.as_str())) {
            return Some(hit);
        }
    }
    None
}

/// "Ich verkaufe diesen Wasserblock für RTX 3080": the text opens with a part for the thing.
pub fn part_for(text: &str, query: &str) -> bool {
    let t: Vec<String> = tokens(text).into_iter().take(16).collect();
    let asked = tokens(query);
    (0..t.len()).any(|i| {
        let part = PARTS.iter().any(|p| t[i] == *p || (p.len() >= 5 && t[i].ends_with(*p))) && !asked.contains(&t[i]);
        // the thing itself named first means the part only comes along
        let thing = t[..i].iter().any(|w| asked.contains(w) || WITH.contains(&w.as_str()) || w == "und");
        part && !thing && t[i + 1..].iter().take(3).any(|w| w == "fuer")
    })
}

pub fn wanted(title: &str) -> bool {
    let t = tokens(title);
    matches!(t.first().map(String::as_str), Some("suche" | "gesucht" | "ankauf" | "kaufe" | "gesuch")) || t.last().is_some_and(|w| w == "gesucht") || t.iter().any(|w| w == "ankauf")
}

/// "Nur an Selbstabholer", whatever box was ticked in the form.
pub fn pickup_only(text: &str) -> bool {
    let t = tokens(text);
    let near = |a: &[&str], b: &str| (0..t.len()).any(|i| a.contains(&t[i].as_str()) && t[i + 1..].iter().take(3).any(|x| x.starts_with(b)));
    t.iter().any(|w| w.starts_with("selbstabhol")) || near(&["nur"], "abhol") || near(&["kein", "keinen", "nicht", "ohne"], "versand") || near(&["muss"], "abgeholt")
}

pub fn swap_or_rent(title: &str) -> bool {
    let t = tokens(title);
    let one = |x: &str| t.iter().any(|w| w == x);
    one("vermiete") || one("mieten") || one("vermietung") || one("verleih") || one("leihen") || one("reparatur") || one("tausche") || (one("nur") && one("tausch"))
}

/// Does the ad say `want`? Longer words may be part of a compound ("smartfernseher"), numbers must stand alone.
pub fn says(all: &[String], glued: &str, want: &str) -> bool {
    let w = tokens(want);
    if w.is_empty() {
        return true;
    }
    if w.len() > 1 {
        return w.iter().all(|x| says(all, glued, x));
    }
    let w = &w[0];
    if w.bytes().all(|b| b.is_ascii_digit()) {
        return all.iter().any(|t| t == w || t.trim_end_matches(|c: char| c.is_ascii_alphabetic()) == w);
    }
    if is_model(w) {
        return all.iter().any(|t| t.starts_with(w.as_str())) || glued.contains(w.as_str());
    }
    all.iter().any(|t| t.starts_with(w.as_str()) || (w.len() >= 4 && t.contains(w.as_str())))
}

/// "Fehrnseher", "Samsumg", "Kafeevollautomat": one slip in a long word, two in a very long one.
pub fn misspelt(all: &[String], want: &str) -> bool {
    let w = tokens(want);
    let [w] = w.as_slice() else { return false };
    if w.len() < 6 || !w.bytes().all(|b| b.is_ascii_lowercase()) {
        return false;
    }
    let most = if w.len() >= 10 { 2 } else { 1 };
    all.iter().any(|t| t.len().abs_diff(w.len()) <= most && t.as_bytes()[0] == w.as_bytes()[0] && slips(t.as_bytes(), w.as_bytes()) <= most)
}

/// How many letters were left out, added, wrong or swapped.
fn slips(a: &[u8], b: &[u8]) -> usize {
    let mut rows = vec![(0..=b.len()).collect::<Vec<usize>>()];
    for i in 1..=a.len() {
        let mut row = vec![i];
        for j in 1..=b.len() {
            let mut x = (rows[i - 1][j] + 1).min(row[j - 1] + 1).min(rows[i - 1][j - 1] + usize::from(a[i - 1] != b[j - 1]));
            if i > 1 && j > 1 && a[i - 1] == b[j - 2] && a[i - 2] == b[j - 1] {
                x = x.min(rows[i - 2][j - 2] + 1);
            }
            row.push(x);
        }
        rows.push(row);
    }
    rows[a.len()][b.len()]
}

/// What sellers write instead: "Fernseher 55" is also "TV 55", "PlayStation 5" is "PS5", "RTX 3080" is "RTX3080".
pub fn phrasings(query: &str) -> Vec<String> {
    let mut out = vec![query.to_string()];
    let t = tokens(query);
    let mut add = |s: String| {
        if out.len() < 4 && !s.is_empty() && !out.iter().any(|o| tokens(o) == tokens(&s)) {
            out.push(s);
        }
    };
    for (long, short) in [("playstation ", "ps"), ("nintendo switch", "switch"), ("macbook ", "mac book "), ("thinkpad ", "think pad "), ("xbox series ", "xbox ")] {
        let q = t.join(" ");
        if q.contains(long) {
            add(q.replacen(long, short, 1));
        }
    }
    for (i, w) in t.iter().enumerate() {
        for other in synonyms(w).iter().filter(|o| *o != w).take(2) {
            let mut x = t.clone();
            x[i] = (*other).into();
            add(x.join(" "));
        }
    }
    // a name and its number, written as one or as two
    if let Some(i) = (1..t.len()).find(|i| t[*i].as_bytes()[0].is_ascii_digit() && t[i - 1].len() >= 2 && t[i - 1].bytes().all(|b| b.is_ascii_lowercase()) && synonyms(&t[i - 1]).is_empty()) {
        let mut x = t.clone();
        let n = x.remove(i);
        x[i - 1].push_str(&n);
        add(x.join(" "));
    }
    out
}

/// Maker and model, enough to ask what this very thing costs: "samsung ue55ju6050".
pub fn essence(title: &str, text: &str) -> Option<String> {
    let t = tokens(title);
    let maker = t.iter().find(|w| w.len() >= 2 && w.bytes().all(|b| b.is_ascii_lowercase()) && !FILLER.contains(&w.as_str()) && synonyms(w).is_empty() && !matches!(w.as_str(), "smart" | "zoll" | "led" | "oled" | "qled" | "ultra" | "hd" | "uhd"));
    let long = |w: &&String| w.len() >= 4 && is_model(w) && w.bytes().filter(u8::is_ascii_digit).count() >= 2;
    let model = t.iter().find(long).cloned().or_else(|| told_in_text(text).into_iter().next()).or_else(|| t.iter().find(|w| is_model(w)).cloned())?;
    match maker {
        Some(m) => Some(format!("{m} {model}")),
        None if model.len() >= 5 => Some(model),
        None => None,
    }
}

/// Other words for the same kind of thing.
pub fn synonyms(w: &str) -> &'static [&'static str] {
    const SAME: &[&[&str]] = &[
        &["fernseher", "tv", "smarttv", "flachbildfernseher", "television"],
        &["handy", "smartphone"],
        &["laptop", "notebook"],
        &["fahrrad", "rad", "bike"],
        &["sofa", "couch"],
        &["grafikkarte", "gpu"],
        &["prozessor", "cpu"],
        &["monitor", "bildschirm", "display"],
        &["kopfhoerer", "headphones", "headset"],
        &["konsole", "spielkonsole"],
        &["roller", "scooter"],
        &["bohrmaschine", "akkuschrauber"],
    ];
    SAME.iter().find(|g| g.contains(&w)).copied().unwrap_or(&[])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizes() {
        for (t, n) in [("Samsung GQ65Q800TGTXZG – 65 Zoll 8K", 65), ("Philips 55PUS8007/12 Fernseher", 55), ("KD-55XE8096", 55), ("LG OLED55C27LA", 55), ("Lenco DVL-2862BK 27,5\" (70 cm)", 27),
            ("Fernseher 138 cm 55''", 55), ("LG TV Plasma-Fernseher 60 zoll", 60), ("Flachfernseher Samsung TV 42", 42)]
        {
            assert_eq!(inches(t, true), Some(n), "{t}");
        }
        assert_eq!(inches("RTX 3070 Grafikkarte", false), None);
        assert_eq!(storage("iPhone 14 Pro 256GB"), Some(256));
        assert_eq!(storage("Notebook 16 GB RAM 1 TB SSD"), Some(1000));
    }

    #[test]
    fn state() {
        assert!(broken("Sony KD-55 (Mainboard defekt)", "").is_some());
        assert!(broken("TV", "Keine Defekte, läuft einwandfrei").is_none());
        assert!(broken("TV", "ist nicht defekt").is_none());
        assert!(broken("TV", "Gerät geht nicht an").is_some());
        assert!(broken("TV", "Displaybruch oben links").is_some());
    }

    #[test]
    fn small_print() {
        for (t, want) in [
            ("Das Display hat leicht transparente horizontale Streifen", Some("Streifen")), ("mit kleinem Bildfehler (horizontaler Strich)", Some("Bildfehler")),
            ("kleine helle Flecken auf dem Display", Some("Flecken")), ("leichte Farbprobleme an der Ecke", Some("Farbprobleme")), ("Gibs kratzer siehe bild", Some("Kratzer")),
            ("keine Kratzer oder Flecken", None), ("Ohne Kratzer, läuft super", None), ("Fernseher in top Zustand", None), ("Risse im Gehäuse", Some("Riss")),
        ] {
            assert_eq!(flaw("TV", t).map(|f| f.0), want, "{t}");
        }
    }

    #[test]
    fn parts() {
        let all = tokens("Samsumg Fehrnseher 55 zoll");
        assert!(misspelt(&all, "fernseher") && misspelt(&all, "samsung") && !misspelt(&all, "monitor") && !misspelt(&tokens("RTX 3090"), "3080"));
        assert_eq!(phrasings("fernseher 55"), ["fernseher 55", "tv 55", "smarttv 55"]);
        assert_eq!(phrasings("Playstation 5"), ["Playstation 5", "ps5", "playstation5"]);
        assert_eq!(phrasings("rtx 3080"), ["rtx 3080", "rtx3080"]);
        assert_eq!(essence("Samsung Fernseher UE55JU6050 wie neu", "").as_deref(), Some("samsung ue55ju6050"));
        assert_eq!(essence("Samsung TV", "Modell: GQ65S95C, top").as_deref(), Some("samsung gq65s95c"));
        assert_eq!(essence("Dyson V11 Absolute", "").as_deref(), Some("dyson v11"));
        assert_eq!(essence("Schöner Fernseher", ""), None);
        assert!(accessory("Fernsehsessel grau", "fernseher").is_some());
        assert!(accessory("Wandhalterung für Samsung TV", "fernseher").is_some());
        assert!(accessory("Samsung TV 55 inkl. Wandhalterung", "fernseher").is_none());
        assert!(accessory("Samsung TV + Fernbedienung", "fernseher").is_none());
        for (t, q, part) in [("PS5 Controller", "playstation 5", true), ("Sony PlayStation 5 Pulse 3D Wireless Headset", "playstation 5", true), ("Playstation 5 Disc Drive Laufwerk", "playstation 5", false),
            ("PS5 2 Controller 3 Spiele", "playstation 5", false), ("PS5 mit Controller und Monitor", "playstation 5", false), ("PlayStation 5 825 GB mit Original Controller", "playstation 5", false),
            ("Action Spiel Playstation 5 PS5", "playstation 5", true), ("PlayStation 5 Controller weiß", "playstation 5", true), ("Lenovo ThinkPad X390 Yoga Original Stift", "thinkpad", true), ("PS5 Controller", "ps5 controller", false)]
        {
            assert_eq!(accessory(t, q).is_some(), part, "{t}");
        }
        assert_eq!(cpu_generation(&tokens("ThinkPad i5-8250U")), Some(8));
        assert_eq!(cpu_generation(&tokens("X1 Carbon i7-1185G7")), Some(11));
        assert_eq!(cpu_generation(&tokens("PC i9 13900K")), Some(13));
        assert_eq!(age(&tokens("Der TV ist ca. 10 Jahre alt")), Some(10));
        assert!(part_for("Ich verkaufe diesen hochwertigen EK Trinity Wasserblock für Zotac Trinity RTX 3080", "rtx 3080"));
        assert!(!part_for("Verkaufe meinen Fernseher mit Wandhalterung für kleine Räume", "fernseher 55"));
        assert!(!part_for("RTX 3080 mit Wasserblock für Custom Loop", "rtx 3080"));
        assert!(accessory("Wartung / Reparatur Jura / Delonghi Kaffeevollautomaten", "kaffeevollautomat delonghi").is_some());
        assert!(accessory("iPhone 14 Hülle", "iphone 14").is_some());
        assert!(accessory("Schreibtisch höhenverstellbar", "schreibtisch").is_none());
        assert!(accessory("TV Schrank Eiche", "schrank").is_none());
        assert!(pickup_only("Nur an Selbstabholer.") && pickup_only("Kein Versand") && pickup_only("Nur Abholung in Mannheim") && !pickup_only("Versand oder Abholung"));
        assert!(wanted("Suche iPhone 14") && !wanted("iPhone 14 zu verkaufen"));
    }

    #[test]
    fn asks() {
        let t = tokens("Samsung Smartfernseher 55 Zoll RTX 3070 Ti");
        let g = t.concat();
        assert!(says(&t, &g, "fernseher") && says(&t, &g, "55") && says(&t, &g, "rtx3070") && !says(&t, &g, "oled"));
    }
}
