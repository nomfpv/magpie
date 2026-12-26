//! What this PC remembers: where the server is and how the window likes to be.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct Config {
    pub server: String,
    /// Show a small window when a new deal turns up.
    pub popups: bool,
    /// Best first instead of newest first.
    pub best: bool,
    pub width: f32,
    pub height: f32,
}

impl Default for Config {
    fn default() -> Self {
        Config { server: "http://127.0.0.1:3131".into(), popups: true, best: false, width: 1320., height: 860. }
    }
}

fn file() -> Option<PathBuf> {
    let home = std::env::var_os("APPDATA").map(PathBuf::from).or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))?;
    Some(home.join("magpie").join("desk.json"))
}

impl Config {
    pub fn load() -> Config {
        let mut c: Config = file().and_then(|f| std::fs::read(f).ok()).and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
        if let Ok(server) = std::env::var("MAGPIE_URL") {
            c.server = server;
        }
        c
    }

    pub fn save(&self) {
        if cfg!(test) {
            return;
        }
        let Some(file) = file() else { return };
        let Ok(json) = serde_json::to_vec_pretty(self) else { return };
        if let Some(folder) = file.parent() {
            let _ = std::fs::create_dir_all(folder);
        }
        // written beside it first: a crash never leaves half a file
        let fresh = file.with_extension("new");
        if std::fs::write(&fresh, json).is_ok() {
            let _ = std::fs::rename(&fresh, &file);
        }
    }
}
