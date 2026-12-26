//! kleinanzeigen.de: addresses, the two pages we read, and a client that never hurries.

use crate::{html, when};
use std::time::{Duration, Instant};

const HOST: &str = "https://www.kleinanzeigen.de";
/// Never two requests closer together than this.
const GAP: Duration = Duration::from_millis(3500);
/// The site asks programs not to go further back than this; whoever wants more has to ask more narrowly.
pub const PAGES: u32 = 5;
pub const PER_PAGE: u32 = 25;
const PAGE_MAX: u64 = 6 << 20;

#[derive(Clone, Debug, Default)]
pub struct Found {
    pub id: u64,
    pub path: String,
    pub category: u32,
    pub title: String,
    pub text: String,
    pub price: Price,
    pub old_price: Option<u32>,
    pub plz: String,
    pub place: String,
    pub t: Option<i64>,
    pub image: Option<String>,
    pub shipping: bool,
    pub direct_buy: bool,
    pub wanted: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Price {
    pub euro: Option<u32>,
    pub vb: bool,
    pub free: bool,
}

#[derive(Debug, Default)]
pub struct Page {
    pub ads: Vec<Found>,
    pub total: u32,
}

#[derive(Clone, Debug, Default)]
pub struct Detail {
    pub title: String,
    pub text: String,
    pub price: Price,
    pub details: Vec<(String, String)>,
    pub pictures: u32,
    pub photos: Vec<String>,
    pub direct_buy: bool,
    pub seller: String,
    pub since: Option<String>,
    pub badges: Vec<String>,
    pub ads: Option<u32>,
    pub commercial: bool,
    pub reserved: bool,
}

/// What to ask for. Without a query it is the whole shelf.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Ask {
    pub query: String,
    pub category: Option<u32>,
    pub newest: bool,
    /// From and to in euros. Mostly none: the owner's own limits are applied here, and an unlimited page also teaches
    /// the market price.
    pub price: Option<(u32, u32)>,
    /// A state, see `geo::states`.
    pub place: Option<u32>,
    pub page: u32,
}

pub fn search_path(ask: &Ask) -> String {
    let Ask { query, category, newest, price, place, page } = ask;
    let mut slug = String::new();
    for w in query.split_whitespace() {
        if !slug.is_empty() && !slug.ends_with('-') {
            slug.push('-');
        }
        for c in w.to_lowercase().chars() {
            match c {
                'a'..='z' | '0'..='9' => slug.push(c),
                '-' | '/' | '.' | ',' | '+' | '"' | '\'' => {
                    if !slug.ends_with('-') && !slug.is_empty() {
                        slug.push('-');
                    }
                }
                _ => {
                    let mut b = [0; 4];
                    for x in c.encode_utf8(&mut b).bytes() {
                        slug.push_str(&format!("%{x:02X}"));
                    }
                }
            }
        }
    }
    let slug = slug.trim_matches('-');
    // newest first is what one gets anyway with a price, and the two together the site does not want
    let sort = if *newest && price.is_none() { "sortierung:neuste/" } else { "" };
    let limit = price.map_or(String::new(), |(from, to)| format!("preis:{from}:{to}/"));
    let pages = if *page > 1 { format!("seite:{page}/") } else { String::new() };
    let cat = category.map_or(String::new(), |c| format!("c{c}")) + &place.map_or(String::new(), |l| format!("l{l}"));
    if slug.is_empty() {
        // the whole shelf
        return format!("/s-{sort}{limit}{pages}{cat}");
    }
    format!("/s-{sort}{limit}{pages}{slug}/k0{cat}")
}

fn number(s: &str) -> Option<u32> {
    let d: String = s.split(',').next()?.chars().filter(char::is_ascii_digit).collect();
    d.parse().ok()
}

pub fn price(s: &str) -> Price {
    let low = s.to_lowercase();
    Price { euro: if s.contains('€') { number(s) } else { None }, vb: low.contains("vb"), free: low.contains("verschenken") }
}

pub fn parse_search(page: &str, now: i64) -> Page {
    let mut ads = Vec::with_capacity(27);
    for part in page.split("<article").skip(1) {
        let a = part.split("</article>").next().unwrap_or("");
        if let Some(ad) = article(a, now) {
            ads.push(ad);
        }
    }
    // "1 - 25 von 60.601 Ergebnissen", "1 - 25 von 2.394 TV & Video Kleinanzeigen"
    let total = page.match_indices(" von ").find_map(|(i, _)| {
        let mut before = page[..i].rsplit(|c: char| c.is_whitespace() || c == '>');
        let counts = |s: &str| s.starts_with(|c: char| c.is_ascii_digit()) && s.chars().all(|c| c.is_ascii_digit() || c == '.');
        let n = page[i + 5..].split(' ').next()?;
        (before.next().is_some_and(counts) && before.next() == Some("-") && counts(n)).then(|| number(n)).flatten()
    });
    let total = total.unwrap_or(ads.len() as u32);
    Page { ads, total }
}

fn article(a: &str, now: i64) -> Option<Found> {
    let id = html::attr(a, "data-adid")?.parse().ok()?;
    let path = html::attr(a, "data-href")?.to_string();
    if !path.starts_with("/s-anzeige/") {
        return None;
    }
    let category = path.rsplit('/').next()?.split('-').nth(1)?.parse().ok()?;
    let head = a.find("<h3").unwrap_or(0);
    let body = &a[head..];
    let title = html::text(html::between(body, "<h3", "</h3>").map(|t| t.split_once('>').map_or("", |x| x.1))?);
    // the structured data carries a longer text than the card shows
    let long = html::between(a, "<script type=\"application/ld+json\">", "</script>")
        .and_then(|j| serde_json::from_str::<serde_json::Value>(j).ok())
        .and_then(|v| v["description"].as_str().map(html::text));
    let after = body.find("</h3>").map_or("", |i| &body[i..]);
    let mut lines = after.split("<p").skip(1).map(|p| p.split_once('>').map_or("", |x| x.1).split("</p>").next().unwrap_or(""));
    let short = lines.next().map(html::text).unwrap_or_default();
    let mut found = Price::default();
    let mut old = None;
    for l in lines {
        let t = html::text(l);
        if t.contains('€') || t == "VB" || t.to_lowercase().contains("verschenken") {
            // a lowered price: the old one stands behind it
            let first = t.split('€').next().unwrap_or("");
            found = price(&t);
            found.euro = if t.contains('€') { number(first) } else { None };
            old = t.split('€').nth(1).filter(|_| t.matches('€').count() > 1).and_then(number).filter(|o| Some(*o) > found.euro);
            break;
        }
    }
    if old.is_none()
        && let Some(i) = after.find("line-through")
    {
        old = number(&html::text(after[i..].split_once('>')?.1.split('<').next()?)).filter(|o| Some(*o) > found.euro);
    }
    let spans: Vec<String> = a[..head].split("<span").skip(1).map(|s| html::text(s.split_once('>').map_or("", |x| x.1).split("</span>").next().unwrap_or(""))).collect();
    let spot = spans.iter().find(|s| s.len() >= 5 && s.as_bytes()[..5].iter().all(u8::is_ascii_digit)).cloned().unwrap_or_default();
    let t = spans.iter().find_map(|s| when::parse(s, now));
    let tags = html::text(after);
    let image = html::between(a, "<img", ">").and_then(|i| html::attr(i, "src")).map(html::decode)
        .filter(|i| i.starts_with("https://img.kleinanzeigen.de/"));
    Some(Found {
        id, path, category,
        text: long.filter(|l| l.len() > short.len()).unwrap_or(short),
        price: found, old_price: old,
        plz: spot.get(..5).unwrap_or("").into(),
        place: spot.get(5..).unwrap_or("").trim().into(),
        t, image,
        shipping: tags.contains("Versand möglich"),
        direct_buy: tags.contains("Direkt kaufen"),
        wanted: a[..].contains(">Gesuch<") || title.to_lowercase().starts_with("suche "),
        title,
    })
}

/// None: the page shows no ad (sold, deleted).
pub fn parse_detail(page: &str) -> Option<Detail> {
    let raw = html::by_id(page, "viewad-title", "</h1>")?;
    let mut title = String::new();
    let mut reserved = false;
    // state labels are always there and only hidden while they do not apply
    let mut rest = raw;
    while let Some(i) = rest.find("<span") {
        title.push_str(&rest[..i]);
        let span = &rest[i..];
        let end = span.find("</span>").map_or(span.len(), |e| e + 7);
        let label = html::text(&span[..end]);
        if !span[..span.find('>').unwrap_or(0)].contains("is-hidden") {
            if ["Reserviert", "Verkauft", "Gelöscht"].iter().any(|w| label.starts_with(w)) { reserved = true } else { title.push_str(&label) }
        }
        rest = &span[end..];
    }
    title.push_str(rest);
    let mut details = Vec::new();
    if let Some(list) = html::by_id(page, "viewad-details", "</section>").or_else(|| html::by_id(page, "viewad-details", "viewad-description")) {
        for li in list.split("addetailslist--detail\"").skip(1) {
            let li = li.split("</li>").next().unwrap_or("");
            let Some((k, v)) = li.split_once("<span") else { continue };
            details.push((html::text(k.trim_start_matches('>')), html::text(v.split_once('>').map_or("", |x| x.1))));
        }
    }
    let seller = page.find("id=\"viewad-contact\"").map_or("", |i| &page[i..]);
    let seller = &seller[..seller.find("viewad-ad-id-box").unwrap_or(seller.len())];
    let name = seller.match_indices("userprofile-vip").map(|(i, _)| &seller[i..]).find_map(|s| {
        let t = html::text(s.split_once('>')?.1.split("</span>").next()?);
        (t.chars().count() > 1 && !t.contains("Nutzer") && !t.contains("Aktiv")).then_some(t)
    });
    let words = html::text(seller);
    Some(Detail {
        title: html::text(&title),
        text: html::text(&html::by_id(page, "viewad-description-text", "</p>").unwrap_or("").replace("<br", "\n<br")),
        price: price(&html::text(html::by_id(page, "viewad-price", "</h2>").unwrap_or(""))),
        details,
        pictures: page.matches("class=\"galleryimage-element").count() as u32,
        photos: page.split("class=\"galleryimage-element").skip(1).filter_map(|g| html::attr(html::between(g, "<img", ">")?, "src").map(html::decode)).take(crate::eye::PHOTOS).collect(),
        direct_buy: page.contains("Direkt kaufen</") || page.contains("Sicher bezahlen</"),
        seller: name.unwrap_or_default(),
        since: words.split("Aktiv seit ").nth(1).and_then(|s| s.get(..10)).map(String::from),
        badges: seller.split("userbadge-tag").skip(1).filter_map(|b| Some(html::text(b.split_once('>')?.1.split("</a>").next()?))).filter(|b| !b.is_empty()).collect(),
        ads: words.find(" Anzeigen online").or_else(|| words.find(" Anzeige online")).and_then(|i| words[..i].rsplit(' ').next()?.parse().ok()),
        commercial: words.contains("Gewerblicher Nutzer"),
        reserved,
    })
}

#[derive(Debug)]
pub enum Trouble {
    /// The site asks for less: wait, never push through.
    Refused(u16),
    Gone,
    Net(String),
}

pub struct Client {
    agent: ureq::Agent,
    last: Option<Instant>,
}

impl Client {
    pub fn new() -> Self {
        let agent = ureq::Agent::config_builder().timeout_global(Some(Duration::from_secs(25))).http_status_as_error(false)
            .user_agent(concat!("magpie/", env!("CARGO_PKG_VERSION"))).build().new_agent();
        Client { agent, last: None }
    }

    fn get(&mut self, path: &str) -> Result<String, Trouble> {
        if let Some(wait) = self.last.and_then(|l| GAP.checked_sub(l.elapsed())) {
            std::thread::sleep(wait);
        }
        self.last = Some(Instant::now());
        let mut answer = self.agent.get(format!("{HOST}{path}")).header("Accept", "text/html").header("Accept-Language", "de-DE,de;q=0.9")
            .call().map_err(|e| Trouble::Net(e.to_string()))?;
        match answer.status().as_u16() {
            200 => {}
            404 | 410 => return Err(Trouble::Gone),
            c @ (401 | 403 | 418 | 429 | 503) => return Err(Trouble::Refused(c)),
            c => return Err(Trouble::Net(format!("HTTP {c}"))),
        }
        answer.body_mut().with_config().limit(PAGE_MAX).lossy_utf8(true).read_to_string().map_err(|e| Trouble::Net(e.to_string()))
    }

    pub fn search(&mut self, ask: &Ask) -> Result<Page, Trouble> {
        let s = self.get(&search_path(ask))?;
        let found = parse_search(&s, when::now());
        // an empty result still is a result page; anything else is a wall
        if found.ads.is_empty() && !s.contains("srchrslt") {
            return Err(Trouble::Refused(200));
        }
        Ok(found)
    }

    pub fn detail(&mut self, path: &str) -> Result<Detail, Trouble> {
        let s = self.get(path)?;
        match parse_detail(&s) {
            Some(d) => Ok(d),
            None if s.contains("srchrslt") || s.contains("nicht mehr verfügbar") => Err(Trouble::Gone),
            None => Err(Trouble::Refused(200)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const CARD: &str = r#"<h1>1 - 25 von 60.601 Ergebnissen für</h1><article class="x" data-adid="42" data-href="/s-anzeige/tv-55/42-175-4328"><div>
<script type="application/ld+json">{"title":"TV","description":"Läuft gut &amp; ohne Kratzer, lange Fassung"}</script><img class="a" src="https://img.kleinanzeigen.de/api/x?rule=$_2.AUTO" alt="b"></div>
<div><svg viewBox="0"></svg><span>10115 Mitte</span></div><div><span>Heute, 15:20</span></div>
<h3 class="t"><a href="/x">TV 55&quot; OLED</a></h3><p class="d">Läuft gut...</p><div><p class="p">1.300 € VB<span class="line-through">1.450 €</span></p></div><p><span>Versand möglich</span></p></article>"#;

    #[test]
    fn card() {
        let p = parse_search(CARD, 1_798_294_865);
        assert_eq!((p.total, p.ads.len()), (60_601, 1));
        assert_eq!(parse_search("Preis von 3 bis 5 <h1>1 - 25 von 2.394 TV & Video Kleinanzeigen</h1>", 0).total, 2394);
        let a = &p.ads[0];
        assert_eq!((a.id, a.category, a.title.as_str()), (42, 175, "TV 55\" OLED"));
        assert_eq!(a.price, Price { euro: Some(1300), vb: true, free: false });
        assert_eq!((a.old_price, a.plz.as_str(), a.place.as_str(), a.t), (Some(1450), "10115", "Mitte", Some(1_798_294_800)));
        assert!(a.shipping && !a.wanted && a.text.ends_with("lange Fassung") && a.image.is_some());
    }

    #[test]
    fn addresses() {
        let path = |query: &str, category, newest, price, page| search_path(&Ask { query: query.into(), category, newest, price, page, place: None });
        assert_eq!(path("Fernseher 55\" oled", None, true, None, 1), "/s-sortierung:neuste/fernseher-55-oled/k0");
        assert_eq!(path("Kühlschrank", Some(176), false, None, 3), "/s-seite:3/k%C3%BChlschrank/k0c176");
        assert_eq!(path("", Some(175), true, None, 2), "/s-sortierung:neuste/seite:2/c175");
        assert_eq!(path("playstation 5", Some(279), true, Some((60, 260)), 2), "/s-preis:60:260/seite:2/playstation-5/k0c279");
        let near = Ask { category: Some(217), place: Some(3799), price: Some((50, 90)), page: 1, ..Ask::default() };
        assert_eq!(search_path(&near), "/s-preis:50:90/c217l3799");
        assert_eq!(search_path(&Ask { query: "e-bike".into(), price: None, newest: true, ..near }), "/s-sortierung:neuste/e-bike/k0c217l3799");
    }

    #[test]
    fn detail() {
        let d = parse_detail(r#"<h1 id="viewad-title" class="b"><span class="pvap-reserved-title is-hidden">Reserviert</span> TV 55</h1>
<h2 id="viewad-price"> 300 € VB</h2><div id="viewad-details"><li class="addetailslist--detail"> Zustand<span class="addetailslist--detail--value" > Defekt</span></li></div>
<div class="galleryimage-element current" data-ix="0"><img src="https://img.kleinanzeigen.de/a?rule=$_59.AUTO" alt="x"/></div><div class="galleryimage-element"><img
src="https://img.kleinanzeigen.de/b?rule=$_59.AUTO"/></div>
<p id="viewad-description-text">Eins<br/>Zwei</p><div id="viewad-contact"><span class="text userprofile-vip"><a>Kim</a></span><a class="userbadge-tag"><i></i> TOP&nbsp;Zufriedenheit</a>
<span class="userprofile-vip-details-text">Privater Nutzer</span><span class="userprofile-vip-details-text">Aktiv seit 21.01.2012</span> 40 Anzeigen online</div>viewad-ad-id-box"#).unwrap();
        assert_eq!((d.title.as_str(), d.text.as_str(), d.reserved, d.price.euro), ("TV 55", "Eins Zwei", false, Some(300)));
        assert_eq!((d.seller.as_str(), d.since.as_deref(), d.ads), ("Kim", Some("21.01.2012"), Some(40)));
        assert_eq!((d.details[0].1.as_str(), d.badges.len()), ("Defekt", 1));
        assert_eq!((d.pictures, d.photos), (2, vec!["https://img.kleinanzeigen.de/a?rule=$_59.AUTO".to_string(), "https://img.kleinanzeigen.de/b?rule=$_59.AUTO".to_string()]));
    }
}
