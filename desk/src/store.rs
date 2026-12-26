//! What is known, for every window: asked for in the background, kept while no window is open.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::time::Duration;

use gpui_kit::*;
use serde_json::{Value, json};

use crate::api::{Account, Api, Deal, State, Watch};
use crate::config::Config;

pub enum Event {
    /// A deal or a search changed: lists are old.
    Changed,
    /// Good ones that turned up just now.
    News(Vec<Deal>),
    /// Something to tell in the window, with a status to go back to.
    Say(String, Option<(i64, String)>),
    /// This deal is different now.
    Deal(Box<Deal>),
}

/// A message that is about to leave, or is on its way.
pub struct Sending {
    pub left: u32,
    text: String,
}

enum Pic {
    Coming,
    None,
    Here(Arc<Image>),
}

/// Seconds to take a message back: "Ich nehme es" is a promise.
const HOLD: u32 = 5;
const PICTURES: usize = 260;

pub struct Store {
    pub api: Arc<Api>,
    pub config: Config,
    pub state: Option<State>,
    /// Why there is no answer.
    pub away: Option<String>,
    pub account: Option<Account>,
    pub sending: HashMap<i64, Sending>,
    pub failed: HashMap<i64, String>,
    /// A window is open: ask more often.
    pub watched: bool,
    skew: i64,
    /// What was there before, or was shown: not news again.
    told: Option<HashSet<(i64, Option<i64>)>>,
    pictures: HashMap<String, (Pic, u64)>,
    turn: u64,
    asking: bool,
}

impl EventEmitter<Event> for Store {}

pub fn clock() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64)
}

impl Store {
    pub fn new(config: Config, cx: &mut Context<Self>) -> Store {
        cx.spawn(async move |this, cx| {
            loop {
                let Ok(open) = this.update(cx, |s, cx| {
                    s.ask(cx);
                    s.watched
                }) else {
                    break;
                };
                // with a window every 5 s, in the tray every 20 s; opening a window asks at once
                cx.background_executor().timer(Duration::from_secs(if open { 5 } else { 20 })).await;
            }
        })
        .detach();
        Store {
            api: Arc::new(Api::new(&config.server)),
            config,
            state: None,
            away: None,
            account: None,
            sending: HashMap::new(),
            failed: HashMap::new(),
            watched: false,
            skew: 0,
            told: None,
            pictures: HashMap::new(),
            turn: 0,
            asking: false,
        }
    }

    pub fn now(&self) -> i64 {
        clock() + self.skew
    }

    /// Does somebody take a second look at the ads?
    pub fn judged(&self) -> bool {
        self.state.as_ref().is_some_and(|s| s.ai.able && !matches!(s.settings.ai.as_str(), "" | "off") && s.ai.eyes.iter().any(|e| e.ready))
    }

    pub fn watch(&self, id: i64) -> Option<&Watch> {
        self.state.as_ref()?.watches.iter().find(|w| w.id == id)
    }

    /// Looks at the server once; tells what changed.
    pub fn ask(&mut self, cx: &mut Context<Self>) {
        if self.asking {
            return;
        }
        self.asking = true;
        let api = self.api.clone();
        let rev = self.state.as_ref().map(|s| s.rev);
        let unsure = self.told.is_none();
        cx.spawn(async move |this, cx| {
            let from = api.clone();
            let answer = cx
                .background_spawn(async move {
                    let state = api.state()?;
                    // the good ones only when something is new
                    let news = if unsure || rev != Some(state.rev) { api.deals(None, "deals", false).ok() } else { None };
                    Ok::<_, String>((state, news))
                })
                .await;
            let _ = this.update(cx, |s, cx| {
                s.asking = false;
                // the address was changed meanwhile
                if !Arc::ptr_eq(&from, &s.api) {
                    return s.ask(cx);
                }
                s.took(answer, cx);
            });
        })
        .detach();
    }

    fn took(&mut self, answer: Result<(State, Option<Vec<Deal>>), String>, cx: &mut Context<Self>) {
        match answer {
            Ok((state, news)) => {
                let changed = self.away.take().is_some() || self.state.as_ref().is_none_or(|s| s.rev != state.rev);
                self.skew = state.now - clock();
                self.state = Some(state);
                if let Some(deals) = news {
                    let fresh = self.fresh(deals);
                    if !fresh.is_empty() {
                        cx.emit(Event::News(fresh));
                    }
                }
                if changed {
                    cx.emit(Event::Changed);
                }
            }
            Err(e) => self.away = Some(e),
        }
        cx.notify();
    }

    /// The ones worth telling that were not there before. The first look only learns what is there.
    fn fresh(&mut self, deals: Vec<Deal>) -> Vec<Deal> {
        let first = self.told.is_none();
        let told = self.told.get_or_insert_default();
        deals.into_iter().filter(|d| d.news && !d.gone && d.status == "new" && told.insert((d.id, d.price)) && !first).collect()
    }

    pub fn server(&mut self, address: &str, cx: &mut Context<Self>) {
        self.config.server = address.trim().to_string();
        self.config.save();
        self.api = Arc::new(Api::new(&self.config.server));
        (self.state, self.away, self.account, self.told) = (None, None, None, None);
        self.pictures.clear();
        self.ask(cx);
        self.look_at_account(cx);
        cx.notify();
    }

    /// Asks for something and hands the answer on, on the thread of the windows.
    pub fn call(
        &self,
        method: &'static str,
        path: String,
        body: Option<Value>,
        wait: u64,
        cx: &mut Context<Self>,
        then: impl FnOnce(&mut Self, Result<Value, String>, &mut Context<Self>) + 'static,
    ) {
        let api = self.api.clone();
        cx.spawn(async move |this, cx| {
            let answer = cx.background_spawn(async move { api.call(method, &path, body, wait) }).await;
            let _ = this.update(cx, |s, cx| then(s, answer, cx));
        })
        .detach();
    }

    pub fn say(&self, text: impl Into<String>, cx: &mut Context<Self>) {
        cx.emit(Event::Say(text.into(), None));
    }

    pub fn set_status(&mut self, d: &Deal, status: &str, quiet: bool, cx: &mut Context<Self>) {
        let (id, before, status) = (d.id, d.status.clone(), status.to_string());
        self.call("POST", format!("/api/deals/{id}"), Some(json!({ "status": status })), 20, cx, move |s, answer, cx| {
            match answer {
                Ok(_) if quiet => {}
                Ok(_) => {
                    let line = match status.as_str() {
                        "saved" => "Gemerkt",
                        "hidden" => "Ausgeblendet",
                        _ => "Nicht mehr gemerkt",
                    };
                    cx.emit(Event::Say(line.into(), Some((id, before))));
                }
                Err(e) => {
                    s.say(e, cx);
                    cx.emit(Event::Changed);
                }
            }
            s.ask(cx);
        });
    }

    pub fn look_at_account(&self, cx: &mut Context<Self>) {
        let api = self.api.clone();
        cx.spawn(async move |this, cx| {
            if let Ok(a) = cx.background_spawn(async move { api.account() }).await {
                let _ = this.update(cx, |s, cx| {
                    if s.account.as_ref() != Some(&a) {
                        s.account = Some(a);
                        cx.notify();
                    }
                });
            }
        })
        .detach();
    }

    /// One press sends, after a few seconds to take it back.
    pub fn send(&mut self, d: &Deal, text: String, cx: &mut Context<Self>) {
        if self.sending.contains_key(&d.id) {
            return;
        }
        self.failed.remove(&d.id);
        self.sending.insert(d.id, Sending { left: HOLD, text });
        cx.notify();
        let (id, again) = (d.id, d.sent.is_some());
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(Duration::from_secs(1)).await;
                let go = this.update(cx, |s, cx| {
                    cx.notify();
                    let job = s.sending.get_mut(&id)?;
                    job.left = job.left.saturating_sub(1);
                    Some((job.left == 0).then(|| job.text.clone()))
                });
                match go {
                    Ok(Some(None)) => {}
                    Ok(Some(Some(text))) => {
                        let _ = this.update(cx, |s, cx| s.send_now(id, text, again, cx));
                        break;
                    }
                    // taken back, or the program ended
                    _ => break,
                }
            }
        })
        .detach();
    }

    pub fn take_back(&mut self, id: i64, cx: &mut Context<Self>) {
        if self.sending.get(&id).is_some_and(|j| j.left > 0) {
            self.sending.remove(&id);
            self.say("Nichts gesendet", cx);
            cx.notify();
        }
    }

    fn send_now(&mut self, id: i64, text: String, again: bool, cx: &mut Context<Self>) {
        let body = json!({ "text": text, "again": again });
        self.call("POST", format!("/api/deals/{id}/send"), Some(body), 120, cx, move |s, answer, cx| {
            s.sending.remove(&id);
            match answer {
                Ok(v) => s.say(v["line"].as_str().unwrap_or("Gesendet").to_string(), cx),
                Err(e) if e == crate::api::AWAY => {
                    // it may have left all the same: never invite to send twice
                    s.failed.insert(id, "Keine Antwort vom Server. Schau erst in deine Nachrichten, bevor du noch einmal sendest.".into());
                }
                Err(e) => {
                    s.failed.insert(id, e);
                }
            }
            s.reload(id, cx);
            s.look_at_account(cx);
            cx.notify();
        });
    }

    pub fn reload(&self, id: i64, cx: &mut Context<Self>) {
        let api = self.api.clone();
        cx.spawn(async move |this, cx| {
            if let Ok(d) = cx.background_spawn(async move { api.deal(id) }).await {
                let _ = this.update(cx, |_, cx| cx.emit(Event::Deal(Box::new(d))));
            }
        })
        .detach();
    }

    /// The picture if it is here; otherwise it is fetched and everyone is told.
    pub fn picture(&mut self, url: Option<String>, cx: &mut Context<Self>) -> Option<Arc<Image>> {
        let url = url?;
        self.turn += 1;
        let turn = self.turn;
        if let Some((pic, used)) = self.pictures.get_mut(&url) {
            *used = turn;
            return match pic {
                Pic::Here(i) => Some(i.clone()),
                _ => None,
            };
        }
        self.pictures.insert(url.clone(), (Pic::Coming, turn));
        let api = self.api.clone();
        cx.spawn(async move |this, cx| {
            let from = url.clone();
            let bytes = cx.background_spawn(async move { api.picture(&from) }).await;
            let _ = this.update(cx, |s, cx| {
                let pic = match bytes.and_then(|b| Some((kind(&b)?, b))) {
                    Some((kind, bytes)) => Pic::Here(Arc::new(Image::from_bytes(kind, bytes))),
                    None => Pic::None,
                };
                s.pictures.insert(url, (pic, s.turn));
                s.forget(cx);
                cx.notify();
            });
        })
        .detach();
        None
    }

    /// Only the pictures looked at last stay in memory.
    fn forget(&mut self, cx: &mut Context<Self>) {
        if self.pictures.len() <= PICTURES {
            return;
        }
        let mut old: Vec<(u64, String)> = self.pictures.iter().map(|(url, (_, used))| (*used, url.clone())).collect();
        old.sort_unstable();
        for (_, url) in old.into_iter().take(PICTURES / 4) {
            if let Some((Pic::Here(image), _)) = self.pictures.remove(&url) {
                image.remove_asset(cx);
            }
        }
    }
}

fn kind(bytes: &[u8]) -> Option<ImageFormat> {
    match bytes {
        [0xff, 0xd8, ..] => Some(ImageFormat::Jpeg),
        [0x89, b'P', b'N', b'G', ..] => Some(ImageFormat::Png),
        [b'R', b'I', b'F', b'F', _, _, _, _, b'W', b'E', b'B', b'P', ..] => Some(ImageFormat::Webp),
        [b'G', b'I', b'F', ..] => Some(ImageFormat::Gif),
        _ => None,
    }
}
