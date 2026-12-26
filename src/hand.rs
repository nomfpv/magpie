//! Sends a message from the owner's own account, through `hand`: a real browser next door in which the owner logged in.
//! Only ever after a press on the button, one ad at a time.

use serde_json::{Value, json};
use std::time::Duration;

pub struct Hand {
    url: String,
    token: String,
    agent: ureq::Agent,
    /// Where the login window is reached, seen from the owner.
    pub port: u16,
}

/// More messages than this per hour look like a machine, and the account pays for it.
pub const PER_HOUR: usize = 8;

impl Hand {
    pub fn from_env() -> Result<Option<Hand>, String> {
        let Ok(url) = std::env::var("MAGPIE_HAND_URL") else { return Ok(None) };
        let file = std::env::var("MAGPIE_HAND_TOKEN_FILE").map_err(|_| "MAGPIE_HAND_TOKEN_FILE is missing")?;
        let token = std::fs::read_to_string(&file).map_err(|e| format!("{file}: {e}"))?.trim().to_string();
        let port = std::env::var("MAGPIE_HAND_PORT").ok().and_then(|p| p.parse().ok()).unwrap_or(3133);
        let agent = ureq::Agent::config_builder().timeout_global(Some(Duration::from_secs(110))).http_status_as_error(false).build().new_agent();
        Ok(Some(Hand { url, token, agent, port }))
    }

    pub fn ask(&self, what: &str, body: Option<Value>) -> Result<Value, String> {
        let url = format!("{}/{what}", self.url);
        let answer = match body {
            Some(b) => self.agent.post(&url).header("X-Magpie", &self.token).send_json(b),
            None => self.agent.get(&url).header("X-Magpie", &self.token).config().timeout_global(Some(Duration::from_secs(4))).build().call(),
        };
        answer.map_err(|_| "Der Sende-Dienst antwortet nicht.".to_string())?.body_mut().read_json().map_err(|_| "Der Sende-Dienst antwortet Unsinn.".into())
    }

    pub fn view(&self) -> Value {
        match self.ask("state", None) {
            Ok(v) => json!({"able": true, "login": v["login"] == true, "window": v["window"] == true}),
            Err(e) => json!({"able": false, "login": false, "window": false, "line": e}),
        }
    }
}
