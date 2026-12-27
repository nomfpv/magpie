//! A search to write or change, and the settings.

use std::time::Duration;

use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::switch::Switch;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use serde_json::{Value, json};

use crate::api::{Bin, Category, Market, Watch};
use crate::look::*;
use crate::store::Store;
use crate::{say, view, win};

pub enum Done {
    Saved(i64),
    Deleted,
    Closed,
}

pub struct Search {
    store: Entity<Store>,
    editing: Option<Watch>,
    query: Entity<InputState>,
    name: Entity<InputState>,
    must: Entity<InputState>,
    not: Entity<InputState>,
    wish: Entity<InputState>,
    least: Entity<InputState>,
    most: Entity<InputState>,
    year: Entity<InputState>,
    radius: Entity<InputState>,
    everywhere: bool,
    shipping: bool,
    defects: bool,
    commercial: bool,
    active: bool,
    level: String,
    category: Option<i64>,
    market: Option<Market>,
    looking: bool,
    asked: String,
    turn: u64,
    error: Option<String>,
    busy: bool,
    sure: bool,
}

impl EventEmitter<Done> for Search {}

fn field(hint: &'static str, value: String, window: &mut Window, cx: &mut Context<impl Sized + 'static>) -> Entity<InputState> {
    cx.new(|cx| InputState::new(window, cx).placeholder(hint).default_value(value))
}

fn number(n: Option<i64>) -> String {
    n.map(|n| n.to_string()).unwrap_or_default()
}

fn labelled(label: &'static str, input: &Entity<InputState>) -> Div {
    div().flex_1().min_w(px(120.)).flex().flex_col().gap(px(6.)).child(small(label)).child(Input::new(input).h(px(33.)))
}

impl Search {
    pub fn new(store: Entity<Store>, watch: Option<Watch>, window: &mut Window, cx: &mut Context<Self>) -> Search {
        let w = watch.clone().unwrap_or(Watch { shipping: true, commercial: true, active: true, level: "gut".into(), ..Watch::default() });
        let radius = match &watch {
            Some(w) => w.radius_km,
            None => store.read(cx).state.as_ref().and_then(|s| s.settings.radius_km),
        };
        let query = field("Was suchst du? Zum Beispiel oled 55", w.query.clone(), window, cx);
        query.update(cx, |q, cx| q.focus(window, cx));
        cx.subscribe(&query, |f, _, e: &InputEvent, cx| match e {
            InputEvent::Change => f.look(cx),
            InputEvent::PressEnter { .. } => f.save(cx),
            _ => {}
        })
        .detach();
        Search {
            query,
            name: field("wie die Suche heißen soll", w.name.clone(), window, cx),
            must: field("oled, 4k", w.must.join(", "), window, cx),
            not: field("defekt, bastler", w.not.join(", "), window, cx),
            wish: field("tiefer Einstieg, für 1,80 m, kein Mountainbike", w.wish.clone(), window, cx),
            least: field("egal", number(w.price_min), window, cx),
            most: field("egal", number(w.price_max), window, cx),
            year: field("egal", number(w.year_min), window, cx),
            radius: field("50", number(radius), window, cx),
            everywhere: radius.is_none(),
            shipping: w.shipping,
            defects: w.defects,
            commercial: w.commercial,
            active: w.active,
            level: if w.level == "alles" { "alles" } else { "gut" }.into(),
            category: w.category.as_ref().map(|c| c.id),
            market: watch.as_ref().and_then(|w| w.market.clone()).map(|m| Market { categories: w.categories.clone(), ..m }),
            looking: false,
            asked: w.query.trim().to_string(),
            turn: 0,
            error: None,
            busy: false,
            sure: false,
            editing: watch,
            store,
        }
    }

    /// Shows the market for what is typed, once the typing stops: every look is a request to the site.
    fn look(&mut self, cx: &mut Context<Self>) {
        self.turn += 1;
        let turn = self.turn;
        let query = self.query.read(cx).value().trim().to_string();
        if query.chars().count() < 3 || query == self.asked {
            return;
        }
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(Duration::from_millis(900)).await;
            let api = this.update(cx, |f, cx| {
                (f.turn == turn).then(|| {
                    (f.asked, f.looking, f.category) = (query.clone(), true, None);
                    cx.notify();
                    f.store.read(cx).api.clone()
                })
            });
            let Ok(Some(api)) = api else { return };
            let body = json!({ "query": query });
            let answer = cx.background_spawn(async move { api.call("POST", "/api/preview", Some(body), 45) }).await;
            let _ = this.update(cx, |f, cx| {
                if f.asked != query {
                    return;
                }
                f.looking = false;
                match answer {
                    Ok(v) => {
                        let mut m: Market = serde_json::from_value(v).unwrap_or_default();
                        m.hist = bins(&m);
                        (f.market, f.error) = (Some(m), None);
                    }
                    Err(e) => {
                        f.asked.clear();
                        (f.market, f.error) = (None, Some(format!("{e} Du kannst die Suche trotzdem starten.")));
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn body(&self, cx: &App) -> Result<Value, String> {
        let text = |i: &Entity<InputState>| i.read(cx).value().trim().to_string();
        let whole = |i: &Entity<InputState>, name: &str| say::number(&text(i)).map_err(|_| format!("{name} ist keine Zahl."));
        let query = text(&self.query);
        if query.is_empty() {
            return Err("Gib ein, wonach du suchst.".into());
        }
        let (least, most) = (whole(&self.least, "Der Preis ab")?, whole(&self.most, "Der Preis bis")?);
        if let (Some(a), Some(b)) = (least, most)
            && a > b
        {
            return Err("Der Preis ab ist höher als der Preis bis.".into());
        }
        let mut body = json!({
            "query": query, "must": say::words(&text(&self.must)), "not": say::words(&text(&self.not)),
            "price_min": least, "price_max": most, "year_min": whole(&self.year, "Das Baujahr")?,
            "radius_km": if self.everywhere { None } else { whole(&self.radius, "Der Umkreis")? },
            "shipping": self.shipping, "defects": self.defects, "commercial": self.commercial,
            "level": self.level, "category": self.category, "wish": text(&self.wish),
        });
        let name = text(&self.name);
        if !name.is_empty() {
            body["name"] = json!(name);
        }
        if self.editing.is_some() {
            body["active"] = json!(self.active);
        }
        Ok(body)
    }

    fn save(&mut self, cx: &mut Context<Self>) {
        if self.busy {
            return;
        }
        let body = match self.body(cx) {
            Ok(b) => b,
            Err(e) => {
                self.error = Some(e);
                return cx.notify();
            }
        };
        let old = self.editing.as_ref().map(|w| w.id);
        let (method, path) = old.map_or(("POST", "/api/watches".to_string()), |id| ("PUT", format!("/api/watches/{id}")));
        self.ask(method, path, Some(body), cx, move |_, v, cx| {
            if let Some(id) = v["id"].as_i64().or(old) {
                cx.emit(Done::Saved(id));
            }
        });
    }

    fn delete(&mut self, cx: &mut Context<Self>) {
        if let Some(w) = &self.editing {
            let path = format!("/api/watches/{}", w.id);
            self.ask("DELETE", path, None, cx, |_, _, cx| cx.emit(Done::Deleted));
        }
    }

    fn ask(&mut self, method: &'static str, path: String, body: Option<Value>, cx: &mut Context<Self>, then: impl FnOnce(&mut Self, Value, &mut Context<Self>) + 'static) {
        self.busy = true;
        cx.notify();
        let api = self.store.read(cx).api.clone();
        cx.spawn(async move |this, cx| {
            let answer = cx.background_spawn(async move { api.call(method, &path, body, 30) }).await;
            let _ = this.update(cx, |f, cx| {
                f.busy = false;
                match answer {
                    Ok(v) => {
                        f.store.update(cx, |s, cx| s.ask(cx));
                        then(f, v, cx);
                    }
                    Err(e) => f.error = Some(e),
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn switch(&self, id: &'static str, label: &'static str, on: bool, set: fn(&mut Self, bool), cx: &mut Context<Self>) -> Div {
        toggle(id, label, on, cx.listener(move |f, on: &bool, _, cx| {
            set(f, *on);
            cx.notify();
        }))
    }

    fn preview(&self, cx: &mut Context<Self>) -> Div {
        let note = |text: &'static str| div().text_color(c(DIM)).child(text);
        if self.looking {
            return note("Schaue auf den Markt …");
        }
        let Some(m) = &self.market else { return note("Ein paar Worte reichen. Enter startet die Suche.") };
        let Some(median) = m.median else { return note("Noch keine Vergleichspreise. magpie lernt sie beim Suchen.") };
        let chosen = self.category;
        let categories = std::iter::once(Category { id: 0, name: "Automatisch".into(), n: None }).chain(m.categories.iter().cloned());
        div()
            .flex()
            .flex_col()
            .gap(px(12.))
            .child(
                div()
                    .flex()
                    .items_end()
                    .gap(px(24.))
                    .child(
                        div()
                            .flex_none()
                            .child(mono().text_size(px(24.)).font_weight(FontWeight::MEDIUM).child(say::eur(median)))
                            .child(small(match (m.low, m.high) {
                                (Some(a), Some(b)) => format!("üblich {} bis {}", say::eur(a), say::eur(b)),
                                _ => "Marktpreis".into(),
                            }))
                            .child(small(m.total.map_or(format!("aus {} Anzeigen", say::count(m.n)), |t| format!("{} Anzeigen online", say::count(t))))),
                    )
                    .when(!m.hist.is_empty(), |b| b.child(view::histogram(m).flex_1())),
            )
            .when(!m.categories.is_empty(), |b| {
                b.child(div().flex().flex_wrap().gap(px(6.)).children(categories.map(|k| {
                    let id = (k.id != 0).then_some(k.id);
                    choice(("category", k.id as u64), chosen == id)
                        .border_color(c(LINE_2))
                        .child(k.name)
                        .when_some(k.n, |b, n| b.child(small(say::count(n))))
                        .on_click(cx.listener(move |f, _, _, cx| {
                            f.category = id;
                            cx.notify();
                        }))
                })))
            })
            .children(m.samples.iter().take(3).map(|s| {
                div().flex().gap(px(12.)).text_size(px(13.)).text_color(c(SOFT)).child(div().flex_1().min_w_0().truncate().child(s.title.clone())).child(mono().child(s.price.map(say::eur).unwrap_or_default()))
            }))
    }
}

/// The preview brings prices but no bars.
fn bins(m: &Market) -> Vec<Bin> {
    let prices: Vec<i64> = m.samples.iter().filter_map(|s| s.price).collect();
    if !m.hist.is_empty() || prices.len() < 4 {
        return m.hist.clone();
    }
    let (low, high) = (prices.iter().copied().min().unwrap_or(0), prices.iter().copied().max().unwrap_or(0));
    let step = ((high - low) as f32 / 12.).max(1.);
    let mut out: Vec<Bin> = (0..12).map(|i| Bin { from: low + (i as f32 * step) as i64, to: low + ((i + 1) as f32 * step) as i64, n: 0 }).collect();
    for p in prices {
        out[(((p - low) as f32 / step) as usize).min(11)].n += 1;
    }
    out
}

fn toggle(id: &'static str, label: &'static str, on: bool, change: impl Fn(&bool, &mut Window, &mut App) + 'static) -> Div {
    div().flex().items_center().justify_between().gap(px(16.)).min_h(px(32.)).child(div().text_color(c(SOFT)).child(label)).child(Switch::new(id).checked(on).color(c(PETROL)).on_click(change))
}

fn page(id: &'static str, title: &'static str, parts: Vec<AnyElement>) -> impl IntoElement {
    div()
        .id(id)
        .size_full()
        .overflow_y_scroll()
        .child(div().w_full().max_w(px(640.)).mx_auto().flex().flex_col().gap(px(20.)).px(px(24.)).py(px(22.)).child(div().text_size(px(21.)).font_weight(FontWeight::SEMIBOLD).child(title)).children(parts))
}

impl Render for Search {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let level = self.level.clone();
        let editing = self.editing.is_some();
        let parts = vec![
            Input::new(&self.query).h(px(40.)).text_size(px(16.)).into_any_element(),
            div().p(px(16.)).rounded(px(8.)).bg(c(PANEL)).border_1().border_color(c(LINE)).child(self.preview(cx)).into_any_element(),
            div()
                .flex()
                .flex_col()
                .gap(px(8.))
                .child(small("Wann melden?"))
                .child(choices().w_full().children([("gut", "Nur bei den Besten"), ("alles", "Alles Passende")].map(|(id, name)| {
                    choice(id, level == id).flex_1().h(px(31.)).child(name).on_click(cx.listener(move |f, _, _, cx| {
                        f.level = id.into();
                        cx.notify();
                    }))
                })))
                .into_any_element(),
            div().flex().flex_wrap().gap(px(12.)).child(labelled("Preis ab", &self.least)).child(labelled("Preis bis", &self.most)).child(labelled("Baujahr ab", &self.year)).when(!self.everywhere, |b| b.child(labelled("Umkreis in km", &self.radius))).into_any_element(),
            div().flex().flex_wrap().gap(px(12.)).child(labelled("Muss vorkommen, mit Komma getrennt", &self.must)).child(labelled("Darf nicht vorkommen", &self.not)).into_any_element(),
            labelled("Was dir wichtig ist, die KI liest es mit", &self.wish).into_any_element(),
            labelled("Name", &self.name).into_any_element(),
            div()
                .flex()
                .flex_col()
                .gap(px(4.))
                .child(self.switch("everywhere", "Ganz Deutschland", self.everywhere, |f, on| f.everywhere = on, cx))
                .child(self.switch("shipping", "Weiter weg, wenn Versand möglich ist", self.shipping, |f, on| f.shipping = on, cx))
                .child(self.switch("commercial", "Auch Händler", self.commercial, |f, on| f.commercial = on, cx))
                .child(self.switch("defects", "Auch Defektes", self.defects, |f, on| f.defects = on, cx))
                .when(editing, |b| b.child(self.switch("active", "Suche läuft", self.active, |f, on| f.active = on, cx)))
                .into_any_element(),
            div().when_some(self.error.clone(), |b, e| b.text_color(c(RED)).child(e)).into_any_element(),
            div()
                .flex()
                .gap(px(8.))
                .child(button("save", Kind::Main, None, if self.busy { "Moment …" } else if editing { "Speichern" } else { "Suche starten" }).on_click(cx.listener(|f, _, _, cx| f.save(cx))))
                .child(button("cancel", Kind::Quiet, None, "Abbrechen").on_click(cx.listener(|_, _, _, cx| cx.emit(Done::Closed))))
                .child(div().flex_1())
                .when(editing && !self.sure, |b| {
                    b.child(button("delete", Kind::Quiet, Some("trash-2"), "Löschen").on_click(cx.listener(|f, _, _, cx| {
                        f.sure = true;
                        cx.notify();
                    })))
                })
                .when(editing && self.sure, |b| b.child(button("really", Kind::Danger, Some("trash-2"), "Wirklich löschen").on_click(cx.listener(|f, _, _, cx| f.delete(cx)))))
                .into_any_element(),
        ];
        page("search", if editing { "Suche bearbeiten" } else { "Neue Suche" }, parts)
    }
}

pub struct Settings {
    store: Entity<Store>,
    server: Entity<InputState>,
    plz: Entity<InputState>,
    radius: Entity<InputState>,
    name: Entity<InputState>,
    pickup: Entity<InputState>,
    from: Entity<InputState>,
    to: Entity<InputState>,
    push: bool,
    quiet: bool,
    startup: bool,
    line: Option<(String, bool)>,
    account_line: Option<String>,
    known: bool,
}

impl Settings {
    pub fn new(store: Entity<Store>, window: &mut Window, cx: &mut Context<Self>) -> Settings {
        cx.observe(&store, |_, _, cx| cx.notify()).detach();
        store.update(cx, |s, cx| s.look_at_account(cx));
        // while the login window is open somewhere, its end is worth knowing
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(Duration::from_secs(3)).await;
                let there = this.update(cx, |s, cx| {
                    s.store.update(cx, |s, cx| {
                        if s.account.as_ref().is_some_and(|a| a.window) {
                            s.look_at_account(cx);
                        }
                    })
                });
                if there.is_err() {
                    break;
                }
            }
        })
        .detach();
        let s = store.read(cx);
        let (address, known) = (s.config.server.clone(), s.state.is_some());
        let k = s.state.as_ref().map(|s| s.settings.clone()).unwrap_or_default();
        Settings {
            server: field("192.168.x.x:3131", address, window, cx),
            plz: field("10115", k.plz, window, cx),
            radius: field("50", number(k.radius_km), window, cx),
            name: field("steht unter deinen Nachrichten", k.name, window, cx),
            pickup: field("heute oder morgen", k.pickup, window, cx),
            from: field("23", k.quiet.map_or(23, |q| q.from).to_string(), window, cx),
            to: field("7", k.quiet.map_or(7, |q| q.to).to_string(), window, cx),
            push: k.push,
            quiet: k.quiet.is_some(),
            startup: win::starts_with_windows(),
            line: None,
            account_line: None,
            known,
            store,
        }
    }

    /// Holds at once, without the button: there is nothing to get wrong.
    pub fn look_with(&mut self, who: &str, cx: &mut Context<Self>) {
        self.ask("PUT", "/api/settings", json!({ "ai": who }), 20, cx, |s, answer, cx| {
            s.line = answer.err().map(|e| (e, false));
            s.store.update(cx, |s, cx| s.ask(cx));
        });
    }

    fn save(&mut self, cx: &mut Context<Self>) {
        let text = |i: &Entity<InputState>| i.read(cx).value().trim().to_string();
        let plz = text(&self.plz);
        if !plz.is_empty() && (plz.len() != 5 || !plz.bytes().all(|b| b.is_ascii_digit())) {
            self.line = Some(("Die PLZ hat fünf Ziffern.".into(), false));
            return cx.notify();
        }
        let hour = |i: &Entity<InputState>| say::number(&text(i)).ok().flatten().filter(|h| *h < 24);
        let (Ok(radius), Some(from), Some(to)) = (say::number(&text(&self.radius)), hour(&self.from), hour(&self.to)) else {
            self.line = Some(("Eine der Zahlen stimmt nicht.".into(), false));
            return cx.notify();
        };
        let body = json!({
            "plz": plz, "radius_km": radius, "name": text(&self.name), "pickup": text(&self.pickup), "push": self.push,
            "quiet": self.quiet.then(|| json!({ "from": from, "to": to })),
        });
        self.ask("PUT", "/api/settings", body, 20, cx, |s, answer, cx| {
            s.line = Some(answer.map_or_else(|e| (e, false), |_| ("Gespeichert".into(), true)));
            s.store.update(cx, |s, cx| s.ask(cx));
        });
    }

    fn ask(&self, method: &'static str, path: &'static str, body: Value, wait: u64, cx: &mut Context<Self>, then: impl FnOnce(&mut Self, Result<Value, String>, &mut Context<Self>) + 'static) {
        let api = self.store.read(cx).api.clone();
        cx.spawn(async move |this, cx| {
            let answer = cx.background_spawn(async move { api.call(method, path, Some(body), wait) }).await;
            let _ = this.update(cx, |s, cx| {
                then(s, answer, cx);
                cx.notify();
            });
        })
        .detach();
    }

    fn login(&mut self, cx: &mut Context<Self>) {
        self.account_line = Some("Der Browser auf dem Server startet …".into());
        self.ask("POST", "/api/account/login", json!({}), 90, cx, |s, answer, cx| {
            match answer {
                Ok(v) => {
                    let door = s.store.read(cx).api.door(v["secure"].as_bool().unwrap_or(true), v["port"].as_i64().unwrap_or(0), v["path"].as_str().unwrap_or("/"));
                    cx.open_url(&door);
                    s.account_line = None;
                }
                Err(e) => s.account_line = Some(e),
            }
            s.store.update(cx, |s, cx| s.look_at_account(cx));
        });
        cx.notify();
    }

    fn logout(&mut self, cx: &mut Context<Self>) {
        self.ask("POST", "/api/account/logout", json!({}), 60, cx, |s, answer, cx| {
            s.account_line = answer.err();
            s.store.update(cx, |s, cx| s.look_at_account(cx));
        });
    }
}

fn group(title: &'static str) -> Div {
    div().flex().flex_col().gap(px(12.)).p(px(16.)).rounded(px(8.)).bg(c(PANEL)).border_1().border_color(c(LINE)).child(heading(title))
}

impl Render for Settings {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let s = self.store.read(cx);
        let (popups, account, away) = (s.config.popups, s.account.clone().unwrap_or_default(), s.away.clone());
        let ai = self.store.read(cx).state.as_ref().map(|s| s.ai.clone());
        let who = self.store.read(cx).state.as_ref().map(|s| s.settings.ai.clone()).unwrap_or_default();
        let mut parts = vec![
            group("Dieser PC")
                .child(
                    div()
                        .flex()
                        .items_end()
                        .gap(px(8.))
                        .child(labelled("Adresse vom Server", &self.server))
                        .child(button("connect", Kind::Plain, None, "Verbinden").on_click(cx.listener(|s, _, _, cx| {
                            let address = s.server.read(cx).value().to_string();
                            s.store.update(cx, |s, cx| s.server(&address, cx));
                        }))),
                )
                .when_some(away, |b, e| b.child(div().text_color(c(RED)).child(e)))
                .child(toggle("popups", "Neue Deals als kleines Fenster zeigen", popups, cx.listener(|s, on: &bool, _, cx| {
                    s.store.update(cx, |s, cx| {
                        s.config.popups = *on;
                        s.config.save();
                        cx.notify();
                    })
                })))
                .child(toggle("startup", "Mit Windows starten, still im Tray", self.startup, cx.listener(|s, on: &bool, _, cx| {
                    win::start_with_windows(*on);
                    s.startup = win::starts_with_windows();
                    cx.notify();
                })))
                .into_any_element(),
        ];
        if self.known {
            parts.push(
                group("Wo und wie")
                    .child(div().flex().flex_wrap().gap(px(12.)).child(labelled("PLZ", &self.plz)).child(labelled("Umkreis in km", &self.radius)))
                    .child(div().flex().flex_wrap().gap(px(12.)).child(labelled("Dein Name", &self.name)).child(labelled("Abholen", &self.pickup)))
                    .child(toggle("push", "Aufs Handy melden", self.push, cx.listener(|s, on: &bool, _, cx| {
                        s.push = *on;
                        cx.notify();
                    })))
                    .child(toggle("quiet", "Nachts still", self.quiet, cx.listener(|s, on: &bool, _, cx| {
                        s.quiet = *on;
                        cx.notify();
                    })))
                    .when(self.quiet, |b| b.child(div().flex().gap(px(12.)).child(labelled("von, Uhr", &self.from)).child(labelled("bis, Uhr", &self.to))))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(10.))
                            .child(button("save", Kind::Main, None, "Speichern").on_click(cx.listener(|s, _, _, cx| s.save(cx))))
                            .child(button("test", Kind::Plain, Some("bell"), "Testmeldung ans Handy").on_click(cx.listener(|s, _, _, cx| {
                                s.line = Some(("Sende …".into(), true));
                                s.ask("POST", "/api/test", json!({}), 40, cx, |s, a, _| {
                                    s.line = Some(match a {
                                        Ok(v) => (v["line"].as_str().unwrap_or("Gesendet").to_string(), true),
                                        Err(e) => (e, false),
                                    })
                                });
                                cx.notify();
                            })))
                            .when_some(self.line.clone(), |b, (text, good)| b.child(div().flex_1().min_w_0().text_color(c(if good { SOFT } else { RED })).child(text))),
                    )
                    .into_any_element(),
            );
        }
        if let Some(ai) = ai.filter(|a| a.able) {
            let eyes = ai.eyes.iter().map(|e| (e.id.clone(), e.name.clone(), e.ready)).chain([("off".into(), "Niemand".into(), true)]);
            let missing: Vec<String> = ai.eyes.iter().filter_map(|e| Some(format!("{}: {}", e.name, e.missing.as_ref()?))).collect();
            let line = ai.line.clone().unwrap_or_else(|| {
                if missing.is_empty() && let Some(s) = &ai.scout {
                    return format!("{} sieht jede neue Anzeige an, die magpie nicht kennt (heute {} von höchstens {}). Nur was vielversprechend ist, kommt hierher: heute {} von höchstens {}.", s.name, s.today, s.per_day, ai.today, ai.per_day);
                }
                missing.join(" · ")
            });
            parts.push(
                group("Wer hat das letzte Wort?")
                    .child(choices().w_full().children(eyes.map(|(id, name, ready)| {
                        choice(SharedString::from(format!("ai-{id}")), who == id).flex_1().h(px(31.)).child(name).map(|b| {
                            if ready { b.on_click(cx.listener(move |s, _, _, cx| s.look_with(&id, cx))) } else { b.opacity(0.45).cursor_default() }
                        })
                    })))
                    .when(!line.is_empty(), |b| b.child(small(line)))
                    .into_any_element(),
            );
        }
        if account.able {
            let state = match (&self.account_line, account.login, account.window) {
                (Some(line), ..) => line.clone(),
                (_, true, _) => "Verbunden. „Angebot senden“ schreibt direkt aus deinem Konto.".into(),
                (_, _, true) => "Das Fenster ist offen. Log dich dort ein, dann geht es hier weiter.".into(),
                _ => "Noch nicht verbunden. Du loggst dich einmal selbst ein, magpie bekommt dein Passwort nicht.".into(),
            };
            parts.push(
                group("Kleinanzeigen-Konto")
                    .child(div().text_color(c(SOFT)).child(state))
                    .child(
                        div()
                            .flex()
                            .gap(px(8.))
                            .child(button("login", if account.login { Kind::Plain } else { Kind::Main }, None, if account.login { "Neu einloggen" } else { "Bei Kleinanzeigen einloggen" }).on_click(cx.listener(|s, _, _, cx| s.login(cx))))
                            .when(account.login, |b| b.child(button("logout", Kind::Quiet, None, "Abmelden").on_click(cx.listener(|s, _, _, cx| s.logout(cx))))),
                    )
                    .into_any_element(),
            );
        }
        parts.push(
            div()
                .flex()
                .items_center()
                .justify_between()
                .child(small(concat!("magpie ", env!("CARGO_PKG_VERSION"))))
                .child(button("quit", Kind::Quiet, Some("power"), "magpie beenden").on_click(|_, _, cx| cx.quit()))
                .into_any_element(),
        );
        page("settings", "Einstellungen", parts)
    }
}
