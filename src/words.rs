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
            _ if !w.is_empty() => {
                // "E-Bike", "e Bike" and "Elektro-Fahrrad" are one word; a lone "e" would fit everything
                let electric = matches!(w.as_str(), "bike" | "bikes" | "rad" | "fahrrad" | "raeder" | "fahrraeder") && out.last().is_some_and(|l: &String| l == "e" || l == "elektro");
                if electric {
                    out.pop();
                    w = "ebike".into();
                }
                out.push(std::mem::take(&mut w));
            }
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

/// The year the seller names: built, bought or billed then, so at least as old as that.
pub fn made(all: &str) -> Option<u32> {
    let t = tokens(all);
    let year = |w: &String| w.parse::<u32>().ok().filter(|y| w.len() == 4 && (1990..2100).contains(y));
    // "Baujahr: 2017", "BJ 2018", "gekauft im Mai 2019", "Rechnung von 2018"
    let named = |w: &String| matches!(w.as_str(), "baujahr" | "bj" | "bauj" | "modelljahr" | "herstellungsjahr" | "gekauft" | "kaufdatum" | "neukauf" | "angeschafft" | "kaufjahr" | "erstzulassung" | "rechnung" | "kaufbeleg");
    let glued = |w: &String| w.strip_prefix("bj").or(w.strip_prefix("baujahr")).map(String::from).and_then(|y| year(&y));
    t.iter().enumerate().filter_map(|(i, w)| glued(w).or_else(|| named(w).then(|| t[i + 1..].iter().take(4).find_map(year)).flatten())).min()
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
    "panelschaden", "sturzschaden", "gebrochen", "gerissen", "funktionslos", "ausschlachten", "reparaturbeduerftig", "displayriss", "fehlerhaft", "teildefekt", "gesperrt"];
const NOT: &[&str] = &["nicht", "kein", "keine", "keinerlei", "keinen", "ohne", "nie", "weder", "nichts", "null"];

/// Something that belongs to it and can be broken while the thing itself still does its work.
const SIDE: &[&str] = &["akku", "batterie", "controller", "karton", "verpackung", "aufkleber", "lack", "usb", "port", "schlauch", "milchaufschaeumer", "kamera", "kameraglas", "rueckseite", "hinten", "fernbedienung", "netzteil",
    "ladekabel", "kabel", "tastatur", "armlehne", "seitenteils", "seitenteil", "lautsprecher", "mikrofon", "mikrophone", "mikrofone", "aufsatz", "filter", "griff", "standfuss", "luefter", "taste", "scharnier"];

/// The word that says it is broken. "keine Defekte" does not count, "Akku defekt" is only a flaw.
pub fn broken(title: &str, text: &str) -> Option<&'static str> {
    defect(title, text).filter(|d| !d.1).map(|d| d.0)
}

/// The worst that is said, and whether it is only something at the side.
fn defect(title: &str, text: &str) -> Option<(&'static str, bool)> {
    let mut small = None;
    for (place, s) in [title, text].into_iter().enumerate() {
        let t = tokens(s);
        for (i, w) in t.iter().enumerate() {
            // "deffekt", "kapput"
            let sound = if matches!(w.as_bytes()[0], b'd' | b'k') && w.len() < 11 { plain(w) } else { String::new() };
            let Some(hit) = BROKEN.iter().find(|b| w == *b || (b.len() > 8 && w.starts_with(*b)) || matches!(**b, "defekt" | "defekte" | "defektes" | "kaputt") && plain(b) == sound) else { continue };
            // "nichts ist kaputt oder gebrochen"
            let far = if i > 0 && matches!(t[i - 1].as_str(), "oder" | "und" | "noch") { 5 } else { 3 };
            let denied = t[i.saturating_sub(far)..i].iter().any(|p| NOT.contains(&p.as_str()) || p == "nix");
            // "Ersatz, da der alte defekt war": the seller's reason, not this thing
            let other = t[i.saturating_sub(4)..i].iter().any(|p| matches!(p.as_str(), "alte" | "alter" | "altes" | "vorherige" | "falls" | "wenn" | "eventuell" | "bei"))
                || t.get(i + 1).is_some_and(|n| n == "war" || n == "waren") || (i > 0 && t[i - 1] == "war");
            // "voll funktionsfähig, auch für Bastler"
            let idea = matches!(*hit, "bastler" | "ersatzteile" | "ersatzteilspender") && (t[i.saturating_sub(3)..i].iter().any(|p| p == "auch") || tokens(title).iter().any(|w| w.starts_with("funktionsf")));
            if denied || other || idea {
                continue;
            }
            let side = |w: &String| SIDE.contains(&w.as_str());
            let after = &t[i + 1..(i + 9).min(t.len())];
            let but = after.iter().any(|w| matches!(w.as_str(), "sonst" | "ansonsten" | "aber")) && after.iter().any(|w| w.starts_with("funktion") || matches!(w.as_str(), "einwandfrei" | "einwandfreien" | "top" | "perfekt" | "tadellos"));
            let near = t[i.saturating_sub(3)..i].iter().any(side) || (!matches!(*hit, "defekt" | "kaputt") && t.get(i + 1).is_some_and(side));
            if (near || but) && !matches!(*hit, "bastler" | "ersatzteile" | "ersatzteilspender" | "ausschlachten" | "wasserschaden") {
                small = small.or(Some(*hit));
            } else if place == 1 || !near {
                return Some((hit, false));
            } else {
                small = small.or(Some(*hit));
            }
        }
        for (words, say) in [(&["geht", "nicht", "an"][..], "geht nicht an"), (&["ohne", "funktion"], "ohne Funktion"), (&["funktioniert", "nicht"], "funktioniert nicht"),
            (&["an", "bastler"], "an Bastler"), (&["startet", "nicht"], "startet nicht"), (&["streifen", "im", "bild"], "Streifen im Bild"), (&["icloud", "gesperrt"], "gesperrt"), (&["icloud", "sperre"], "gesperrt")]
        {
            if let Some(i) = t.windows(words.len()).position(|w| w.iter().zip(words).all(|(a, b)| a == b)) {
                // "keine iCloud-Sperre", "iCloud Sperre gelöscht"
                let gone = t.get(i + words.len()).is_some_and(|w| matches!(w.as_str(), "geloescht" | "entfernt" | "raus" | "aufgehoben" | "frei" | "deaktiviert" | "nein" | "keine"));
                if gone || (words[0] != "ohne" && t[i.saturating_sub(3)..i].iter().any(|w| NOT.contains(&w.as_str()))) {
                    continue;
                }
                if t[i.saturating_sub(3)..i].iter().any(|w| SIDE.contains(&w.as_str())) {
                    small = small.or(Some(say));
                } else {
                    return Some((say, false));
                }
            }
        }
    }
    small.map(|s| (s, true))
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
    if let Some((_, true)) = defect(title, text) {
        return Some(("ein Teil ist defekt (Akku, Anschluss oder Ähnliches)", 0.7));
    }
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
    "rueckglas", "akkudeckel", "replicator", "portreplikator", "docstation", "mount", "kugellager", "praesentationsbox", "leer", "podest", "wohnwand", "board", "rack", "anbauwand", "fernsehbank", "tvbank",
];
const WITH: &[&str] = &["m", "inkl", "inklusive", "incl", "mit", "samt", "plus", "und", "nebst", "zzgl", "ohne", "integriertem", "ink", "viel", "viele", "vielen", "neuer", "neuem"];

/// What is taken out of a television and sold alone.
const TV_PARTS: &[&str] = &["platine", "lautsprecherset", "modul", "rueckwand", "board"];
/// What belongs on a bicycle, or carries one.
const BIKE_PARTS: &[&str] = &["fahrradtraeger", "hecktraeger", "heckklappentraeger", "kupplungstraeger", "anhaengerkupplung", "fahrradlampe", "fahrradschloss", "fahrradhelm", "fahrradanhaenger", "bedienteil", "display"];
/// Only a whole bicycle has these.
const BIKE: &[&str] = &["rh", "gang", "tiefeinsteiger", "nabenschaltung", "damen", "herren", "trekking", "fully", "hardtail", "mountainbike", "emtb", "mtb", "lastenrad", "elastenrad", "damenrad", "herrenrad", "trekkingrad", "citybike", "cityrad", "rahmenhoehe", "nexus", "riemen", "zahnriemen", "motor"];

/// Every e-bike has a battery, and sellers like to say how big it is. Alone it is for sale when the title is about nothing else:
/// "Bosch PowerTube 500 E-Bike Akku", but not "E-Bike Gazelle, 7-Gang, RH59, 500er Akku".
fn battery_alone(t: &[String], i: usize) -> bool {
    let whole = |w: &String| BIKE.contains(&w.as_str()) || w.strip_prefix("rh").or(w.strip_suffix("km")).or(w.strip_suffix("gang")).is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()));
    let pack = |w: &String| ["powerpack", "powertube", "rahmenakku", "ladegeraet"].iter().any(|p| w.starts_with(p));
    if t.iter().any(pack) {
        return true;
    }
    !t.iter().any(whole) && (i == 0 || electric(&t[i - 1]) || t.get(i + 1).is_some_and(|w| electric(w)) && !t[..i].iter().any(|w| electric(w)) || !t.iter().any(|w| electric(w)) || t.iter().any(|w| w == "volt" || w.strip_suffix('v').is_some_and(|n| n.parse::<u32>().is_ok())))
}

/// A part of just this kind of thing: a "board" is furniture elsewhere, a "Modul" may be the thing itself.
fn own_part(t: &[String], i: usize, asked: &[String]) -> Option<&'static str> {
    let (w, before) = (t[i].as_str(), i.checked_sub(1).map(|j| t[j].as_str()));
    let ends = |list: &[&'static str]| list.iter().find(|p| w == **p || p.len() > 5 && w.ends_with(**p)).copied();
    if asked.iter().any(|a| matches!(a.as_str(), "tv" | "smarttv" | "fernseher" | "fernsehgeraet")) {
        if w == "lautsprecher" && t.get(i + 1).is_some_and(|n| n == "set") {
            return Some("lautsprecherset");
        }
        return ends(TV_PARTS).filter(|_| before != Some("ci") && before != Some("sound"));
    }
    asked.iter().any(|a| electric(a) || a == "fahrrad").then(|| ends(BIKE_PARTS)).flatten()
}

/// These are sold alone as often as together with the thing: "PS5 Controller", but also "PS5 2 Controller 3 Spiele".
const EXTRAS: &[&str] = &["controller", "gamepad", "dualsense", "headset", "spiel", "spiele", "game", "games", "laufwerk", "drive", "dock", "stift", "eingabestift", "palmrest", "tastatur", "faceplate", "faceplates", "ladestation",
    "lenkrad", "joystick", "akku", "batterie", "ram", "festplatte", "ssd", "buersten", "filter", "duese", "aufsatz", "ladeschale", "steelbook", "steering", "joycon", "ersatzfilter", "zubehoer", "behaelter", "buerste", "reinigung", "entkalker", "reiniger", "umbau", "sattel", "laufrad", "laufraeder", "laufradsatz", "reifen", "bezug", "kissen"];
/// Words that say the whole thing is there.
const WHOLE: &[&str] = &["konsole", "bundle", "komplett", "komplettset", "set", "paket", "edition", "digital", "disc", "disk", "laptop", "notebook", "fernseher", "rennrad", "fahrrad", "staubsauger", "akkustaubsauger", "maschine", "vollautomat", "kaffeevollautomat", "sofa", "couch"];

fn extra(t: &[String], asked: &[String], title: &str) -> Option<&'static str> {
    if storage(title).is_some() || t.iter().any(|w| WHOLE.contains(&w.as_str())) {
        return None;
    }
    t.iter().enumerate().find_map(|(i, w)| {
        // "Fugendüse", "Vormotorfilter", "Rennlenkrad" are also these
        let ends = |e: &str| matches!(e, "duese" | "filter" | "buerste" | "behaelter" | "zubehoer" | "aufsatz" | "lenkrad" | "headset") && w.ends_with(e);
        let hit = EXTRAS.iter().find(|e| w == *e || ends(e) || (e.len() >= 8 && !asked.contains(w) && near(w, e)))?;
        // "Akku 91 %", "78 % Akku", "Akku neu": how the battery is doing; "Akku-Stielsauger": what it runs on
        let state = |w: &String| w.trim_end_matches("prozent").parse::<u32>().is_ok_and(|n| (60..=100).contains(&n));
        if matches!(*hit, "akku" | "batterie") && i > 0 && t[..i].iter().any(|w| asked.contains(w))
            && (t.get(i + 1).is_some_and(|w| state(w) || w == "kapazitaet" || w == "zustand" || w.ends_with("sauger")) || (i > 1 && state(&t[i - 1]) && !asked.contains(&t[i - 1])))
        {
            return None;
        }
        if asked.iter().any(|a| electric(a)) && (matches!(*hit, "akku" | "batterie") && !battery_alone(t, i) || *hit == "reifen" && t.iter().any(|w| w == "rh")) {
            return None;
        }
        // behind the full name of a model it is what comes along: "Dyson V10 Absolute Zubehör"
        if (*hit == "zubehoer" && w == hit || i > 0 && t[i - 1] == "neue") && t[..i].iter().any(|w| is_model(w)) {
            return None;
        }
        // "32 RAM" is how much of it is in there
        if *hit == "ram" && i > 0 && t[i - 1].parse::<u32>().is_ok() || w == "zahnbuerste" {
            return None;
        }
        // "PS4 und PS5 Spiele": this "und" does not follow the thing
        let with = |j: usize| WITH.contains(&t[j].as_str()) && (!matches!(t[j].as_str(), "und" | "plus") || is_named(&t[..j], asked));
        let along = (i.saturating_sub(3)..i).any(with) || comes_along(t, i, asked) || i > 0 && !(i > 1 && t[i - 2] == "thunderbolt") && (t[i - 1].len() <= 2 && t[i - 1].parse::<u32>().is_ok_and(|n| n > 0 && n < 9) && i > 1 && is_named(&t[..i - 1], asked) || matches!(t[i - 1].as_str(), "zwei" | "drei" | "viele"));
        (!along && !asked.contains(w)).then_some(*hit)
    })
}

/// "PlayStation 5 mit SteelSeries Arctis Nova 1 Headset": the thing in full, then "mit", then whatever.
fn comes_along(t: &[String], i: usize, asked: &[String]) -> bool {
    (1..i).any(|j| matches!(t[j].as_str(), "mit" | "inkl" | "inklusive" | "incl" | "samt" | "nebst") && is_named(&t[..j], asked))
}

/// Ends like "Tisch" and is none.
fn adjective(w: &str) -> bool {
    ["optisch", "aktisch", "matisch", "atisch", "etisch", "istisch", "antisch", "identisch", "authentisch", "otisch", "utisch"].iter().any(|e| w.ends_with(e))
}

/// A sofa sold with its armchairs, or by a furniture shop, is still a sofa. "Couch Tisch" is a table.
fn seat_too(t: &[String], asked: &[String], part: &str) -> bool {
    let seat = |w: &String| matches!(w.as_str(), "sofa" | "couch" | "schlafsofa" | "wohnlandschaft" | "ecksofa" | "bett");
    let piece = |w: &String| ["tisch", "sessel", "schrank", "regal", "kommode", "sideboard", "hocker"].iter().any(|p| w.ends_with(p));
    let set = t.iter().any(|w| w == "set" || w == "garnitur");
    asked.iter().any(seat) && matches!(part, "moebel" | "sessel" | "tisch") && !t.iter().any(|w| w.ends_with("reinigung"))
        && (0..t.len()).any(|j| seat(&t[j]) && (set || part != "tisch" && !t.get(j + 1).is_some_and(piece)))
}

/// The thing itself was named in full before the number: "PS5 2 Controller", not "PlayStation 5 Controller".
fn is_named(before: &[String], asked: &[String]) -> bool {
    asked.iter().all(|a| before.iter().any(|b| b == a || (a.len() >= 4 && b.ends_with(a.as_str())))) || before.iter().any(|w| *w == asked.concat() || phrasings(&asked.join(" ")).contains(w))
}

/// "Staubbehälter für Dyson V11": the thing is named only as what this fits to.
fn made_for(t: &[String], asked: &[String]) -> bool {
    let named = |w: &String| asked.contains(w) || *w == asked.concat() || phrasings(&asked.join(" ")).contains(w) || asked.iter().any(|a| a.len() > 6 && w.starts_with(a.as_str()));
    let Some(i) = t.iter().position(|w| w == "fuer") else { return false };
    // "für 200 € iPhone 14", "für Bastler: iPhone 14"
    let whom = t.get(i + 1).is_none_or(|w| w.as_bytes()[0].is_ascii_digit() || matches!(w.as_str(), "nur" | "bastler" | "selbstabholer" | "abholer" | "kinder" | "sammler" | "zuhause" | "schule" | "studenten"));
    i > 0 && !whom && !t[..i].iter().any(|w| named(w) || synonyms(w).iter().any(|s| asked.iter().any(|a| a == s))) && t[i + 1..].iter().take(2).any(named)
}

/// "iPhone 12 mini (kein iPhone 14)": what it is not does not count.
pub fn without_denied<'a>(title: &'a str, query: &str) -> &'a str {
    let low = title.to_lowercase();
    let first = tokens(query).into_iter().next().unwrap_or_default();
    let cut = ["kein ", "keine ", "nicht "].iter().filter_map(|k| {
        let i = low.find(k)?;
        (i > 3 && tokens(&low[i + k.len()..]).first() == Some(&first)).then_some(i)
    }).min();
    cut.and_then(|i| title.get(..i)).unwrap_or(title)
}

/// Other things that stand on the same shelf and need no accessory's name: a projector among televisions, a scooter among
/// e-bikes. Whichever is named first is what the ad is about: "Sony TV mit Soundbar" is a television.
pub fn neighbour(title: &str, query: &str) -> Option<&'static str> {
    const TV: &[&str] = &["fernseher", "tv", "smarttv", "fernsehgeraet", "fernsehen", "flachbildfernseher", "flachbildschirm", "television", "bravia", "viera"];
    const NOT_TV: &[&str] = &["beamer", "projektor", "projector", "leinwand", "soundbar", "receiver", "reseiver", "lightstrip", "lightstrips", "antenne", "satellitenantenne", "videomischpult", "recorder", "player",
        "streamingbox", "metallabdeckung", "platinen", "lautsprecher", "heimkinosystem", "handys", "subwoofer", "stativ"];
    const EBIKE: &[&str] = &["pedelec", "fahrrad", "damenrad", "herrenrad", "trekkingrad", "citybike", "cityrad", "mountainbike", "mtb", "emtb", "lastenrad", "klapprad", "faltrad", "bike", "rad", "dreirad"];
    const NOT_EBIKE: &[&str] = &["scooter", "escooter", "eroller", "elektroroller", "roller", "powertube", "powerpack", "fahrradakku", "felgensatz", "laufradsatz", "daempfer", "bedieneinheit", "einbausatz", "umbausatz", "nachruestsatz",
        "bms", "motor", "mittelmotor", "nabenmotor", "system", "helm"];
    let asked = tokens(query);
    let t = tokens(without_denied(title, query));
    let first = |own: &[&str], other: &'static [&'static str]| {
        let hit = |w: &String, list: &[&'static str]| list.iter().find(|p| w == *p || p.len() >= 6 && w.ends_with(**p)).copied();
        if asked.iter().any(|a| hit(a, other).is_some()) {
            return None;
        }
        let i = t.iter().position(|w| hit(w, other).is_some())?;
        let named = t[..i].iter().any(|w| own.contains(&w.as_str()) || electric(w) || own.iter().any(|o| o.len() >= 7 && w.ends_with(o)));
        (!named).then(|| hit(&t[i], other)).flatten()
    };
    let tv = asked.iter().any(|a| TV.contains(&a.as_str()));
    if tv {
        // "Kartina TV Android Smart Box", "Magenta TV One Streaming Box"
        let boxed = t.iter().any(|w| w == "box") && t.iter().any(|w| matches!(w.as_str(), "streaming" | "android" | "sync" | "hdmi")) && inches(title, true).is_none_or(|_| t.iter().any(|w| w == "sync"));
        // what is plugged into a television carries its name
        let plugged = t.windows(2).any(|w| matches!((w[0].as_str(), w[1].as_str()), ("apple" | "fire" | "magenta" | "waipu", "tv") | ("tv", "stick"))) || t.iter().any(|w| matches!(w.as_str(), "firetv" | "appletv" | "gigatv" | "chromecast"));
        let set = t.iter().any(|w| matches!(w.as_str(), "fernseher" | "smart" | "smarttv")) || inches(title, true).is_some();
        return first(TV, NOT_TV).or(boxed.then_some("box")).or((plugged && !set).then_some("box"));
    }
    if asked.iter().any(|a| electric(a)) {
        // "E-Bike Motor 3. Generation": the part is named right behind
        let part = t.windows(2).position(|w| electric(&w[0]) && matches!(w[1].as_str(), "motor" | "akku" | "system" | "daempfer" | "display" | "einbausatz" | "umbausatz"));
        let whole = t.iter().any(|w| w != "motor" && BIKE.contains(&w.as_str()));
        return first(EBIKE, NOT_EBIKE).filter(|_| !whole).or(part.filter(|_| !whole).map(|_| "motor"));
    }
    None
}

/// Does this television show 4K? None when the ad does not say it and no model gives it away.
pub fn uhd(title: &str, text: &str) -> Option<bool> {
    let all = format!("{title} {text}");
    let t = tokens(&all);
    let pair = |a: &str, b: &str| t.windows(2).any(|w| w[0] == a && w[1] == b);
    if pair("kein", "4k") || pair("nicht", "4k") || pair("ohne", "4k") {
        return Some(false);
    }
    let starts = |w: &String, list: &[&str]| list.iter().any(|p| w.strip_prefix(p).is_some_and(|r| r.starts_with(|c: char| c.is_ascii_digit())));
    // Samsung says it in the letters behind the size: UE55K5589 is Full HD, UE55KU6079 is not
    let samsung = |w: &String| {
        let r = w.strip_prefix("ue")?;
        let r = r.strip_prefix(|c: char| c.is_ascii_digit())?.strip_prefix(|c: char| c.is_ascii_digit())?;
        let mut c = r.chars();
        let (a, b) = (c.next()?, c.next()?);
        (a.is_ascii_lowercase()).then_some(!b.is_ascii_digit())
    };
    // the size stands in front: 55UH650V, 42LN5204, 50PM470S, 65PUS7101
    let behind = |w: &String, list: &[&str]| w.get(2..).is_some_and(|r| w.as_bytes()[..2].iter().all(u8::is_ascii_digit) && list.iter().any(|p| r.starts_with(p) && r[p.len()..].starts_with(|c: char| c.is_ascii_digit())));
    let sharp = |w: &String| matches!(w.as_str(), "4k" | "uhd" | "ultrahd" | "suhd" | "8k" | "2160p" | "qled" | "qned" | "nanocell" | "miniled" | "4kuhd")
        || w.starts_with("oled") || starts(w, &["kd", "xr", "qe", "gq"]) || samsung(w) == Some(true)
        || behind(w, &["uh", "uj", "uk", "um", "un", "up", "uq", "ur", "ua", "ub", "uf", "ug", "sj", "sk", "sm", "nano", "pus", "puk", "pml", "oled"]);
    // KD-55XE8096
    let sony = t.windows(2).any(|w| matches!(w[0].as_str(), "kd" | "xr") && w[1].starts_with(|c: char| c.is_ascii_digit()));
    if sony || t.iter().any(sharp) || pair("ultra", "hd") || pair("4", "k") {
        return Some(true);
    }
    let soft = |w: &String| matches!(w.as_str(), "fullhd" | "1080p" | "1080i" | "720p" | "hdready" | "plasma" | "plasmafernseher" | "plasmatv" | "lcd" | "kdl") || starts(w, &["kdl", "le"]) && w.len() >= 6 || samsung(w) == Some(false)
        || behind(w, &["ln", "lh", "lf", "le", "lk", "lm", "la", "lb", "lv", "lw", "ls", "pm", "pk", "ps", "pn", "pfl", "pfk", "pfs", "pfh", "pft", "phs", "phk", "pht"]);
    if t.iter().any(soft) || pair("full", "hd") || pair("fuell", "hd") || pair("voll", "hd") || pair("hd", "ready") {
        return Some(false);
    }
    // so small they were hardly ever made
    inches(title, true).filter(|i| *i < 40).map(|_| false)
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
    if made_for(&t, &asked) {
        return Some("Zubehör");
    }
    // "Original LG OLED Wi-Fi & Bluetooth Modul": that is how spare parts are called
    let full = tokens(title);
    if full.first().is_some_and(|w| w == "original") && let Some(own) = (0..full.len()).find_map(|i| own_part(&full, i, &asked)) {
        return Some(own);
    }
    for (i, w) in t.iter().enumerate() {
        let hit = PARTS.iter().find(|p| w == *p || (p.len() >= 5 && w.len() > p.len() && w.ends_with(*p)) || (p.len() >= 10 && near(w, p)));
        if hit.is_none_or(|h| *h == "board")
            && let Some(own) = own_part(&t, i, &asked).filter(|_| !comes_along(&t, i, &asked) && !t[i.saturating_sub(3)..i].iter().any(|p| WITH.contains(&p.as_str())))
        {
            return Some(own);
        }
        let Some(hit) = hit else { continue };
        // a "TV Board" is furniture, a "Logicboard" is not
        if *hit == "board" && !w.starts_with("tv") && !w.starts_with("fernseh") && !(w == hit && i > 0 && matches!(t[i - 1].as_str(), "tv" | "fernseh" | "fernseher")) {
            continue;
        }
        let computer = matches!(*hit, "gehaeuse" | "kuehler" | "luefter" | "mainboard" | "netzteil" | "wasserblock") && t[..i].iter().any(|w| matches!(w.as_str(), "pc" | "gamingpc" | "computer" | "rechner"));
        let fans = *hit == "luefter" && i > 0 && t[i - 1].parse::<u32>().is_ok();
        if adjective(w) || computer || fans || comes_along(&t, i, &asked) || seat_too(&tokens(title), &asked, hit) {
            continue;
        }
        if asked.iter().any(|a| a.contains(hit) || w.contains(a.as_str()) && a.len() > 4 && a.ends_with(hit)) {
            continue;
        }
        // a television "auf Standfuß" or "im Originalkarton" is there with it
        let on = |p: &String| p == "auf" && hit.starts_with("standf") || p == "im" && (hit.ends_with("karton") || hit.ends_with("verpackung"));
        if !t[i.saturating_sub(3)..i].iter().any(|p| WITH.contains(&p.as_str()) || on(p)) {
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
        let thing = t[..i].iter().any(|w| asked.contains(w) || WITH.contains(&w.as_str()) || matches!(w.as_str(), "und" | "in" | "im"));
        let next: Vec<&str> = t[i + 1..].iter().take(3).map(String::as_str).collect();
        part && !thing && next.contains(&"fuer") && !next.contains(&"dabei")
    })
}

pub fn wanted(title: &str) -> bool {
    let t = tokens(title);
    let searching = |w: &String| matches!(w.as_str(), "suche" | "suchen" | "kaufe");
    t.first().is_some_and(|w| w == "ich" || w == "wir") && t.get(1).is_some_and(searching) || t.last().is_some_and(|w| w == "gefunden") || matches!(t.first().map(String::as_str), Some("suche" | "gesucht" | "ankauf" | "kaufe" | "gesuch")) || t.last().is_some_and(|w| w == "gesucht") || t.iter().any(|w| w == "ankauf")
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
    // "Kaffee-Vollautomat" is one word, too
    all.iter().any(|t| t.starts_with(w.as_str()) || (w.len() >= 4 && t.contains(w.as_str()))) || (w.len() >= 10 && glued.contains(w.as_str()))
}

/// Is a whole thing asked for, not a part?
pub fn asks_whole(query: &str) -> bool {
    tokens(query).iter().any(|w| WHOLE.contains(&w.as_str()) || electric(w))
}

/// A bicycle with a motor. Its shelf is full of others without one, so the ad has to say it.
pub fn electric(w: &str) -> bool {
    ELECTRIC.contains(&w)
}

const ELECTRIC: &[&str] = &["ebike", "pedelec", "elektrofahrrad", "elektrorad"];

/// The seller's own spelling of `want`: "Fehrnseher", "Samsumg", "I Phone", "Playstaion5".
/// `at_home`: it stands where such things are sold, so a short word may be off by any letter: "Dysen".
pub fn misspelt(all: &[String], want: &str, at_home: bool) -> Option<String> {
    let w = tokens(want);
    let [w] = w.as_slice() else { return None };
    let name = w.trim_end_matches(|c: char| c.is_ascii_digit());
    let number = &w[name.len()..];
    // "Bike" is no slip of "Ebike"
    if name.len() < 5 || name == "ebike" {
        return None;
    }
    all.iter().enumerate().find_map(|(i, t)| {
        let own = t.trim_end_matches(|c: char| c.is_ascii_digit());
        let next = all.get(i + 1);
        // a number behind the name has to be the same, glued to it or not
        let counts = |n: &str| number.is_empty() || n == number;
        let near = |t: &str| near(t, name) || at_home && name.len() == 5 && t.len() >= 4 && t != name && t.as_bytes()[0] == name.as_bytes()[0] && !TWINS.contains(&(name, t)) && slips(t.as_bytes(), name.as_bytes()) == 1;
        if near(own) && (counts(&t[own.len()..]) || own == t && next.is_some_and(|n| counts(n))) {
            return Some(t.clone());
        }
        // one word written as two; the second may have the number at its end
        let n = next.filter(|_| own == t && w.len() >= 6)?;
        let rest = n.trim_end_matches(|c: char| c.is_ascii_digit());
        let both = format!("{own}{rest}");
        let same = both == name || (name.len() >= 8 && own.len() > 1 && rest.len() > 1 && near(&both));
        (same && !rest.is_empty() && (counts(&n[rest.len()..]) || rest == n && all.get(i + 2).is_some_and(|x| counts(x)))).then(|| format!("{t} {n}"))
    })
}

/// Real words that are one slip away from another.
const TWINS: &[(&str, &str)] = &[("tablet", "tablett"), ("roller", "rollen"), ("gitarre", "zigarre"), ("drucker", "trucker"), ("monitor", "motor"), ("lampe", "rampe"), ("kamera", "kammer"), ("bagger", "bugger"), ("sessel", "kessel")];

/// Is `t` most likely `w`, typed badly? Not when it is `w`.
fn near(t: &str, w: &str) -> bool {
    let letters = |s: &str| s.bytes().all(|b| b.is_ascii_lowercase());
    if t == w || w.len() < 5 || t.len() < 4 || t.len().abs_diff(w.len()) > 2 || !letters(t) || !letters(w) || TWINS.contains(&(t, w)) || TWINS.contains(&(w, t)) {
        return false;
    }
    if plain(t) == plain(w) {
        return true;
    }
    let (a, b) = (t.as_bytes(), w.as_bytes());
    let n = slips(a, b);
    let swapped = n == 1 && a.len() == b.len() && {
        let sorted = |x: &[u8]| {
            let mut x = x.to_vec();
            x.sort_unstable();
            x
        };
        sorted(a) == sorted(b)
    };
    match n {
        1 if w.len() == 5 => swapped && a[0] == b[0],
        1 => a[0] == b[0] || swapped || w.len() >= 8,
        2 if w.len() >= 9 && a[0] == b[0] => {
            // two slips at one spot are another word: "Gartenbank" and "Gartenbahn"
            let front = a.iter().zip(b).take_while(|(x, y)| x == y).count();
            let back = a.iter().rev().zip(b.iter().rev()).take_while(|(x, y)| x == y).count();
            b.len().saturating_sub(front + back) > 2
        }
        _ => false,
    }
}

/// How a word sounds: "Fehrnseher" and "Fernseer", "deffekt" and "defekt" are the same.
fn plain(w: &str) -> String {
    let b = w.as_bytes();
    let mut out = String::with_capacity(w.len());
    let mut i = 0;
    while i < b.len() {
        let (c, step) = match (b[i], b.get(i + 1)) {
            (b'p', Some(b'h')) => ("f", 2),
            (b't', Some(b'h')) | (b'd', Some(b't')) => ("t", 2),
            (b'c', Some(b'k')) => ("k", 2),
            (b't', Some(b'z')) => ("z", 2),
            (b'i', Some(b'e')) => ("i", 2),
            (b'c', Some(b'h')) => ("ch", 2),
            (b'h', _) if i > 0 && matches!(b[i - 1], b'a' | b'e' | b'i' | b'o' | b'u') => ("", 1),
            (b'c', _) => ("k", 1),
            (b'y', _) => ("i", 1),
            (b'v', _) => ("f", 1),
            _ => (w.get(i..=i).unwrap_or(""), 1),
        };
        if !c.is_empty() && !out.ends_with(c) {
            out.push_str(c);
        }
        i += step;
    }
    out
}

/// Slips nobody could work out.
const KNOWN: &[(&str, &[&str])] = &[
    ("playstation", &["playstaion", "playstion", "playstadion", "playsation"]), ("iphone", &["i phone", "ifone", "iphon", "ihpone"]), ("samsung", &["samsumg", "samsun"]), ("fernseher", &["fehrnseher", "fernseh", "fernsehr", "fernsehen"]),
    ("macbook", &["mackbook", "macbok"]), ("nintendo", &["nintedo", "nitendo"]), ("dyson", &["dayson", "dison"]), ("kaffeevollautomat", &["kafeevollautomat", "kaffevollautomat"]),
];
/// So many wrong spellings are asked for.
const TYPOS: usize = 40;

/// How sellers misspell the words of a search, the likeliest first. The site finds only what is written, so nobody
/// else sees those ads: "fehrnseher" alone had 130 of them.
pub fn typos(query: &str) -> Vec<String> {
    let t: Vec<String> = query.to_lowercase().split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).map(String::from).collect();
    let right: Vec<Vec<String>> = phrasings(query).iter().map(|p| tokens(p)).collect();
    let mut found: Vec<(usize, String)> = Vec::new();
    for (i, w) in t.iter().enumerate().filter(|(_, w)| w.chars().count() >= 5 && w.chars().all(char::is_alphabetic)) {
        for (rank, wrong) in slipped(w) {
            let mut x = t.clone();
            x[i] = wrong;
            let x = x.join(" ");
            if !right.contains(&tokens(&x)) && !found.iter().any(|f| f.1 == x) {
                found.push((rank, x));
            }
        }
    }
    found.sort_by_key(|f| f.0);
    found.into_iter().take(TYPOS).map(|f| f.1).collect()
}

/// One word, wrong in the usual ways, each with its rank: 0 is the likeliest.
fn slipped(w: &str) -> Vec<(usize, String)> {
    let c: Vec<char> = w.chars().collect();
    let mut out: Vec<(usize, String)> = KNOWN.iter().filter(|k| k.0 == w).flat_map(|k| k.1).map(|x| (0, x.to_string())).collect();
    let mut add = |rank: usize, from: usize, len: usize, new: &str| {
        let x: String = c[..from].iter().chain(new.chars().collect::<Vec<_>>().iter()).chain(&c[from + len..]).collect();
        if x != w {
            out.push((rank, x));
        }
    };
    let vowel = |x: char| "aeiouäöüy".contains(x);
    for i in 0..c.len() {
        let next = c.get(i + 1).copied().unwrap_or(' ');
        // by ear
        if c[i] == next {
            add(1, i, 2, &c[i].to_string());
        }
        for (right, wrong) in [("ph", "f"), ("ck", "k"), ("th", "t"), ("tz", "z"), ("ie", "i"), ("ei", "ie"), ("ä", "e"), ("ü", "u"), ("ö", "o"), ("ä", "a"), ("ß", "s"), ("y", "i"), ("v", "f"), ("dt", "t"), ("oo", "u"), ("ch", "sch"), ("c", "k"), ("ng", "g"), ("mm", "m")] {
            if right.chars().eq(c[i..].iter().copied().take(right.chars().count())) {
                add(2, i, right.chars().count(), wrong);
            }
        }
        if vowel(c[i]) && next == 'h' {
            add(2, i + 1, 1, "");
        } else if vowel(c[i]) && "rnml".contains(next) && c.get(i + 2).is_some_and(|x| !vowel(*x)) {
            add(3, i + 1, 0, "h");
        }
        // by hand: swapped, left out, the key next to it
        if i > 0 && next != ' ' && next != c[i] {
            add(3 + i % 2, i, 2, &format!("{next}{}", c[i]));
        }
        if i > 0 && next != c[i] && c[i - 1] != c[i] {
            add(3 + (i + 1) % 2, i, 1, "");
        }
        if let Some(x) = [('m', "n"), ('n', "m"), ('b', "p"), ('d', "t"), ('t', "d"), ('k', "g"), ('g', "k"), ('s', "z"), ('z', "s")].iter().find(|x| x.0 == c[i] && i > 0) {
            add(5, i, 1, x.1);
        }
        if i > 0 && !vowel(c[i]) && vowel(c[i - 1]) && vowel(next) {
            add(5, i, 1, &format!("{0}{0}", c[i]));
        }
    }
    out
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
    // The site takes "e-bike" alone for the kind the seller picked. Many leave it at "Herren" or "Damen" and only write it.
    if t.len() == 1 && ELECTRIC.contains(&t[0].as_str()) {
        add("fahrrad ebike".into());
    }
    for (long, short) in [("playstation ", "ps"), ("nintendo switch", "switch"), ("macbook ", "mac book "), ("iphone ", "i phone "), ("thinkpad ", "think pad "), ("xbox series ", "xbox ")] {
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

/// All the ways to say `query` that mean the same thing, as words: an ad has to have all words of one of them.
/// "Switch" alone is only the console where consoles are sold, and "Xbox X" may be an older one.
pub fn ways(query: &str, at_home: bool) -> Vec<Vec<String>> {
    let first = tokens(query);
    let loose = |p: &[String]| p.len() < first.len() && p[0] == "switch" && !at_home;
    let mut out: Vec<Vec<String>> = phrasings(query).iter().map(|p| tokens(p)).collect();
    // "Geforce 4070 Super": where graphics cards are sold, the number says it all
    if at_home && let [kind, number] = first.as_slice() && matches!(kind.as_str(), "rtx" | "gtx" | "rx") && number.len() >= 3 {
        out.push(vec![number.clone()]);
    }
    out.retain(|p| *p == first || !(p.is_empty() || loose(p) || (p[0] == "xbox" && p.len() < first.len())));
    out
}

/// Is it openly the one before or after? "PlayStation 4 mit 5 Spielen" and "PS4" are no PlayStation 5.
pub fn other_version(title: &str, query: &str) -> bool {
    let (t, q) = (tokens(title), tokens(query));
    let number = |w: &str| {
        let digits: String = w.chars().take_while(char::is_ascii_digit).collect();
        // "4mit" is a 4, "500gb" and "128" behind an iPhone are none
        let unit = matches!(&w[digits.len()..], "gb" | "tb" | "x" | "er" | "zoll" | "k" | "cm");
        digits.parse::<u32>().ok().filter(|_| !unit)
    };
    q.windows(2).any(|pair| {
        let (name, Ok(mine)) = (pair[0].as_str(), pair[1].parse::<u32>()) else { return false };
        if name.len() < 3 || !name.bytes().all(|b| b.is_ascii_lowercase()) || !synonyms(name).is_empty() {
            return false;
        }
        let short = if name == "playstation" { "ps" } else { name };
        let mut others = false;
        for (i, w) in t.iter().enumerate() {
            let glued = w.strip_prefix(name).or_else(|| w.strip_prefix(short)).filter(|r| !r.is_empty()).and_then(number);
            let run: Vec<u32> = if let Some(n) = glued {
                vec![n]
            } else if w == name || w == short {
                // "4mit" ends the row of numbers
                let bare = t[i + 1..].iter().take_while(|w| w.bytes().all(|b| b.is_ascii_digit())).count();
                t[i + 1..].iter().take(bare.max(1)).filter_map(|w| number(w)).collect()
            } else {
                continue;
            };
            if run.contains(&mine) {
                return false;
            }
            // as long as the one asked for: "iPhone 128" says nothing about the version, "Golf 1.6" neither
            others |= run.len() == 1 && run[0].to_string().len() == mine.to_string().len();
        }
        others
    })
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
        ELECTRIC,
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
    fn a_bicycle_with_a_motor() {
        let says = |ad: &str| {
            let all = tokens(ad);
            says(&all, &all.concat(), "e-bike") || misspelt(&all, "e-bike", true).is_some() || synonyms("ebike").iter().any(|s| super::says(&all, &all.concat(), s))
        };
        for ad in ["E-Bike Kalkhoff", "Ebike Damen", "KTM e bike", "Pedelec Kreidler", "Elektrofahrrad 28 Zoll", "Elektro-Fahrrad Prophete", "E-Bikes ab Lager"] {
            assert!(says(ad), "{ad}");
        }
        for ad in ["Damenfahrrad 28 Zoll", "Bulls Bike, einwandfrei", "Mountain Bike", "Rennrad elegant"] {
            assert!(!says(ad), "{ad}");
        }
        assert_eq!(phrasings("e-bike"), ["e-bike", "fahrrad ebike", "pedelec", "elektrofahrrad"]);
        assert!(accessory("E-Bike Akku 500 Wh", "e-bike").is_some() && accessory("Kalkhoff E-Bike mit neuem Akku", "e-bike").is_none());
    }

    #[test]
    fn on_the_same_shelf() {
        for ad in ["NEU! Mini Beamer 4K Mini Projektor WiFi6", "Soundbar HLX55W", "Rollo-Leinwand 95“ Beamer Heimkino", "Beamerleinwand", "Epson Projektor Beamer weiß", "Sony Soundbar HT-CT380", "Magenta TV One Streaming Box",
            "Kartina TV - EVA - Android Smart Box - TV-178K", "Ambilight Sync.Box komplett HDMI 2.1 55-65 Zoll neu", "Philips Hue Play Gradient Lightstrip 55 Zoll",
            "Apple TV 4K 1. Generation A1842 mit Siri Remote", "Amazon Fire TV Streaming Player", "Samsung HT-J 4500 5.1 3D Blu Ray Heimkinosystem", "Vodafone GigaTV Home Sound Box"] {
            assert!(neighbour(ad, "fernseher").is_some(), "{ad}");
        }
        for ad in ["TV Technisat HDTV Fernseher,Soundbar Bassreflex", "Sony Bravia Fernseher mit Samsung Blu-ray Player", "grosser Fernseher mit Reseiver 55zoll", "Panasonic TX-55ASW654", "LG 75-Zoll-Smart-TV mit Soundbar", "Xiaomi F2 Fire TV 55 Zoll", "Samsung Fernseher 55 mit Fire TV Stick", "Samsung QLED 55 Zoll"] {
            assert_eq!(neighbour(ad, "fernseher"), None, "{ad}");
        }
        for ad in ["E-Scooter Ninebot E2 Pro", "Elektroroller", "Smartgyro K2 PRO escooter e scooter", "Bosch Classic Line Mittelmotor Neu!!", "Impulse 2 Motor passt f Impulse 1", "Bosch PowerTube 400 BES2 Horizontal", "yamaha pw series st ebike motor",
            "Fahrradakku Silver Fish-2 mit Ladegerät", "27,5zoll Lapierre Felgensatz", "E Bike Einbausatz", "Xiaomi Electric Scooter 4 Ultra", "Bosch Performance Line CX E-Bike Motor 3. Generation"] {
            assert!(neighbour(ad, "e-bike").is_some() || accessory(ad, "e-bike").is_some(), "{ad}");
        }
        for ad in ["E-Bike Kalkhoff mit Bosch Motor", "E-MTB JEEP 7Gang Shimano Schaltung Elektromotor 250W", "Prophete E-Bike silber", "28 Damen E-Bike City-Pedelec in Weiß mit Bosch-Motor", "Cube Touring Slx", "E-Bike (Pedelec) MIFA mit MPF Mittelmotor",
            "Pedelec Bosch Mittelmotor", "Damenfahrrad mit Motor"] {
            assert_eq!(neighbour(ad, "e-bike"), None, "{ad}");
        }
        assert!(wanted("Fahrrad/E-Bike gefunden") && neighbour("Epson Beamer", "beamer").is_none());
    }

    #[test]
    fn how_sharp() {
        for ad in ["Samsung UE43KU6079U 43 Zoll", "LG 55UH650V", "Philips 65PUS7101/12", "Sony KD-55XE8096", "Fernseher 55 Zoll 4K", "LG 55 Zoll Ultra HD", "Samsung UHD 4 k Curved TV", "LG OLED55CX9LA", "Samsung QLED 55 Zoll", "Samsung GQ55Q60RGT"] {
            assert_eq!(uhd(ad, ""), Some(true), "{ad}");
        }
        for ad in ["Samsung UE55K5589SU Fernseher mit 55 Zoll", "TV Sony BRAVIA KDL-46NX705", "LG 50PM470S", "Philips 47PFL7666K/02", "LG 55 Zoll smart TV - Füll HD, 3D", "LCD-TV LG 55“", "Panasonic VIERA 46 Zoll Plasma TV", "Sony TV 32 Zoll", "LG 42LN5204"] {
            assert_eq!(uhd(ad, ""), Some(false), "{ad}");
        }
        assert_eq!((uhd("Panasonic TV 55 Zoll", "Läuft"), uhd("Fernseher", "leider kein 4K"), uhd("Fernseher 55", "Full HD und 4K Upscaling")), (None, Some(false), Some(true)));
    }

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
        for t in ["Akku defekt, sonst alles gut", "Die Konsole ist bis auf einen defekten USB-Port voll funktionsfähig", "Milchaufschäumer ist defekt", "Nichts ist kaputt oder gebrochen", "Nix kaputt Leute", "Kann auch für Bastler sein", "keine iCloud-Sperre etc.", "iCloud Sperre gelöscht", "Es stellte sich heraus, dass die Wasserpumpe defekt war. Diese habe ich ersetzt", "es ist hinten kaputt aber es läuft alles einwandfrei"] {
            assert_eq!(broken("Gerät", t), None, "{t}");
        }
        assert_eq!(flaw("ThinkPad", "Akku defekt").map(|f| f.1), Some(0.7));
        assert_eq!(flaw("PS5", "voll funktionsfähig, keine Defekte"), None);
        for t in ["Für Bastler, Netzteil dabei", "Gerät defekt, Akku fehlt", "Verkauf als defekt für Bastler", "Hat eine iCloud Sperre", "ist leider gesperrt", "Display defekt", "leider defekt"] {
            assert!(broken("Gerät", t).is_some(), "{t}");
        }
    }

    #[test]
    fn only_a_part() {
        for (t, q) in [("Staubbehälter für Dyson V11", "dyson"), ("Dyson LED Fugendüse", "dyson"), ("Vormotorfilter Dyson", "dyson"), ("Fehrnseher Podest", "fernseher"), ("Schwarzes TV Rack aus Glas", "fernseher"), ("Hemnes TV Board", "fernseher"), ("Besta IKEA TV Wohnwand Kombination", "fernseher"), ("Miele Produkte Entkalker und Reiniger für Kaffeevollautomaten", "kaffeevollautomat"),
            ("iPhone 14 Pro Rückglas neu", "iphone 14"), ("PS4 und PS5 Spiele", "playstation 5"), ("Lenovo ThinkPad Thunderbolt 3 Dock Type 40AC mit Netzteil", "thinkpad"), ("Dyson Staubsaugerzubehör", "dyson"),
            ("2x IBM ThinkPad Port Replicator II", "thinkpad"), ("Ferrari Rennlenkrad PS5", "playstation 5"), ("Original Akku für Sony PlayStation 5", "playstation 5"), ("iPhone 14 Akku neu", "iphone 14"), ("Couch Tisch", "sofa"), ("Sofa Tisch/ Couch Tisch", "sofa"), ("Couch Sessel neuwertig", "sofa"), ("Couchtisch Holz", "sofa"),
            ("ThinkPad T14 Gehäuse DE-Tastatur TrackPoint", "thinkpad"), ("Gartentisch mit Sofa", "sofa"), ("POLSTERREINIGUNG Sofa, Sessel, Stühle", "sofa")]
        {
            assert!(accessory(t, q).is_some(), "{t}");
        }
        for (t, q) in [("Dyson V10 Absolute Zubehör", "dyson"), ("Dyson V8 mit Bürste und Düse", "dyson"), ("PS5 und 2 Controller", "playstation 5"), ("PlayStation 5 und Spiele", "playstation 5"), ("iPhone 14 für Bastler", "iphone 14"),
            ("Verkaufe für 200 Euro iPhone 14", "iphone 14"), ("TV für Sony Fernseher Fans", "fernseher"), ("Kaffeevollautomat mit Milchbehälter", "kaffeevollautomat"), ("Dyson V11 viel Zubehör", "dyson"), ("Dyson Pure Cool Luftreiniger", "dyson"), ("Jura E8 mit Selbstreinigung", "kaffeevollautomat"), ("ThinkPad T14 für Studenten", "thinkpad"),
            ("Apple iPhone 14 Pro Max 256 GB Gold – optisch wie neu – OVP", "iphone 14"), ("Kaffeevollautomat automatisch reinigend", "kaffeevollautomat"), ("iPhone 14 PRO ▪︎ 91% akku", "iphone 14"), ("iPhone 14 Pro 128g Akku 78 mit ovp", "iphone 14"),
            ("Sony PlayStation 5 mit SteelSeries Arctis Nova 1 Headset", "playstation 5"), ("Dyson V11 Extra Akku-Stielsauger 545 Watt", "dyson"), ("Gaming PC i7-14700, RTX 4070ti 32GB RAM, Lianli O11 Gehäuse Wakü", "rtx 4070"),
            ("Gemütliches hochwertiges Sofa / Couch in grau von Möbel Peters", "sofa"), ("PS5 Slim / 2 Controller / 1 Ladestation", "playstation 5"), ("RTX 4070Ti Phoenix 3 lüfter", "rtx 4070"), ("ASUS ROG Strix G17 rtx 4070 Ryzen 9 32 ram ddr5", "rtx 4070"), ("Gemütliches Schlafsofa in Rot mit Bettkasten und 4 Kissen", "sofa"),
            ("Curved LG 55 ZOLL Fernseher m.Standfuß", "fernseher"), ("Samsung Fernseher mit Wohnwand", "fernseher"), ("iPhone 14 Pro 256 GB Logicboard getauscht", "iphone 14"), ("LG TV inkl. Soundboard", "fernseher"), ("Dyson V15s Detect Submarine – Top Zustand – neue Bürste", "dyson"), ("Sitzgarnitur: 2 Sessel, 2-Sitzer & 3-Sitzer Sofa, blau", "sofa"), ("Korbmöbel-Set mit 2-Sitzer-Sofa, Sessel und Couchtisch", "sofa")]
        {
            assert_eq!(accessory(t, q), None, "{t}");
        }
        assert!(!part_for("Gaming-PC in einem hochwertigen DeepCool Gehäuse. Perfekt für aktuelle Spiele", "rtx 4070") && part_for("Ich verkaufe diesen Wasserblock für RTX 3080", "rtx 3080"));
        assert!(wanted("ICH SUCHE Playstation 5") && !wanted("PS5, ich suche nichts"));
        assert_eq!(without_denied("iPhone 12 mini (kein iPhone 15 14)", "iphone 14"), "iPhone 12 mini (");
        assert_eq!(without_denied("iPhone 14, keine Kratzer", "iphone 14"), "iPhone 14, keine Kratzer");
    }

    #[test]
    fn parts_of_their_own_kind() {
        for (t, q) in [("Lautsprecherset für Philips 55 OLED 805/12 als Austauschsatz", "oled fernseher"), ("Original LG OLED TV Lautsprecher Set EAB64948314 77 Zoll", "oled fernseher"), ("LG OLED77C17LB Netzteilplatine Power Supply Board 77 Zoll", "oled fernseher"),
            ("Hauptplatine Philips OLED TV 805/12 mit allen Teilen", "oled fernseher"), ("Original Samsung T-Con Board BN96-55775A GQ65S90CAT OLED", "oled fernseher"), ("Original LG OLED Wi-Fi & Bluetooth Modul EAT65180201 77 Zoll", "oled fernseher"), ("Original LG OLED Infrarot Sensor & Joystick Board EBR8947150 77", "oled fernseher"),
            ("Bosch Powerpack 500 Gepäckträger Akku E-Bike", "e-bike"), ("Flyer-E-Bike Akku Lithium-Ionen Akku mit Ladestandsanzeige", "e-bike"), ("E-bike Bosch Akku 36V 8,0ah 288 wh", "e-bike"), ("akku e bike", "e-bike"), ("Lithium-Ionen-Akku E-Bike • CYCLE : BA20080", "e-bike"), ("SCART auf 3×Cinch Adapter", "fernseher"), ("Bosch PowerPack 725 Wh Rahmenakku Smart System E-Bike Akku", "e-bike"),
            ("Lupine SL NANO F für EBIKES Fahrradlampe (d7900) NEU", "e-bike"), ("ABVERKAUF AKTION Uebler X31 S 3 Fahrräder Anhängerkupplung NEU", "e-bike"), ("Shimano E-Bike Display", "e-bike")]
        {
            assert!(accessory(t, q).is_some(), "{t}");
        }
        for (t, q) in [("E-Bike Gazelle Miss Grace / 7-Gang / RH59 / 500er Akku / 4742km", "e-bike"), ("E-Bike Tiefeinsteiger weiß, 500 Wh Akku, 5-Gang Nabenschaltung", "e-bike"), ("Sparta E-Bike, 10 Jahre alt, Akku vor 3 Jahren erneuert", "e-bike"), ("Kalkhoff E-Bike gut erhalten, Akku schwach", "e-bike"), ("Hercules - Futura Sport I-8 - E-Bike - Bosch Smart System, 75Nm - 625Wh Akku - Pedelec", "e-bike"),
            ("Cube E-Bike Acces Pro 29 Zoll 500 Akku", "e-bike"), ("CONWAY CAIRON T 600 eBike BOSCH Perform. CX Motor 625Wh Akku NEU", "e-bike"), ("ABVERKAUF Velo de Ville SEB990 SUV RH 53 cm Reifen 27,5", "e-bike"), ("E-Bike mit neuem Display", "e-bike"),
            ("Philips OLED TV 55 Zoll auf Dreibein-Standfuß", "oled fernseher"), ("LG OLED 55 Zoll Fernseher mit CI Modul", "oled fernseher"), ("LG OLED C2 ( 48 )", "oled fernseher"), ("Solar Modul", "solar")]
        {
            assert_eq!(accessory(t, q), None, "{t}");
        }
    }

    #[test]
    fn versions() {
        for t in ["PlayStation 4mit 4 Controllern und 5 Spielen", "PS4 Slim 5 Spiele", "Sony PS 4 Pro", "Playstation 3"] {
            assert!(other_version(t, "playstation 5"), "{t}");
        }
        for t in ["PS5 Disc Edition", "PlayStation 5 und PS4", "Spiele für PS4 / PS5", "Sony Konsole", "Playstation 4/5 Controller", "Playstation 2x Controller"] {
            assert!(!other_version(t, "playstation 5"), "{t}");
        }
        assert!(other_version("iPhone 13 128GB", "iphone 14") && other_version("RTX 4060 Ti", "rtx 4070"));
        assert!(!other_version("iPhone 128GB schwarz", "iphone 14") && !other_version("VW Golf 1.6 TDI", "golf 7") && !other_version("RTX4070", "rtx 4070"));
        assert!(!other_version("Fernseher 50 Zoll", "fernseher 55"));
        assert!(ways("playstation 5", false).contains(&vec!["ps5".to_string()]));
        assert_eq!(ways("nintendo switch", false).len() + 1, ways("nintendo switch", true).len());
        assert_eq!(ways("xbox series x", true), [tokens("xbox series x")]);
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
        assert!(misspelt(&all, "fernseher", false).is_some() && misspelt(&all, "samsung", false).is_some() && misspelt(&all, "monitor", false).is_none() && misspelt(&tokens("RTX 3090"), "3080", false).is_none());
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
    fn typing_errors() {
        for (ad, want) in [("Playstaion 5", "playstation"), ("Playstadion 5", "playstation"), ("Playstaion5 Slim", "playstation5"), ("Play Staion 5", "playstation5"), ("Play Station 5", "playstation"), ("I Phone 14", "iphone"), ("Iphnoe 14", "iphone"), ("Ihpone", "iphone"),
            ("pihone 14", "iphone"), ("Fernseer", "fernseher"), ("Ferseher", "fernseher"), ("Kaffe Vollautomat", "kaffeevollautomat"), ("Kafeevolautomat", "kaffeevollautomat"), ("Grafikarte", "grafikkarte"), ("Dysno V8", "dyson"), ("Daison", "dyson"), ("Think Pad", "thinkpad"),
            ("Renrad", "rennrad"), ("Kuhlschrank", "Kühlschrank"), ("Nintedo", "nintendo")]
        {
            // too far for so short a word, but not among vacuum cleaners
            assert_eq!(misspelt(&tokens(ad), want, false).is_some(), ad != "Daison", "{ad}");
        }
        for (ad, want) in [("Gartenbahn", "gartenbank"), ("Holz Tablett", "tablet"), ("Playstation 4", "playstation5"), ("Motor", "monitor"), ("Tyson Handschuhe", "dyson"), ("Mein Phone 14", "iphone"), ("Playmobil Station", "playstation"), ("iPhone 14", "iphone")] {
            assert_eq!(misspelt(&tokens(ad), want, false), None, "{ad}");
        }
        assert!(misspelt(&tokens("Dysen V8"), "dyson", true).is_some() && misspelt(&tokens("Daison"), "dyson", true).is_none() && misspelt(&tokens("Bosch"), "dyson", true).is_none());
        let t = typos("Playstation 5");
        assert!((20..=TYPOS).contains(&t.len()) && t.iter().all(|x| x.ends_with(" 5")) && t.contains(&"playstaion 5".into()) && !t.contains(&"play station 5".into()), "{t:?}");
        let t = typos("fernseher");
        assert!(["fehrnseher", "ferneseher", "fernseer", "fernsehr", "ferseher"].iter().filter(|x| t.contains(&x.to_string())).count() >= 4, "{t:?}");
        assert!(typos("Kühlschrank").contains(&"kuhlschrank".into()) && typos("kaffeevollautomat").contains(&"kafeevollautomat".into()) && typos("grafikkarte").contains(&"grafikarte".into()));
        assert!(typos("ps5").is_empty() && typos("rtx 4070").is_empty());
        assert!(broken("TV", "ist leider deffekt").is_some() && broken("PS5 kapput", "").is_some() && broken("TV", "nicht deffekt").is_none());
        assert!(accessory("PS5 Contoller", "playstation 5").is_some() && accessory("Wandhalterrung Fernseher", "fernseher").is_some());
        assert!(ways("rtx 4070", true).contains(&vec!["4070".to_string()]) && ways("rtx 4070", false).len() == 2);
    }

    #[test]
    fn the_year_it_was_made() {
        for (text, want) in [("Baujahr: 2017, läuft", Some(2017)), ("BJ 2018", Some(2018)), ("bj2016", Some(2016)), ("gekauft im Mai 2019", Some(2019)), ("Rechnung von 2020 liegt bei", Some(2020)), ("Modell 2023, 1080p", None), ("wohnt seit 2015 hier", None)] {
            assert_eq!(made(text), want, "{text}");
        }
    }

    #[test]
    fn asks() {
        let t = tokens("Samsung Smartfernseher 55 Zoll RTX 3070 Ti");
        let g = t.concat();
        assert!(says(&t, &g, "fernseher") && says(&t, &g, "55") && says(&t, &g, "rtx3070") && !says(&t, &g, "oled"));
    }
}
