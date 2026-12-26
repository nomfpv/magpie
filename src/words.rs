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

/// The accessory the ad is really about, unless the search asked for one.
pub fn accessory(title: &str, query: &str) -> Option<&'static str> {
    let asked = tokens(query);
    // everything behind "+", "&" or a bracket comes along with the thing
    let main = title.split(['+', '&', '(', '|']).next().filter(|m| m.trim().len() > 3).unwrap_or(title);
    let t = tokens(main);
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
        assert!(accessory("Fernsehsessel grau", "fernseher").is_some());
        assert!(accessory("Wandhalterung für Samsung TV", "fernseher").is_some());
        assert!(accessory("Samsung TV 55 inkl. Wandhalterung", "fernseher").is_none());
        assert!(accessory("Samsung TV + Fernbedienung", "fernseher").is_none());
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
