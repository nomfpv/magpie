//! magpie: watches kleinanzeigen.de and only calls when something shiny turns up.

mod book;
mod engine;
mod eye;
mod fit;
mod geo;
mod hand;
mod html;
mod offer;
mod push;
mod risk;
mod site;
mod state;
mod sweep;
mod web;
mod when;
mod words;
mod worth;

use std::sync::{Arc, Condvar, Mutex};

const HELP: &str = "magpie [--help | --version]

Opens a page on MAGPIE_LISTEN (default 127.0.0.1:3131).

  MAGPIE_LISTEN           address and port
  MAGPIE_DATA             folder for searches and ads (default ./data)
  MAGPIE_HOST             names the page may be opened under besides IP addresses, comma separated
  MAGPIE_PUSH_URL         where deals are sent to as JSON
  MAGPIE_PUSH_TOKEN_FILE  file with the token for it
  MAGPIE_PUSH_CERT        file with its certificate, if it signed that itself
  MAGPIE_HAND_URL         the sender next door, see the folder hand
  MAGPIE_HAND_TOKEN_FILE  file with the token for it
  MAGPIE_HAND_PORT        port of its login window (default 3133)
  MAGPIE_VIBE             Mistral's program vibe, for a second look at every deal
  MAGPIE_VIBE_KEY_FILE    file with the key for it
  MAGPIE_CLAUDE           Claude Code, for the same
  MAGPIE_CLAUDE_KEY_FILE  file with a token from `claude setup-token` or an API key
  MAGPIE_AI_PER_DAY       quick looks per day at most (default 800), a sixteenth for the thorough one";

fn start() -> Result<(), String> {
    let env = |k: &str, or: &str| std::env::var(k).unwrap_or_else(|_| or.into());
    let dir = env("MAGPIE_DATA", "data");
    let state = state::State::load(dir.clone().into()).map_err(|e| format!("{dir}: {e}"))?;
    let listen = env("MAGPIE_LISTEN", "127.0.0.1:3131");
    let server = Arc::new(tiny_http::Server::http(&listen).map_err(|e| format!("{listen}: {e}"))?);
    let app = Arc::new(engine::App { state: Mutex::new(state), wake: Condvar::new(), client: Mutex::new(site::Client::new()), push: push::Door::from_env()?, hand: hand::Hand::from_env()?, eye: eye::Eye::from_env()? });
    println!("magpie on http://{listen}, {}", if app.push.is_some() { "telling the phone" } else { "no phone set up" });
    // a preview or a message takes a while: the others keep answering meanwhile
    for _ in 0..4 {
        let (app, server) = (app.clone(), server.clone());
        std::thread::spawn(move || web::run(&app, &server));
    }
    let telling = app.clone();
    std::thread::spawn(move || push::run(&telling));
    let looking = app.clone();
    std::thread::spawn(move || eye::run(&looking));
    engine::run(&app);
    Ok(())
}

fn main() {
    match std::env::args().nth(1).as_deref() {
        None => {
            if let Err(e) = start() {
                eprintln!("{e}");
                std::process::exit(1);
            }
        }
        Some("--version") => println!("magpie {}", env!("CARGO_PKG_VERSION")),
        Some(_) => println!("{HELP}"),
    }
}
