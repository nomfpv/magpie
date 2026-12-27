//! What the server says and how to ask it. The fields are the ones of the page in `web/`.

use std::time::Duration;

use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::Value;

#[derive(Deserialize, Default, Clone, Debug)]
#[serde(default)]
pub struct State {
    pub now: i64,
    pub rev: i64,
    pub status: Status,
    pub settings: Settings,
    pub ai: Ai,
    pub watches: Vec<Watch>,
}

#[derive(Deserialize, Default, Clone, Debug)]
#[serde(default)]
pub struct Status {
    pub state: String,
    pub line: String,
    pub last_scan: Option<i64>,
    pub next_scan: Option<i64>,
    pub ads_today: i64,
    pub blocked_until: Option<i64>,
}

#[derive(Deserialize, Default, Clone, Debug)]
#[serde(default)]
pub struct Settings {
    pub plz: String,
    pub radius_km: Option<i64>,
    pub name: String,
    pub pickup: String,
    pub push: bool,
    pub quiet: Option<Quiet>,
    pub ai: String,
}

/// Who can take a second look at the ads, and who does.
#[derive(Deserialize, Default, Clone, Debug)]
#[serde(default)]
pub struct Ai {
    pub able: bool,
    pub eyes: Vec<Eye>,
    pub line: Option<String>,
    pub today: i64,
    pub per_day: i64,
    /// Who looks through everything new before, when that is somebody else.
    pub scout: Option<Scout>,
}

#[derive(Deserialize, Default, Clone, Debug)]
#[serde(default)]
pub struct Scout {
    pub name: String,
    pub today: i64,
    pub per_day: i64,
}

#[derive(Deserialize, Default, Clone, Debug)]
#[serde(default)]
pub struct Eye {
    pub id: String,
    pub name: String,
    pub ready: bool,
    pub missing: Option<String>,
}

#[derive(Deserialize, Default, Clone, Copy, Debug)]
pub struct Quiet {
    pub from: i64,
    pub to: i64,
}

#[derive(Deserialize, Default, Clone, Debug)]
#[serde(default)]
pub struct Watch {
    pub id: i64,
    pub name: String,
    pub query: String,
    pub active: bool,
    pub must: Vec<String>,
    pub not: Vec<String>,
    pub price_min: Option<i64>,
    pub price_max: Option<i64>,
    /// Came out this year or later.
    pub year_min: Option<i64>,
    pub book: Option<Book>,
    pub radius_km: Option<i64>,
    pub shipping: bool,
    pub defects: bool,
    pub commercial: bool,
    pub level: String,
    pub wish: String,
    pub category: Option<Category>,
    pub categories: Vec<Category>,
    pub every_s: i64,
    pub next_scan: Option<i64>,
    pub learning: bool,
    pub error: Option<String>,
    pub market: Option<Market>,
    pub today: i64,
    pub hits: i64,
    /// Cheap ones nobody has looked at yet.
    pub waiting: i64,
    pub sweep: Option<Sweep>,
}

/// The good models it knows, and the lines that are too old.
#[derive(Deserialize, Default, Clone, Copy, Debug)]
#[serde(default)]
pub struct Book {
    pub models: i64,
    pub old: i64,
}

/// How far the way through everything that already stands near home has got, in states.
#[derive(Deserialize, Default, Clone, Copy, Debug)]
#[serde(default)]
pub struct Sweep {
    pub places: i64,
    pub left: i64,
    pub read: i64,
}

#[derive(Deserialize, Default, Clone, Debug)]
#[serde(default)]
pub struct Category {
    pub id: i64,
    pub name: String,
    pub n: Option<i64>,
}

#[derive(Deserialize, Default, Clone, Debug)]
#[serde(default)]
pub struct Market {
    pub n: i64,
    pub total: Option<i64>,
    pub median: Option<i64>,
    pub low: Option<i64>,
    pub high: Option<i64>,
    pub hist: Vec<Bin>,
    pub categories: Vec<Category>,
    pub samples: Vec<Similar>,
}

#[derive(Deserialize, Default, Clone, Copy, Debug)]
#[serde(default)]
pub struct Bin {
    pub from: i64,
    pub to: i64,
    pub n: i64,
}

#[derive(Deserialize, Default, Clone, Debug)]
#[serde(default)]
pub struct Deal {
    pub id: i64,
    pub watch: i64,
    pub title: String,
    pub text: String,
    pub price: Option<i64>,
    pub old_price: Option<i64>,
    pub vb: bool,
    pub free: bool,
    pub shipping: bool,
    pub direct_buy: bool,
    pub plz: String,
    pub place: String,
    pub km: Option<f64>,
    pub t: i64,
    pub url: String,
    pub image: Option<String>,
    pub fair: Option<i64>,
    pub low: Option<i64>,
    pub high: Option<i64>,
    pub off: Option<f64>,
    pub score: Option<f64>,
    pub grade: String,
    pub basis: Option<i64>,
    pub confidence: Option<f64>,
    pub risk_level: String,
    pub reasons: Vec<Reason>,
    pub seller: Option<Seller>,
    pub status: String,
    pub sent: Option<i64>,
    pub gone: bool,
    pub out: Option<String>,
    /// Good enough to be told about, whether or not the phone was already told.
    pub news: bool,
    pub offers: Vec<Offer>,
    pub similar: Vec<Similar>,
    pub ai: Option<Look>,
    /// Which one it is, when it came out and what exactly that brings second hand.
    pub model: String,
    pub year: Option<i64>,
    pub resale: Option<i64>,
    /// In one line, what puts it where it is.
    pub why: String,
    /// Cheap so far, but the model has not seen it yet. Set here, not by the server.
    #[serde(skip)]
    pub pending: bool,
}

/// What the model made of it.
#[derive(Deserialize, Default, Clone, Debug)]
#[serde(default)]
pub struct Look {
    pub verdict: String,
    pub line: String,
    pub by: String,
    pub points: Option<i64>,
    pub used: Option<i64>,
    /// What an equally good one costs new.
    pub new: Option<i64>,
}

#[derive(Deserialize, Default, Clone, Debug)]
#[serde(default)]
pub struct Reason {
    pub good: bool,
    pub text: String,
}

#[derive(Deserialize, Default, Clone, Debug)]
#[serde(default)]
pub struct Seller {
    pub name: Option<String>,
    pub since: Option<String>,
    pub badges: Vec<String>,
    pub ads: Option<i64>,
    pub commercial: bool,
}

#[derive(Deserialize, Default, Clone, Debug)]
#[serde(default)]
pub struct Offer {
    pub kind: String,
    pub price: Option<i64>,
    pub text: String,
    pub recommended: bool,
}

#[derive(Deserialize, Default, Clone, Debug)]
#[serde(default)]
pub struct Similar {
    pub title: String,
    pub price: Option<i64>,
    pub t: i64,
}

#[derive(Deserialize, Default, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct Account {
    pub able: bool,
    pub login: bool,
    pub window: bool,
}

#[derive(Deserialize)]
struct Deals {
    deals: Vec<Deal>,
}

#[derive(Deserialize)]
struct One {
    deal: Deal,
}

pub const AWAY: &str = "magpie ist nicht erreichbar.";
const MOST: u64 = 24 * 1024 * 1024;

#[derive(Clone)]
pub struct Api {
    agent: ureq::Agent,
    pub base: String,
}

impl Api {
    pub fn new(server: &str) -> Api {
        let agent = ureq::Agent::config_builder()
            .http_status_as_error(false)
            .timeout_connect(Some(Duration::from_secs(6)))
            .user_agent(concat!("magpie-desk/", env!("CARGO_PKG_VERSION")))
            .build()
            .into();
        Api { agent, base: address(server) }
    }

    /// Blocks: only for threads that may wait.
    pub fn call(&self, method: &str, path: &str, body: Option<Value>, wait: u64) -> Result<Value, String> {
        let sent = body.map(|b| b.to_string()).unwrap_or_default();
        let mut request = ureq::http::Request::builder().method(method).uri(format!("{}{path}", self.base));
        if !sent.is_empty() {
            request = request.header("Content-Type", "application/json");
        }
        let request = request.body(sent).map_err(|_| "Die Adresse vom Server stimmt nicht.".to_string())?;
        let request = self.agent.configure_request(request).timeout_global(Some(Duration::from_secs(wait))).allow_non_standard_methods(true).build();
        let mut answer = self.agent.run(request).map_err(|_| AWAY.to_string())?;
        let status = answer.status().as_u16();
        let text = answer.body_mut().with_config().limit(MOST).read_to_string().map_err(|_| AWAY.to_string())?;
        let json: Option<Value> = serde_json::from_str(&text).ok();
        if status >= 400 {
            let line = json.as_ref().and_then(|j| j["error"].as_str()).map(str::to_string);
            return Err(line.unwrap_or_else(|| format!("Fehler {status}")));
        }
        json.ok_or_else(|| "Unter dieser Adresse antwortet kein magpie.".to_string())
    }

    fn get<T: DeserializeOwned>(&self, path: &str) -> Result<T, String> {
        let json = self.call("GET", path, None, 20)?;
        serde_json::from_value(json).map_err(|_| "Der Server spricht eine andere Version.".to_string())
    }

    pub fn state(&self) -> Result<State, String> {
        let json = self.call("GET", "/api/state", None, 15)?;
        if !json["watches"].is_array() {
            return Err("Unter dieser Adresse antwortet kein magpie.".into());
        }
        serde_json::from_value(json).map_err(|_| "Der Server spricht eine andere Version.".to_string())
    }

    pub fn deals(&self, watch: Option<i64>, view: &str, best: bool) -> Result<Vec<Deal>, String> {
        let watch = watch.map_or("all".to_string(), |w| w.to_string());
        self.get::<Deals>(&format!("/api/deals?watch={watch}&view={view}&order={}&limit={}", if best { "best" } else { "new" }, if view == "all" { 300 } else { 200 })).map(|d| d.deals)
    }

    pub fn deal(&self, id: i64) -> Result<Deal, String> {
        self.get::<One>(&format!("/api/deals/{id}")).map(|d| d.deal)
    }

    pub fn account(&self) -> Result<Account, String> {
        self.get("/api/account")
    }

    /// A picture of an ad, only from where Kleinanzeigen keeps them.
    pub fn picture(&self, url: &str) -> Option<Vec<u8>> {
        if !url.starts_with(PICTURES) {
            return None;
        }
        let mut answer = self.agent.get(url).config().timeout_global(Some(Duration::from_secs(20))).build().call().ok()?;
        if !answer.status().is_success() {
            return None;
        }
        answer.body_mut().with_config().limit(MOST).read_to_vec().ok()
    }

    /// Another door of the same server (its login window has a port of its own).
    pub fn door(&self, secure: bool, port: i64, path: &str) -> String {
        let host = self.base.split("://").nth(1).unwrap_or("");
        let host = host.split('/').next().unwrap_or("");
        // an IPv6 address keeps its brackets, only the port goes
        let host = match host.rfind(':') {
            Some(at) if !host[at..].contains(']') => &host[..at],
            _ => host,
        };
        format!("{}://{host}:{port}{path}", if secure { "https" } else { "http" })
    }
}

const PICTURES: &str = "https://img.kleinanzeigen.de/";
const ADS: &str = "https://www.kleinanzeigen.de/";

/// What a person types as the address, as one that can be asked.
pub fn address(typed: &str) -> String {
    let typed = typed.trim().trim_end_matches('/');
    if typed.starts_with("http://") || typed.starts_with("https://") { typed.to_string() } else { format!("http://{typed}") }
}

impl Deal {
    pub fn link(&self) -> Option<&str> {
        self.url.starts_with(ADS).then_some(self.url.as_str())
    }

    /// The picture in the size it is shown in.
    pub fn picture(&self, large: bool) -> Option<String> {
        let url = self.image.as_deref()?;
        if !url.starts_with(PICTURES) {
            return None;
        }
        let plain = url.split('?').next().unwrap_or(url);
        Some(format!("{plain}?rule=$_{}.AUTO", if large { 59 } else { 35 }))
    }

    /// How it is shown: what may be a scam does not shine.
    pub fn sheen(&self) -> &str {
        match self.grade.as_str() {
            _ if self.risk_level == "high" => "normal",
            "krass" | "gut" if self.pending => "ok",
            g => g,
        }
    }

    /// No praise before somebody has looked.
    pub fn rank(&self) -> f64 {
        if self.pending { self.score.unwrap_or(0.) / 2. - 100. } else { self.score.unwrap_or(0.) }
    }

    /// What such a thing usually costs. Where there is little to compare with, the model knows better.
    pub fn usual(&self) -> Option<i64> {
        self.resale.or_else(|| self.ai.as_ref().and_then(|l| l.used).filter(|_| self.confidence.is_none_or(|v| v < 0.4))).or(self.fair)
    }

    pub fn grade_name(&self) -> &'static str {
        if self.pending { "ungeprüft" } else { crate::say::grade(&self.grade) }
    }

    pub fn offer(&self, kind: Option<&String>) -> Option<&Offer> {
        let named = |k: &String| self.offers.iter().find(|o| o.kind == *k);
        kind.and_then(named).or_else(|| self.offers.iter().find(|o| o.recommended)).or(self.offers.first())
    }

    pub fn kept(&self) -> bool {
        matches!(self.status.as_str(), "saved" | "contacted")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn addresses() {
        assert_eq!(address(" 192.0.2.7:3131/ "), "http://192.0.2.7:3131");
        assert_eq!(address("https://magpie.example.com"), "https://magpie.example.com");
        assert_eq!(Api::new("192.0.2.7:3131").door(true, 3132, "/x"), "https://192.0.2.7:3132/x");
        assert_eq!(Api::new("http://[2001:db8::1]:3131").door(false, 1, "/"), "http://[2001:db8::1]:1/");
        assert_eq!(Api::new("https://magpie.example.com").door(true, 3132, "/"), "https://magpie.example.com:3132/");
    }

    #[test]
    fn only_links_that_lead_to_the_site() {
        let deal = |url: &str, image: &str| Deal { url: url.into(), image: Some(image.into()), ..Deal::default() };
        let good = deal("https://www.kleinanzeigen.de/s-anzeige/x/1", "https://img.kleinanzeigen.de/a/b?rule=$_2.AUTO");
        assert!(good.link().is_some());
        assert_eq!(good.picture(true).unwrap(), "https://img.kleinanzeigen.de/a/b?rule=$_59.AUTO");
        let bad = deal("https://www.kleinanzeigen.de.example.com/", "https://example.com/x");
        assert!(bad.link().is_none() && bad.picture(false).is_none());
    }

    #[test]
    fn an_answer_with_holes() {
        let json = r#"{"id":5,"title":"TV","km":3,"score":84,"seller":null,"off":0.3,"offers":[{"kind":"fair","price":10,"text":"a"},{"kind":"dreist","text":"b","recommended":true}]}"#;
        let d: Deal = serde_json::from_str(json).unwrap();
        assert_eq!(d.offer(None).unwrap().kind, "dreist");
        assert_eq!(d.offer(Some(&"fair".into())).unwrap().text, "a");
        assert_eq!(d.offer(Some(&"weg".into())).unwrap().kind, "dreist");
    }
}
