//! The whole window without a screen: keys go in, a stand-in server says what arrived.

use std::io::{BufRead as _, BufReader, Read as _, Write as _};
use std::net::TcpListener;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use gpui_kit::component::Root;
use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{AnyWindowHandle, AppContext as _, Entity, TestAppContext};
use serde_json::{Value, json};

use super::{Base, Main};
use crate::config::Config;
use crate::store::{Event, Store};

#[derive(Default)]
struct Server {
    asked: Vec<(String, String, Value)>,
    deals: Vec<Value>,
    rev: i64,
    refuses: Option<&'static str>,
}

fn deal(id: i64, title: &str) -> Value {
    json!({"id": id, "watch": 1, "title": title, "text": "", "price": 50, "km": 3, "t": 1_000, "url": format!("https://www.kleinanzeigen.de/s-anzeige/x/{id}"),
        "fair": 100, "low": 60, "high": 140, "off": 0.5, "score": 80, "grade": "krass", "risk_level": "low", "status": "new", "news": true,
        "offers": [{"kind": "sofort", "price": 50, "text": "Ich nehme es.", "recommended": true}, {"kind": "dreist", "price": 30, "text": "30?"}]})
}

fn serve() -> (String, Arc<Mutex<Server>>) {
    let server = Arc::new(Mutex::new(Server { deals: vec![deal(1, "Fernseher"), deal(2, "Monitor"), deal(3, "Fahrrad")], rev: 1, ..Server::default() }));
    let door = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = format!("http://{}", door.local_addr().unwrap());
    let shared = server.clone();
    std::thread::spawn(move || {
        for stream in door.incoming().flatten() {
            let mut stream = BufReader::new(stream);
            let mut line = String::new();
            stream.read_line(&mut line).unwrap();
            let mut length = 0;
            loop {
                let mut head = String::new();
                stream.read_line(&mut head).unwrap();
                if let Some(n) = head.to_lowercase().strip_prefix("content-length:") {
                    length = n.trim().parse().unwrap();
                }
                if head.trim().is_empty() {
                    break;
                }
            }
            let mut body = vec![0; length];
            stream.read_exact(&mut body).unwrap();
            let mut words = line.split(' ');
            let (method, path) = (words.next().unwrap().to_string(), words.next().unwrap().to_string());
            let mut s = shared.lock().unwrap();
            let (code, answer) = if method == "GET" {
                (200, s.get(&path))
            } else {
                s.asked.push((method, path.clone(), serde_json::from_slice(&body).unwrap_or(Value::Null)));
                match s.refuses {
                    Some(why) if path.ends_with("/send") => (409, json!({ "error": why })),
                    _ => (200, json!({"line": "Gesendet.", "id": 7})),
                }
            };
            drop(s);
            let answer = answer.to_string();
            let _ = write!(stream.get_mut(), "HTTP/1.1 {code} x\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{answer}", answer.len());
        }
    });
    (address, server)
}

impl Server {
    fn get(&self, path: &str) -> Value {
        match path {
            "/api/state" => json!({"now": 2_000, "rev": self.rev, "status": {"state": "ok", "line": "Alles läuft."}, "settings": {"plz": "10115", "ai": "mistral"},
                "ai": {"able": true, "who": "mistral", "eyes": [{"id": "mistral", "name": "Mistral 5 Flash", "ready": true, "missing": null}, {"id": "sonnet", "name": "Claude Sonnet 5.6", "ready": false, "missing": "Schlüssel fehlt"}], "line": null},
                "krass": 1, "watches": [{"id": 1, "name": "Fernseher", "query": "fernseher", "active": true, "hits": 3, "sweep": {"places": 4, "left": 3, "read": 1200}}]}),
            "/api/account" => json!({"able": true, "login": true, "window": false}),
            p if p.contains("watch=1&view=top") => json!({ "deals": [self.deals[1]] }),
            p if p.contains("view=top") => json!({ "deals": [] }),
            p if p.starts_with("/api/deals?") && p.contains("view=krass&order=best") => json!({ "deals": [self.deals[2]] }),
            p if p.starts_with("/api/deals?") => json!({ "deals": self.deals }),
            _ => json!({ "deal": self.deals[0] }),
        }
    }
}

struct Desk {
    store: Entity<Store>,
    main: Entity<Main>,
    window: AnyWindowHandle,
    server: Arc<Mutex<Server>>,
    news: Arc<Mutex<Vec<i64>>>,
}

fn start(cx: &mut TestAppContext) -> Desk {
    cx.executor().allow_parking();
    let (address, server) = serve();
    let news = Arc::new(Mutex::new(Vec::new()));
    let (store, main, window) = cx.update(|cx| {
        gpui_kit::init(cx);
        crate::look::dress(cx);
        let store = cx.new(|cx| Store::new(Config { server: address, ..Config::default() }, cx));
        let told = news.clone();
        cx.subscribe(&store, move |_, e: &Event, _| {
            if let Event::News(deals) = e {
                told.lock().unwrap().extend(deals.iter().map(|d| d.id));
            }
        })
        .detach();
        let mut main = None;
        let shared = store.clone();
        let window = cx
            .open_window(Default::default(), |window, cx| {
                let view = cx.new(|cx| Main::new(shared, None, window, cx));
                main = Some(view.clone());
                cx.new(|cx| Root::new(view, window, cx))
            })
            .unwrap();
        store.update(cx, |s, cx| s.look_at_account(cx));
        (store, main.unwrap(), window.into())
    });
    let d = Desk { store, main, window, server, news };
    d.settle(cx);
    d
}

impl Desk {
    fn settle(&self, cx: &mut TestAppContext) {
        cx.run_until_parked();
        cx.update_window(self.window, |_, window, cx| window.render_frame(cx)).unwrap();
        cx.run_until_parked();
    }
    fn press(&self, key: &str, cx: &mut TestAppContext) {
        cx.update_window(self.window, |_, window, cx| window.press(key, cx)).unwrap();
        self.settle(cx);
    }
    fn wait(&self, seconds: u64, cx: &mut TestAppContext) {
        for _ in 0..seconds {
            cx.executor().advance_clock(Duration::from_secs(1));
            self.settle(cx);
        }
    }
    fn asked(&self) -> Vec<(String, String, Value)> {
        std::mem::take(&mut self.server.lock().unwrap().asked)
    }
    fn selected(&self, cx: &TestAppContext) -> Option<i64> {
        self.main.read_with(cx, |m, _| m.selected)
    }
    fn send(&self, cx: &mut TestAppContext) {
        let main = self.main.clone();
        cx.update(|cx| {
            main.update(cx, |m, cx| {
                let d = m.current().unwrap().clone();
                let text = m.text(&d);
                m.store.update(cx, |s, cx| s.send(&d, text, cx));
            })
        });
        self.settle(cx);
    }
}

#[gpui_kit::test]
fn keys_walk_keep_and_hide(cx: &mut TestAppContext) {
    let d = start(cx);
    assert_eq!(d.selected(cx), Some(1), "the first one is open at once");
    d.press("j", cx);
    d.press("j", cx);
    d.press("j", cx);
    assert_eq!(d.selected(cx), Some(3), "the end of the list holds");
    d.press("k", cx);
    d.press("s", cx);
    assert_eq!(d.asked(), [("POST".into(), "/api/deals/2".into(), json!({"status": "saved"}))]);
    d.press("x", cx);
    assert_eq!(d.asked(), [("POST".into(), "/api/deals/2".into(), json!({"status": "hidden"}))]);
    assert_eq!(d.selected(cx), Some(3), "the next one takes its place");
}

#[gpui_kit::test]
fn letters_in_a_field_are_only_text(cx: &mut TestAppContext) {
    let d = start(cx);
    d.press("/", cx);
    cx.update_window(d.window, |_, window, cx| window.input("sxmon", cx)).unwrap();
    d.settle(cx);
    assert_eq!(d.main.read_with(cx, |m, cx| (m.filter.read(cx).value().to_string(), m.shown.len())), ("sxmon".into(), 0));
    d.press("escape", cx);
    assert_eq!(d.main.read_with(cx, |m, _| m.shown.len()), 3);
    assert_eq!(d.asked(), [], "nothing was kept or hidden while typing");
    // and the keys work again, also after a page with fields closed
    let main = d.main.clone();
    cx.update_window(d.window, |_, window, cx| main.update(cx, |m, cx| m.open_settings(window, cx))).unwrap();
    d.settle(cx);
    cx.update(|cx| main.update(cx, |m, cx| m.go(Base::All, cx)));
    d.settle(cx);
    d.press("j", cx);
    assert_eq!(d.selected(cx), Some(2));
}

#[gpui_kit::test]
fn the_very_best_have_a_view_of_their_own(cx: &mut TestAppContext) {
    let d = start(cx);
    let main = d.main.clone();
    cx.update(|cx| main.update(cx, |m, cx| m.go(Base::Krass, cx)));
    d.settle(cx);
    d.wait(1, cx);
    assert_eq!(d.main.read_with(cx, |m, _| (m.base, m.shown.len(), m.selected)), (Base::Krass, 1, Some(3)));
    cx.update(|cx| main.update(cx, |m, cx| m.go(Base::Watch(1), cx)));
    d.settle(cx);
    d.wait(1, cx);
    // the best one of this search stands above and not in the list again
    assert_eq!(d.main.read_with(cx, |m, _| (m.top.len(), m.shown.len(), m.selected)), (1, 2, Some(2)));
    d.press("j", cx);
    assert_eq!(d.selected(cx), Some(1), "from there on into the list");
    d.press("k", cx);
    assert_eq!(d.selected(cx), Some(2));
    d.press("x", cx);
    assert_eq!(d.main.read_with(cx, |m, _| m.top.len()), 0);
}

#[gpui_kit::test]
fn who_looks_is_chosen_with_one_press(cx: &mut TestAppContext) {
    let d = start(cx);
    let (main, store) = (d.main.clone(), d.store.clone());
    cx.update_window(d.window, |_, window, cx| main.update(cx, |m, cx| m.open_settings(window, cx))).unwrap();
    d.settle(cx);
    assert_eq!(store.read_with(cx, |s, _| s.state.as_ref().map(|s| (s.settings.ai.clone(), s.ai.eyes.len()))), Some(("mistral".into(), 2)));
    let form = cx.update_window(d.window, |_, window, cx| cx.new(|cx| crate::form::Settings::new(store, window, cx))).unwrap();
    cx.update(|cx| form.update(cx, |s, cx| s.look_with("haiku", cx)));
    d.settle(cx);
    assert_eq!(d.asked(), [("PUT".to_string(), "/api/settings".to_string(), json!({"ai": "haiku"}))]);
}

#[gpui_kit::test]
fn a_message_can_be_taken_back(cx: &mut TestAppContext) {
    let d = start(cx);
    d.send(cx);
    d.wait(3, cx);
    let store = d.store.clone();
    cx.update(|cx| store.update(cx, |s, cx| s.take_back(1, cx)));
    d.wait(8, cx);
    assert_eq!(d.asked(), []);
}

#[gpui_kit::test]
fn a_message_leaves_once(cx: &mut TestAppContext) {
    let d = start(cx);
    d.main.update(cx, |m, cx| {
        m.offers.insert(1, "dreist".into());
        cx.notify();
    });
    d.settle(cx);
    assert_eq!(d.main.read_with(cx, |m, cx| m.message.read(cx).value().to_string()), "30?");
    d.send(cx);
    d.send(cx);
    d.wait(12, cx);
    assert_eq!(d.asked(), [("POST".into(), "/api/deals/1/send".into(), json!({"text": "30?", "again": false}))]);
    d.server.lock().unwrap().refuses = Some("Schon geschrieben.");
    d.send(cx);
    d.wait(6, cx);
    assert_eq!(d.store.read_with(cx, |s, _| s.failed.get(&1).cloned()).as_deref(), Some("Schon geschrieben."));
}

#[gpui_kit::test]
fn only_what_is_new_is_told(cx: &mut TestAppContext) {
    let d = start(cx);
    assert!(d.news.lock().unwrap().is_empty(), "what was there before is no news");
    {
        let mut s = d.server.lock().unwrap();
        s.deals.insert(0, deal(4, "Kamera"));
        let mut dull = deal(5, "Kabel");
        dull["news"] = json!(false);
        s.deals.insert(0, dull);
        s.rev = 2;
    }
    d.wait(45, cx);
    assert_eq!(*d.news.lock().unwrap(), [4]);
}

#[gpui_kit::test]
fn a_new_search(cx: &mut TestAppContext) {
    let d = start(cx);
    d.press("n", cx);
    cx.update_window(d.window, |_, window, cx| window.input("oled 55", cx)).unwrap();
    d.press("enter", cx);
    let asked = d.asked();
    assert_eq!((asked[0].0.as_str(), asked[0].1.as_str(), &asked[0].2["query"], &asked[0].2["level"]), ("POST", "/api/watches", &json!("oled 55"), &json!("gut")));
    assert_eq!(d.main.read_with(cx, |m, _| (m.base, m.search.is_none())), (Base::Watch(7), true));
}
