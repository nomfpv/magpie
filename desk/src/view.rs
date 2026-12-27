//! The window: searches on the left, deals in the middle, one deal with its message on the right.

use std::collections::HashMap;

use gpui_kit::component::TitleBar;
use gpui_kit::component::input::{Input, InputEvent, InputState, Textarea, TextareaState};
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use serde_json::json;

use crate::api::{Deal, Market, Watch};
use crate::form::{self, Search, Settings};
use crate::look::*;
use crate::store::{Event, Store};
use crate::say;

const ROW: f32 = 88.;

#[derive(Clone, Copy, PartialEq, Debug)]
enum Base {
    All,
    Watch(i64),
    Saved,
}

pub struct Main {
    store: Entity<Store>,
    focus: FocusHandle,
    base: Base,
    scope: &'static str,
    deals: Option<Vec<Deal>>,
    /// The three best of what is chosen on the left, always in sight.
    top: Vec<Deal>,
    problem: Option<String>,
    /// The ones shown, by their place in `deals`.
    shown: Vec<usize>,
    /// Something is typed into the filter.
    narrowed: bool,
    selected: Option<i64>,
    /// A deal that is not in the list (a notification leads to it).
    extra: Option<Deal>,
    missing: Option<String>,
    filter: Entity<InputState>,
    server: Entity<InputState>,
    message: Entity<TextareaState>,
    message_for: Option<(i64, String)>,
    offers: HashMap<i64, String>,
    texts: HashMap<(i64, String), String>,
    rows: UniformListScrollHandle,
    detail: ScrollHandle,
    search: Option<Entity<Search>>,
    settings: Option<Entity<Settings>>,
    toast: Option<(String, Option<(i64, String)>)>,
    toast_turn: u64,
    turn: u64,
}

impl Main {
    pub fn new(store: Entity<Store>, deal: Option<i64>, window: &mut Window, cx: &mut Context<Self>) -> Main {
        let filter = cx.new(|cx| InputState::new(window, cx).placeholder("Filtern"));
        let address = store.read(cx).config.server.clone();
        let server = cx.new(|cx| InputState::new(window, cx).placeholder("192.168.x.x:3131").default_value(address));
        let message = cx.new(|cx| TextareaState::new(window, cx).auto_grow(4, 12));
        cx.observe(&store, |_, _, cx| cx.notify()).detach();
        cx.subscribe(&store, |m, _, e: &Event, cx| match e {
            Event::Changed => m.load(cx),
            Event::Say(text, back) => m.say(text.clone(), back.clone(), cx),
            Event::Deal(d) => m.put((**d).clone(), cx),
            Event::News(_) => {}
        })
        .detach();
        cx.subscribe_in(&filter, window, |m, _, e: &InputEvent, window, cx| match e {
            InputEvent::Change => {
                m.rows.scroll_to_item(0, ScrollStrategy::Top);
                cx.notify();
            }
            InputEvent::PressEnter { .. } => m.focus.focus(window, cx),
            _ => {}
        })
        .detach();
        cx.subscribe(&server, |m, input, e: &InputEvent, cx| {
            if let InputEvent::PressEnter { .. } = e {
                let address = input.read(cx).value().to_string();
                m.store.update(cx, |s, cx| s.server(&address, cx));
            }
        })
        .detach();
        cx.subscribe(&message, |m, area, e: &InputEvent, cx| {
            if let (InputEvent::Change, Some(key)) = (e, m.message_for.clone()) {
                let text = area.read(cx).value().to_string();
                let ready = m.current().and_then(|d| d.offers.iter().find(|o| o.kind == key.1)).map(|o| o.text.clone());
                // only what was really changed is kept
                if ready.as_deref() == Some(text.as_str()) { m.texts.remove(&key) } else { m.texts.insert(key, text) };
            }
        })
        .detach();
        cx.observe_window_bounds(window, |m, window, cx| {
            let size = window.inner_window_bounds().get_bounds().size;
            if !window.is_maximized() {
                // minimized it has no size worth keeping
                if size.width > px(0.) && size.height > px(0.) {
                    m.store.update(cx, |s, _| (s.config.width, s.config.height) = (size.width.into(), size.height.into()));
                }
            }
        })
        .detach();
        // back from the login window in the browser
        cx.observe_window_activation(window, |m, window, cx| {
            if window.is_window_active() {
                m.store.update(cx, |s, cx| {
                    s.look_at_account(cx);
                    s.ask(cx);
                });
            }
        })
        .detach();
        let focus = cx.focus_handle();
        focus.focus(window, cx);
        let mut main = Main {
            store,
            focus,
            base: Base::All,
            scope: "deals",
            deals: None,
            top: Vec::new(),
            problem: None,
            shown: Vec::new(),
            narrowed: false,
            selected: None,
            extra: None,
            missing: None,
            filter,
            server,
            message,
            message_for: None,
            offers: HashMap::new(),
            texts: HashMap::new(),
            rows: UniformListScrollHandle::new(),
            detail: ScrollHandle::new(),
            search: None,
            settings: None,
            toast: None,
            toast_turn: 0,
            turn: 0,
        };
        main.show(deal, cx);
        main.load(cx);
        main
    }

    /// Leads to one deal, whatever is open.
    pub fn show(&mut self, deal: Option<i64>, cx: &mut Context<Self>) {
        let Some(id) = deal else { return };
        (self.search, self.settings, self.extra, self.missing) = (None, None, None, None);
        self.select(id, cx);
        if !self.deals.iter().flatten().any(|d| d.id == id) {
            let api = self.store.read(cx).api.clone();
            cx.spawn(async move |this, cx| {
                let found = cx.background_spawn(async move { api.deal(id) }).await;
                let _ = this.update(cx, |m, cx| {
                    if m.selected == Some(id) {
                        match found {
                            Ok(d) => m.extra = Some(d),
                            Err(e) => m.missing = Some(e),
                        }
                        cx.notify();
                    }
                });
            })
            .detach();
        }
    }

    fn load(&mut self, cx: &mut Context<Self>) {
        let api = self.store.read(cx).api.clone();
        let (watch, view) = match self.base {
            Base::All => (None, self.scope),
            Base::Watch(w) => (Some(w), self.scope),
            Base::Saved => (None, "saved"),
        };
        let best = self.store.read(cx).config.best;
        self.turn += 1;
        let turn = self.turn;
        cx.spawn(async move |this, cx| {
            let (answer, top) = cx
                .background_spawn(async move {
                    let top = if view != "deals" { vec![] } else { api.deals(watch, "top", true).unwrap_or_default() };
                    (api.deals(watch, view, best), top)
                })
                .await;
            let _ = this.update(cx, |m, cx| {
                // meanwhile something else was chosen
                if m.turn != turn {
                    return;
                }
                match answer {
                    Ok(deals) => {
                        m.keep_place(&deals);
                        (m.deals, m.top, m.problem) = (Some(deals), top, None);
                    }
                    Err(e) => m.problem = Some(e),
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Rows that arrive above do not push away what is being read.
    fn keep_place(&mut self, new: &[Deal]) {
        let top = self.rows.0.borrow().base_handle.logical_scroll_top().0;
        if top == 0 {
            return;
        }
        let Some(first) = self.shown.get(top).and_then(|i| self.deals.as_ref()?.get(*i)).map(|d| d.id) else { return };
        let before = self.shown.len();
        let after = new.iter().position(|d| d.id == first);
        if let Some(at) = after.filter(|at| *at != top && new.len() >= before) {
            self.rows.scroll_to_item_strict(at, ScrollStrategy::Top);
        }
    }

    fn go(&mut self, base: Base, cx: &mut Context<Self>) {
        (self.search, self.settings) = (None, None);
        if base != self.base || self.deals.is_none() {
            (self.base, self.scope, self.deals, self.problem, self.selected, self.extra) = (base, "deals", None, None, None, None);
            self.top.clear();
            self.rows.scroll_to_item(0, ScrollStrategy::Top);
            self.load(cx);
        }
        cx.notify();
    }

    fn set_scope(&mut self, scope: &'static str, cx: &mut Context<Self>) {
        if scope != self.scope {
            (self.scope, self.deals, self.selected, self.extra) = (scope, None, None, None);
            self.rows.scroll_to_item(0, ScrollStrategy::Top);
            self.load(cx);
            cx.notify();
        }
    }

    fn select(&mut self, id: i64, cx: &mut Context<Self>) {
        if self.selected != Some(id) {
            self.selected = Some(id);
            self.detail.set_offset(point(px(0.), px(0.)));
        }
        self.search = None;
        cx.notify();
    }

    fn put(&mut self, d: Deal, cx: &mut Context<Self>) {
        if let Some(best) = self.top.iter_mut().find(|x| x.id == d.id) {
            *best = d.clone();
        }
        if let Some(old) = self.deals.iter_mut().flatten().find(|x| x.id == d.id) {
            *old = d;
        } else if self.extra.as_ref().is_some_and(|x| x.id == d.id) {
            self.extra = Some(d);
        }
        cx.notify();
    }

    fn current(&self) -> Option<&Deal> {
        let id = self.selected?;
        self.deals.iter().flatten().chain(&self.top).find(|d| d.id == id).or(self.extra.as_ref().filter(|d| d.id == id))
    }

    fn say(&mut self, text: String, back: Option<(i64, String)>, cx: &mut Context<Self>) {
        self.toast_turn += 1;
        let (turn, stays) = (self.toast_turn, if back.is_some() { 6 } else { 4 });
        self.toast = Some((text, back));
        cx.notify();
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(std::time::Duration::from_secs(stays)).await;
            let _ = this.update(cx, |m, cx| {
                if m.toast_turn == turn {
                    m.toast = None;
                    cx.notify();
                }
            });
        })
        .detach();
    }

    fn set_status(&mut self, id: i64, status: &str, quiet: bool, cx: &mut Context<Self>) {
        let Some(d) = self.deals.iter().flatten().chain(&self.top).find(|d| d.id == id).or(self.extra.as_ref().filter(|d| d.id == id)).cloned() else {
            // taken back after it left the list
            let d = Deal { id, status: "hidden".into(), ..Deal::default() };
            return self.store.update(cx, |s, cx| s.set_status(&d, status, quiet, cx));
        };
        self.store.update(cx, |s, cx| s.set_status(&d, status, quiet, cx));
        let leaves = status == "hidden" || (self.base == Base::Saved && status == "new");
        if leaves {
            if self.selected == Some(id) {
                self.step(1);
                if self.selected == Some(id) {
                    self.step(-1);
                }
                if self.selected == Some(id) {
                    self.selected = None;
                }
            }
            if let Some(deals) = &mut self.deals {
                deals.retain(|x| x.id != id);
            }
            self.top.retain(|x| x.id != id);
        } else {
            let mut d = d;
            d.status = status.to_string();
            self.put(d, cx);
        }
        cx.notify();
    }

    fn save(&mut self, cx: &mut Context<Self>) {
        if let Some((id, kept)) = self.current().map(|d| (d.id, d.kept())) {
            self.set_status(id, if kept { "new" } else { "saved" }, false, cx);
        }
    }

    fn hide(&mut self, cx: &mut Context<Self>) {
        if let Some(id) = self.current().map(|d| d.id) {
            self.set_status(id, "hidden", false, cx);
        }
    }

    fn step(&mut self, by: isize) {
        let Some(deals) = &self.deals else { return };
        // the three best stand above the list
        let best = if self.narrowed { 0 } else { self.top.len() };
        let all: Vec<i64> = self.top[..best].iter().map(|d| d.id).chain(self.shown.iter().filter_map(|i| deals.get(*i)).map(|d| d.id)).collect();
        let at = all.iter().position(|d| Some(*d) == self.selected);
        let next = at.map_or(0, |a| a.saturating_add_signed(by).min(all.len().saturating_sub(1)));
        if let Some(id) = all.get(next) {
            self.selected = Some(*id);
            self.detail.set_offset(point(px(0.), px(0.)));
            if let Some(row) = next.checked_sub(best) {
                self.rows.scroll_to_item(row, ScrollStrategy::Nearest);
            }
        }
    }

    fn text(&self, d: &Deal) -> String {
        let Some(o) = d.offer(self.offers.get(&d.id)) else { return String::new() };
        self.texts.get(&(d.id, o.kind.clone())).cloned().unwrap_or_else(|| o.text.clone())
    }

    fn copy(&mut self, cx: &mut Context<Self>) -> bool {
        let text = self.current().map(|d| self.text(d)).unwrap_or_default();
        if text.is_empty() {
            return false;
        }
        cx.write_to_clipboard(ClipboardItem::new_string(text));
        self.say("Nachricht kopiert".into(), None, cx);
        true
    }

    fn open_ad(&mut self, cx: &mut Context<Self>) {
        if let Some(url) = self.current().and_then(|d| d.link()) {
            cx.open_url(url);
        }
    }

    fn contact(&mut self, cx: &mut Context<Self>) {
        self.copy(cx);
        self.open_ad(cx);
        if let Some((id, status)) = self.current().map(|d| (d.id, d.status.clone()))
            && status != "contacted"
        {
            self.set_status(id, "contacted", true, cx);
        }
    }

    fn edit(&mut self, watch: Option<Watch>, window: &mut Window, cx: &mut Context<Self>) {
        self.settings = None;
        let store = self.store.clone();
        let form = cx.new(|cx| Search::new(store, watch, window, cx));
        cx.subscribe_in(&form, window, |m, _, e: &form::Done, window, cx| {
            m.search = None;
            m.focus.focus(window, cx);
            match e {
                form::Done::Saved(id) => {
                    m.deals = None;
                    m.go(Base::Watch(*id), cx);
                }
                form::Done::Deleted => m.go(Base::All, cx),
                form::Done::Closed => {}
            }
            cx.notify();
        })
        .detach();
        self.search = Some(form);
        cx.notify();
    }

    fn open_settings(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.search = None;
        let store = self.store.clone();
        self.settings = Some(cx.new(|cx| Settings::new(store, window, cx)));
        cx.notify();
    }

    fn key(&mut self, e: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let k = &e.keystroke;
        if k.modifiers.control && k.key == "q" {
            return cx.quit();
        }
        if k.key == "escape" {
            if self.search.is_some() || self.settings.is_some() {
                (self.search, self.settings) = (None, None);
            } else if self.filter.focus_handle(cx).contains_focused(window, cx) {
                self.filter.update(cx, |f, cx| f.set_value("", window, cx));
            }
            self.focus.focus(window, cx);
            return cx.notify();
        }
        // letters belong to the field that is being typed in
        if !self.focus.is_focused(window) || k.modifiers.control || k.modifiers.alt || k.modifiers.platform {
            return;
        }
        match k.key.as_str() {
            "n" => self.edit(None, window, cx),
            "/" | "f" => self.filter.update(cx, |f, cx| f.focus(window, cx)),
            _ if self.settings.is_some() => return,
            "j" | "down" => self.step(1),
            "k" | "up" => self.step(-1),
            "enter" => self.open_ad(cx),
            "s" => self.save(cx),
            "x" | "delete" => self.hide(cx),
            "c" => _ = self.copy(cx),
            _ => return,
        }
        cx.stop_propagation();
        cx.notify();
    }

    /// Which deals are shown, and in which order.
    fn arrange(&mut self, cx: &mut Context<Self>) {
        let wanted = self.filter.read(cx).value().trim().to_lowercase();
        let judged = self.store.read(cx).judged();
        for d in self.deals.iter_mut().flatten().chain(&mut self.top).chain(self.extra.as_mut()) {
            d.pending = judged && d.ai.is_none() && d.out.is_none();
        }
        self.narrowed = !wanted.is_empty();
        let deals = self.deals.as_deref().unwrap_or_default();
        self.shown = (0..deals.len())
            .filter(|i| {
                let d = &deals[*i];
                wanted.is_empty() && !self.top.iter().any(|t| t.id == d.id) || !wanted.is_empty() && format!("{} {} {} {}", d.title, d.text, d.place, d.plz).to_lowercase().contains(&wanted)
            })
            .collect();
        if self.store.read(cx).config.best {
            self.shown.sort_by(|a, b| deals[*b].rank().total_cmp(&deals[*a].rank()));
        }
        if self.current().is_none() && self.missing.is_none() && self.extra.is_none() {
            // while one is being fetched the choice stays
            let waits = self.selected.is_some() && self.deals.is_none();
            if !waits {
                self.selected = self.top.first().filter(|_| !self.narrowed).map(|d| d.id).or(self.shown.first().map(|i| deals[*i].id));
                self.detail.set_offset(point(px(0.), px(0.)));
            }
        }
    }

    /// The field holds the message of the deal and offer in front.
    fn fill_message(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let want = self.current().and_then(|d| Some((d.id, d.offer(self.offers.get(&d.id))?.kind.clone(), self.text(d))));
        let Some((id, kind, text)) = want else {
            self.message_for = None;
            return;
        };
        let key = Some((id, kind));
        // a new wording from the server comes in too, as long as nothing was typed
        let typed = key.as_ref().is_some_and(|k| self.texts.contains_key(k));
        if self.message_for != key || (!typed && self.message.read(cx).value() != text.as_str()) {
            self.message.update(cx, |m, cx| m.set_value(text, window, cx));
            self.message_for = key;
        }
    }

    // ---------------------------------------------------------------- parts

    fn title_bar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let s = self.store.read(cx);
        let now = s.now();
        let (dot, mut line) = match (&s.away, &s.state) {
            (Some(e), _) => (RED, e.clone()),
            (None, None) => (DIM, "Verbinde …".into()),
            (None, Some(st)) => (
                match st.status.state.as_str() {
                    "ok" => PETROL,
                    "idle" => DIM,
                    "slow" => AMBER,
                    _ => RED,
                },
                st.status.line.trim_end_matches('.').to_string(),
            ),
        };
        let mut facts = Vec::new();
        if let (None, Some(st)) = (&s.away, &s.state) {
            if let Some(until) = st.status.blocked_until.filter(|u| *u > now) {
                line = format!("{line}, weiter {}", say::until(until - now));
            }
            if let Some(last) = st.status.last_scan {
                facts.push(format!("zuletzt vor {}", say::short(now - last)));
            }
            facts.push(format!("{} Anzeigen heute", say::count(st.status.ads_today)));
        }
        TitleBar::new().child(
            div()
                .flex()
                .items_center()
                .gap(px(9.))
                .child(img(LOGO.clone()).size(px(18.)).rounded(px(4.)))
                .child(div().text_size(px(13.)).font_weight(FontWeight::SEMIBOLD).child("magpie"))
                .child(div().w(px(10.)))
                .child(div().size(px(7.)).rounded_full().bg(c(dot)))
                .child(div().text_size(px(12.5)).text_color(c(SOFT)).child(line))
                .child(small(facts.join(" · "))),
        )
    }

    fn entry(&self, id: impl Into<ElementId>, sign: AnyElement, name: SharedString, under: Option<&'static str>, count: i64, on: bool) -> Stateful<Div> {
        div()
            .id(id)
            .flex()
            .items_center()
            .gap(px(10.))
            .min_h(px(if under.is_some() { 44. } else { 34. }))
            .px(px(10.))
            .rounded(px(5.))
            .cursor_pointer()
            .map(|b| if on { b.bg(c(RAISED)) } else { b.hover(|s| s.bg(c(HOVER).opacity(0.6))) })
            .child(div().w(px(16.)).flex().flex_none().justify_center().child(sign))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(div().truncate().text_size(px(13.5)).text_color(c(if on { BONE } else { SOFT })).child(name))
                    .when_some(under, |b, u| b.child(small(u))),
            )
            .when(count > 0, |b| b.child(mono().text_size(px(12.)).text_color(c(DIM)).child(say::count(count))))
    }

    fn side(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let watches = self.store.read(cx).state.as_ref().map(|s| s.watches.clone()).unwrap_or_default();
        let listed = self.settings.is_none();
        let total = watches.iter().map(|w| w.hits).sum();
        let at = |b: Base| listed && self.base == b;
        let ink = |on: bool| if on { BONE } else { DIM };
        div()
            .w(px(226.))
            .flex_none()
            .h_full()
            .flex()
            .flex_col()
            .bg(c(PANEL))
            .border_r_1()
            .border_color(c(LINE))
            .p(px(10.))
            .gap(px(2.))
            .child(button("new", Kind::Main, Some("plus"), "Neue Suche").w_full().mb(px(10.)).on_click(cx.listener(|m, _, w, cx| m.edit(None, w, cx))))
            .child(
                self.entry("all", icon("layers", 16., ink(at(Base::All))).into_any_element(), "Die Besten".into(), None, total, at(Base::All))
                    .on_click(cx.listener(|m, _, _, cx| m.go(Base::All, cx))),
            )
            .child(
                self.entry("saved", icon("bookmark", 16., ink(at(Base::Saved))).into_any_element(), "Gemerkt".into(), None, 0, at(Base::Saved))
                    .on_click(cx.listener(|m, _, _, cx| m.go(Base::Saved, cx))),
            )
            .child(small("Suchen").px(px(10.)).pt(px(14.)).pb(px(4.)))
            .child(
                div().id("watches").flex_1().min_h_0().overflow_y_scroll().flex().flex_col().gap(px(2.)).children(watches.into_iter().map(|w| {
                    let (sign, under) = if w.error.is_some() {
                        (icon("triangle-alert", 14., RED).into_any_element(), "Fehler")
                    } else if !w.active {
                        (icon("pause", 14., DIM).into_any_element(), "pausiert")
                    } else if w.learning {
                        (icon("loader", 14., DIM).into_any_element(), "lernt Preise")
                    } else {
                        (div().size(px(7.)).rounded_full().bg(c(PETROL)).into_any_element(), "aktiv")
                    };
                    let id = w.id;
                    self.entry(("watch", id as u64), sign, w.name.into(), Some(under), w.hits, at(Base::Watch(id)))
                        .on_click(cx.listener(move |m, _, _, cx| m.go(Base::Watch(id), cx)))
                })),
            )
            .child(
                self.entry("settings", icon("settings", 16., ink(!listed)).into_any_element(), "Einstellungen".into(), None, 0, !listed)
                    .on_click(cx.listener(|m, _, w, cx| m.open_settings(w, cx))),
            )
    }

    fn head(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let s = self.store.read(cx);
        let watch = if let Base::Watch(id) = self.base { s.watch(id).cloned() } else { None };
        let (best, now) = (s.config.best, s.now());
        let title: SharedString = match (self.base, &watch) {
            (Base::Saved, _) => "Gemerkt".into(),
            (Base::Watch(_), Some(w)) => w.name.clone().into(),
            (Base::Watch(_), None) => "Suche".into(),
            _ => "Alle Deals".into(),
        };
        let scope = self.scope;
        let tool = |id: &'static str, sign: &'static str| {
            div().id(id).size(px(30.)).flex().items_center().justify_center().rounded(px(5.)).cursor_pointer().hover(|s| s.bg(c(HOVER))).child(icon(sign, 16., SOFT))
        };
        div()
            .flex()
            .flex_none()
            .flex_col()
            .gap(px(10.))
            .p(px(12.))
            .border_b_1()
            .border_color(c(LINE))
            .child(
                div()
                    .flex()
                    .items_center()
                    .h(px(32.))
                    .gap(px(4.))
                    .child(div().flex_1().min_w_0().truncate().text_size(px(19.)).font_weight(FontWeight::SEMIBOLD).child(title))
                    .when_some(watch.clone(), |b, w| {
                        let (id, active) = (w.id, w.active);
                        b.child(tool("scan", "refresh-cw").tooltip(tip("Jetzt nachsehen")).on_click(cx.listener(move |m, _, _, cx| {
                            m.store.update(cx, |s, cx| {
                                s.call("POST", format!("/api/watches/{id}/scan"), None, 20, cx, |s, a, cx| {
                                    s.say(a.err().unwrap_or("Schaue jetzt nach".into()), cx);
                                    s.ask(cx);
                                })
                            });
                        })))
                        .child(tool("pause", if active { "pause" } else { "play" }).tooltip(tip(if active { "Pausieren" } else { "Fortsetzen" })).on_click(cx.listener(
                            move |m, _, _, cx| {
                                m.store.update(cx, |s, cx| {
                                    s.call("PUT", format!("/api/watches/{id}"), Some(json!({ "active": !active })), 20, cx, move |s, a, cx| {
                                        s.say(a.err().unwrap_or(if active { "Pausiert" } else { "Läuft wieder" }.into()), cx);
                                        s.ask(cx);
                                    })
                                });
                            },
                        )))
                        .child(tool("edit", "pencil").tooltip(tip("Bearbeiten")).on_click(cx.listener(move |m, _, window, cx| m.edit(Some(w.clone()), window, cx))))
                    }),
            )
            .when_some(watch, |b, w| b.child(market(&w, now)))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .when(self.base != Base::Saved, |b| {
                        b.child(choices().children([("deals", "Die Besten"), ("all", "Alle"), ("out", "Aussortiert")].map(|(id, name)| {
                            choice(id, scope == id).child(name).on_click(cx.listener(move |m, _, _, cx| m.set_scope(id, cx)))
                        })))
                    })
                    .child(
                        div()
                            .id("order")
                            .flex()
                            .flex_none()
                            .items_center()
                            .h(px(30.))
                            .px(px(8.))
                            .rounded(px(5.))
                            .cursor_pointer()
                            .hover(|s| s.bg(c(HOVER)))
                            .text_size(px(13.))
                            .text_color(c(SOFT))
                            .gap(px(6.))
                            .child(icon("arrow-down-wide-narrow", 15., DIM))
                            .child(if best { "Beste" } else { "Neueste" })
                            .on_click(cx.listener(|m, _, _, cx| {
                                m.store.update(cx, |s, _| {
                                    s.config.best = !s.config.best;
                                    s.config.save();
                                });
                                // the server has more than one list can hold
                                m.load(cx);
                                m.rows.scroll_to_item(0, ScrollStrategy::Top);
                                cx.notify();
                            })),
                    )
                    .child(div().flex_1().min_w(px(80.)).child(Input::new(&self.filter).h(px(31.)).prefix(icon("search", 14., DIM)).cleanable(true))),
            )
    }

    fn row(&mut self, at: usize, cx: &mut Context<Self>) -> Option<AnyElement> {
        let d = self.deals.as_ref()?.get(*self.shown.get(at)?)?.clone();
        let (pic, now) = self.store.update(cx, |s, cx| (s.picture(d.picture(false), cx), s.now()));
        let on = self.selected == Some(d.id);
        let id = d.id;
        let shines = matches!(d.sheen(), "krass" | "gut");
        let flag = |sign: Option<&'static str>, text: SharedString, ink: u32| {
            div().flex().items_center().gap(px(4.)).when_some(sign, |b, n| b.child(icon(n, 12., ink))).child(mono().text_size(px(11.)).text_color(c(ink)).child(text))
        };
        let mut flags = Vec::new();
        match d.risk_level.as_str() {
            "high" => flags.push(flag(Some("triangle-alert"), "Betrugsverdacht".into(), RED)),
            "watch" => flags.push(flag(Some("triangle-alert"), "genau hinsehen".into(), AMBER)),
            _ => {}
        }
        if let Some(out) = &d.out {
            flags.push(flag(None, out.clone().into(), DIM));
        }
        if d.gone {
            flags.push(flag(None, "weg".into(), DIM));
        }
        match d.status.as_str() {
            "contacted" => flags.push(flag(Some("check"), "angeschrieben".into(), PETROL)),
            "saved" => flags.push(flag(Some("bookmark"), "gemerkt".into(), SOFT)),
            _ => {}
        }
        Some(
            div()
                .id(("deal", id as u64))
                .relative()
                .h(px(ROW))
                .w_full()
                .flex()
                .items_center()
                .gap(px(12.))
                .pl(px(14.))
                .pr(px(16.))
                .border_b_1()
                .border_color(c(LINE).opacity(0.6))
                .cursor_pointer()
                .map(|b| if on { b.bg(c(RAISED)) } else { b.hover(|s| s.bg(c(HOVER).opacity(0.5))) })
                .when(d.gone, |b| b.opacity(0.55))
                .on_click(cx.listener(move |m, e: &ClickEvent, window, cx| {
                    m.focus.focus(window, cx);
                    m.missing = None;
                    m.select(id, cx);
                    if e.click_count() == 2 {
                        m.open_ad(cx);
                    }
                }))
                .when(shines, |b| b.child(sheen(true).absolute().left_0().top(px(10.)).bottom(px(10.)).w(px(3.)).rounded_r(px(2.))))
                .child(photo(pic, ObjectFit::Cover).w(px(80.)).h(px(64.)))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .gap(px(4.))
                        .child(div().truncate().text_size(px(14.)).font_weight(FontWeight::MEDIUM).child(d.title.clone()))
                        .child(small(format!("{} · {}", say::place(&d), say::age(now - d.t))).truncate())
                        .when_some(d.ai.as_ref().filter(|_| flags.is_empty()), |b, l| b.child(div().truncate().text_size(px(12.5)).text_color(c(SOFT)).child(l.line.clone())))
                        .when(!flags.is_empty(), |b| b.child(div().flex().overflow_hidden().whitespace_nowrap().gap(px(10.)).children(flags))),
                )
                .child(
                    div()
                        .flex()
                        .flex_none()
                        .flex_col()
                        .items_end()
                        .gap(px(3.))
                        .child(mono().text_size(px(16.)).font_weight(FontWeight::MEDIUM).child(say::price(&d)))
                        .child(
                            div()
                                .flex()
                                .gap(px(6.))
                                .when_some(d.old_price, |b, p| b.child(small(say::eur(p)).line_through()))
                                .when(d.vb && d.price.is_some(), |b| b.child(small("VB"))),
                        )
                        .child(
                            div()
                                .flex()
                                .gap(px(7.))
                                .text_size(px(12.))
                                .when_some(d.usual().filter(|u| !d.free && d.price.is_some_and(|p| p < *u)), |b, u| b.child(small(format!("üblich {}", say::eur(u)))))
                                .when(d.sheen() != "normal", |b| b.child(mono().text_color(c(grade_ink(d.sheen()))).child(d.grade_name()))),
                        ),
                )
                .into_any_element(),
        )
    }

    /// The three best of this search, whatever the list below shows, and why it is these.
    fn best(&self, cx: &mut Context<Self>) -> Option<Div> {
        if self.top.is_empty() || self.narrowed {
            return None;
        }
        let rows = self.top.iter().enumerate().map(|(i, d)| {
            let id = d.id;
            let on = self.selected == Some(id);
            div()
                .id(("best", id as u64))
                .flex()
                .items_center()
                .gap(px(12.))
                .px(px(14.))
                .py(px(6.))
                .cursor_pointer()
                .map(|b| if on { b.bg(c(RAISED)) } else { b.hover(|s| s.bg(c(HOVER).opacity(0.5))) })
                .on_click(cx.listener(move |m, e: &ClickEvent, window, cx| {
                    m.focus.focus(window, cx);
                    m.missing = None;
                    m.select(id, cx);
                    if e.click_count() == 2 {
                        m.open_ad(cx);
                    }
                }))
                .child(mono().w(px(14.)).flex_none().text_size(px(17.)).text_color(c(if i == 0 { PETROL } else { DIM })).child((i + 1).to_string()))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .gap(px(2.))
                        .child(div().truncate().text_size(px(13.5)).font_weight(FontWeight::MEDIUM).child(d.title.clone()))
                        .child(mono().truncate().text_size(px(11.5)).text_color(c(PETROL)).child(d.why.clone()))
                        .when_some(d.ai.as_ref(), |b, l| b.child(div().truncate().text_size(px(12.5)).text_color(c(SOFT)).child(l.line.clone()))),
                )
                .child(mono().flex_none().text_size(px(15.)).font_weight(FontWeight::MEDIUM).child(say::price(d)))
        });
        Some(div().flex_none().flex().flex_col().pt(px(9.)).pb(px(6.)).border_b_1().border_color(c(LINE_2)).child(small("Top 3").px(px(14.)).pb(px(3.))).children(rows))
    }

    fn list(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let _ = window;
        if self.shown.is_empty() {
            return self.nothing(cx).into_any_element();
        }
        div()
            .relative()
            .flex_1()
            .min_h_0()
            .child(
                uniform_list("deals", self.shown.len(), cx.processor(|m, range: std::ops::Range<usize>, _, cx| range.filter_map(|i| m.row(i, cx)).collect::<Vec<_>>()))
                    .track_scroll(&self.rows)
                    .size_full(),
            )
            .vertical_scrollbar(&self.rows)
            .into_any_element()
    }

    fn nothing(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let s = self.store.read(cx);
        let filter = self.filter.read(cx).value();
        let every = if let Base::Watch(id) = self.base { s.watch(id).map(|w| w.every_s) } else { None };
        let (title, text, action): (String, String, Option<(&'static str, u8)>) = match (&self.deals, &self.problem) {
            (None, Some(e)) => ("Deals konnten nicht geladen werden".into(), e.clone(), Some(("Nochmal versuchen", 0))),
            (None, None) => ("Lade …".into(), String::new(), None),
            _ if !filter.is_empty() => (format!("Nichts passt zu „{filter}“"), "Der Filter durchsucht Titel, Text und Ort.".into(), Some(("Filter leeren", 1))),
            _ if self.base == Base::Saved => ("Noch nichts gemerkt".into(), "Drück s bei einem Deal, dann liegt er hier. Angeschriebene landen auch hier.".into(), None),
            _ if !self.top.is_empty() && self.scope == "deals" => ("Mehr lohnt sich gerade nicht".into(), String::new(), Some(("Alle Anzeigen zeigen", 2))),
            _ if self.scope == "deals" => (
                "Gerade nichts".into(),
                format!("magpie schaut {} nach und klingelt, sobald ein gutes Modell weit unter seinem Gebrauchtpreis auftaucht.", every.map_or("weiter".to_string(), |e| format!("alle {}", say::short(e)))),
                Some(("Alle Anzeigen zeigen", 2)),
            ),
            _ if self.scope == "out" => ("Nichts aussortiert".into(), "Hier steht, was billig ist, aber zu alt, defekt, nur Zubehör oder zu weit weg.".into(), None),
            _ => ("Noch keine Anzeigen".into(), "Kommt nichts, sind die Regeln vielleicht zu streng.".into(), None),
        };
        div().flex_1().flex().flex_col().items_center().justify_center().gap(px(10.)).p(px(28.)).text_center().child(div().text_size(px(15.)).font_weight(FontWeight::SEMIBOLD).child(title)).child(div().max_w(px(340.)).text_color(c(DIM)).child(text)).when_some(
            action,
            |b, (name, what)| {
                b.child(button("again", Kind::Plain, None, name).on_click(cx.listener(move |m, _, window, cx| match what {
                    0 => m.load(cx),
                    1 => m.filter.update(cx, |f, cx| f.set_value("", window, cx)),
                    _ => m.set_scope("all", cx),
                })))
            },
        )
    }

    fn deal(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let Some(d) = self.current().cloned() else {
            let (title, text) = match (&self.missing, self.selected) {
                (Some(e), _) => ("Diese Anzeige gibt es nicht mehr", e.clone()),
                (None, Some(_)) => ("Lade …", String::new()),
                _ => ("Kein Deal ausgewählt", "Mit j und k gehst du durch die Liste.".into()),
            };
            return div().size_full().flex().flex_col().items_center().justify_center().gap(px(8.)).child(div().font_weight(FontWeight::SEMIBOLD).child(title)).child(div().text_color(c(DIM)).child(text)).into_any_element();
        };
        let (pic, now) = self.store.update(cx, |s, cx| (s.picture(d.picture(true), cx), s.now()));
        let column = div()
            .w_full()
            .max_w(px(760.))
            .mx_auto()
            .flex()
            .flex_col()
            .gap(px(18.))
            .p(px(20.))
            .child(photo(pic, ObjectFit::Contain).w_full().h(px(290.)).rounded(px(8.)).bg(c(0x0a0b0d)))
            .child(self.hero(&d, now))
            .when(d.risk_level == "high", |b| {
                b.child(
                    div()
                        .flex()
                        .gap(px(12.))
                        .p(px(14.))
                        .rounded(px(7.))
                        .border_1()
                        .border_color(c(RED).opacity(0.5))
                        .bg(c(RED).opacity(0.08))
                        .child(icon("triangle-alert", 18., RED))
                        .child(div().flex_1().child(div().font_weight(FontWeight::SEMIBOLD).child("Betrugsverdacht")).child(div().text_color(c(SOFT)).child("Nichts vorab überweisen. Nur abholen und bar oder mit Käuferschutz zahlen."))),
                )
            })
            .when(d.gone, |b| b.child(div().text_color(c(RED)).child("Die Anzeige ist nicht mehr online.")))
            .children(rating(&d))
            // what others ask says little once we know what this very model brings
            .when(d.resale.is_none(), |b| b.child(scale(&d)))
            .child(self.message_block(&d, now, cx))
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap(px(8.))
                    .child(button("keep", Kind::Plain, Some("bookmark"), if d.kept() { "Gemerkt" } else { "Merken" }).child(key("s")).on_click(cx.listener(|m, _, _, cx| m.save(cx))))
                    .child(button("hide", Kind::Plain, Some("eye-off"), "Ausblenden").child(key("x")).on_click(cx.listener(|m, _, _, cx| m.hide(cx))))
                    .when(d.link().is_some(), |b| b.child(button("look", Kind::Plain, Some("external-link"), "Nur ansehen").child(key("Enter")).on_click(cx.listener(|m, _, _, cx| m.open_ad(cx))))),
            )
            .children(why(&d))
            .when(!d.text.is_empty(), |b| b.child(section("Aus der Anzeige").child(div().text_color(c(SOFT)).line_height(relative(1.5)).child(d.text.clone()))))
            .when_some(d.seller.clone(), |b, s| b.child(seller(&d, &s)))
            .when(!d.similar.is_empty(), |b| {
                b.child(section("Ähnliche Anzeigen").children(d.similar.iter().map(|x| {
                    div()
                        .flex()
                        .items_baseline()
                        .gap(px(12.))
                        .py(px(5.))
                        .border_b_1()
                        .border_color(c(LINE))
                        .child(div().flex_1().min_w_0().truncate().text_color(c(SOFT)).child(x.title.clone()))
                        .child(mono().text_size(px(13.)).child(x.price.map(say::eur).unwrap_or_default()))
                        .child(small(say::age(now - x.t)))
                })))
            });
        div()
            .relative()
            .size_full()
            .child(div().id("detail").size_full().overflow_y_scroll().track_scroll(&self.detail).child(column))
            .vertical_scrollbar(&self.detail)
            .into_any_element()
    }

    fn hero(&self, d: &Deal, now: i64) -> impl IntoElement {
        let shines = matches!(d.sheen(), "krass" | "gut");
        let ink = grade_ink(d.sheen());
        div()
            .flex()
            .flex_col()
            .gap(px(8.))
            .child(div().text_size(px(21.)).line_height(relative(1.25)).font_weight(FontWeight::SEMIBOLD).child(d.title.clone()))
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_baseline()
                    .gap(px(11.))
                    .child(mono().text_size(px(29.)).line_height(relative(1.1)).font_weight(FontWeight::MEDIUM).child(say::price(d)))
                    .when(d.vb && d.price.is_some(), |b| b.child(small("VB")))
                    .when_some(d.old_price, |b, p| b.child(small(say::eur(p)).line_through()))
                    .when_some(d.off.filter(|_| !d.free), |b, off| b.child(mono().text_size(px(17.)).text_color(c(ink)).child(say::off(off))))
                    .child(div().flex_1()),
            )
            .when(shines, |b| b.child(sheen(false).h(px(2.)).w_full().rounded(px(1.))))
            .child(small(format!("{} · {}", [d.plz.as_str(), &say::place(d)].join(" ").trim(), say::age(now - d.t))))
    }

    fn message_block(&mut self, d: &Deal, now: i64, cx: &mut Context<Self>) -> AnyElement {
        let Some(offer) = d.offer(self.offers.get(&d.id)).cloned() else {
            return div()
                .when(d.link().is_some(), |b| b.child(button("contact", Kind::Main, Some("external-link"), "Anzeige öffnen").w_full().h(px(38.)).on_click(cx.listener(|m, _, _, cx| m.open_ad(cx)))))
                .into_any_element();
        };
        let id = d.id;
        let s = self.store.read(cx);
        let direct = s.account.as_ref().is_some_and(|a| a.able && a.login);
        let could = s.account.as_ref().is_some_and(|a| a.able && !a.login);
        let left = s.sending.get(&id).map(|j| j.left);
        let failed = s.failed.get(&id).cloned();
        let copy = button("contact", if direct { Kind::Plain } else { Kind::Main }, Some("copy"), "Kopieren und Anzeige öffnen").w_full().h(px(38.)).on_click(cx.listener(|m, _, _, cx| m.contact(cx)));
        section("Deine Nachricht")
            .child(choices().w_full().children(d.offers.iter().enumerate().map(|(i, o)| {
                let kind = o.kind.clone();
                let name = match o.kind.as_str() {
                    "sofort" => "Sofort",
                    "fair" => "Fair",
                    "dreist" => "Dreist",
                    other => other,
                };
                choice(("offer", i), o.kind == offer.kind)
                    .flex_1()
                    .h(px(32.))
                    .child(name.to_string())
                    .child(mono().text_size(px(13.)).child(o.price.map(say::eur).unwrap_or_default()))
                    .on_click(cx.listener(move |m, _, _, cx| {
                        m.offers.insert(id, kind.clone());
                        cx.notify();
                    }))
            })))
            .child(Textarea::new(&self.message).disabled(left.is_some()))
            .when_some(failed, |b, e| b.child(div().text_color(c(RED)).child(e)))
            .map(|b| match (direct, left) {
                (true, Some(0)) => b.child(div().h(px(38.)).flex().items_center().justify_center().text_color(c(SOFT)).child("Wird gesendet, das dauert ein paar Sekunden …")),
                (true, Some(left)) => b.child(
                    button("stop", Kind::Danger, Some("x"), format!("Abbrechen, sendet in {left} s"))
                        .w_full()
                        .h(px(38.))
                        .on_click(cx.listener(move |m, _, _, cx| m.store.update(cx, |s, cx| s.take_back(id, cx)))),
                ),
                (true, None) => b
                    .when_some(d.sent, |b, t| b.child(small(format!("Gesendet {}", say::age(now - t)))))
                    .child(button("send", if d.sent.is_some() { Kind::Plain } else { Kind::Main }, Some("send"), if d.sent.is_some() { "Noch einmal senden" } else { "Angebot senden" }).w_full().h(px(38.)).on_click(cx.listener(
                        move |m, _, _, cx| {
                            let Some(d) = m.current().filter(|d| d.id == id).cloned() else { return };
                            let text = m.text(&d);
                            if text.trim().is_empty() {
                                return m.say("Die Nachricht ist leer.".into(), None, cx);
                            }
                            m.store.update(cx, |s, cx| s.send(&d, text, cx));
                        },
                    )))
                    .child(copy),
                (false, _) => b.child(copy),
            })
            .when(could, |b| {
                b.child(
                    div()
                        .id("connect")
                        .cursor_pointer()
                        .text_size(px(12.5))
                        .text_color(c(DIM))
                        .hover(|s| s.text_color(c(BONE)))
                        .child("Direkt von hier senden? Kleinanzeigen verbinden")
                        .on_click(cx.listener(|m, _, w, cx| m.open_settings(w, cx))),
                )
            })
            .into_any_element()
    }

    /// Before the first answer: where is the server?
    fn first(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let away = self.store.read(cx).away.clone();
        div().flex_1().flex().flex_col().items_center().justify_center().gap(px(14.)).child(img(LOGO.clone()).size(px(56.)).rounded(px(12.))).map(|b| match away {
            None => b.child(div().text_color(c(DIM)).child("Verbinde …")),
            Some(e) => b
                .child(div().text_size(px(17.)).font_weight(FontWeight::SEMIBOLD).child(e))
                .child(div().max_w(px(380.)).text_center().text_color(c(DIM)).child("Wo läuft dein magpie-Server? Adresse und Port wie im Browser."))
                .child(
                    div().w(px(380.)).flex().gap(px(8.)).child(div().flex_1().child(Input::new(&self.server).h(px(33.)))).child(button("go", Kind::Main, None, "Verbinden").on_click(cx.listener(|m, _, _, cx| {
                        let address = m.server.read(cx).value().to_string();
                        m.store.update(cx, |s, cx| s.server(&address, cx));
                    }))),
                ),
        })
    }

    fn none_yet(&self, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .flex_1()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap(px(14.))
            .child(div().text_size(px(19.)).font_weight(FontWeight::SEMIBOLD).child("Wonach soll magpie suchen?"))
            .child(div().max_w(px(420.)).text_center().text_color(c(DIM)).child("Ein paar Worte reichen. magpie lernt die Preise und meldet sich, wenn etwas deutlich darunter auftaucht."))
            .child(button("begin", Kind::Main, Some("plus"), "Erste Suche anlegen").on_click(cx.listener(|m, _, w, cx| m.edit(None, w, cx))))
    }
}

pub fn tip(text: &'static str) -> impl Fn(&mut Window, &mut App) -> AnyView + 'static {
    move |window, cx| gpui_kit::component::tooltip::Tooltip::new(text).build(window, cx)
}

fn key(name: &'static str) -> Div {
    mono().text_size(px(11.)).text_color(c(DIM)).px(px(5.)).rounded(px(3.)).border_1().border_color(c(LINE_2)).child(name)
}

fn section(title: &'static str) -> Div {
    div().flex().flex_col().gap(px(9.)).child(heading(title))
}

fn why(d: &Deal) -> Vec<Div> {
    [(true, "Spricht dafür", "check", PETROL), (false, "Pass auf", "triangle-alert", AMBER)]
        .into_iter()
        .filter(|(good, ..)| d.reasons.iter().any(|r| r.good == *good))
        .map(|(good, title, sign, ink)| {
            section(title).children(d.reasons.iter().filter(|r| r.good == good).map(|r| {
                div().flex().gap(px(9.)).child(div().pt(px(3.)).child(icon(sign, 14., ink))).child(div().flex_1().min_w_0().text_color(c(SOFT)).child(r.text.clone()))
            }))
        })
        .collect()
}

fn seller(d: &Deal, s: &crate::api::Seller) -> Div {
    let facts = [
        ("Name", s.name.clone()),
        ("Dabei seit", s.since.clone()),
        ("Anzeigen", s.ads.map(say::count)),
        ("Art", Some(if s.commercial { "Händler" } else { "Privat" }.to_string())),
        ("Versand", Some(if !d.shipping { "nur Abholung" } else if d.direct_buy { "ja, Direkt kaufen" } else { "ja" }.to_string())),
    ];
    section("Verkäufer")
        .child(div().flex().flex_wrap().gap(px(22.)).children(facts.into_iter().filter_map(|(k, v)| {
            let v = v.filter(|v| !v.is_empty())?;
            Some(div().child(small(k)).child(div().child(v)))
        })))
        .when(!s.badges.is_empty(), |b| b.child(small(s.badges.join(" · "))))
}

/// With a second look: which one it is, how old, and what exactly that costs elsewhere.
fn verdict(d: &Deal) -> Div {
    let word = match d.grade.as_str() {
        "krass" => "Zuschlagen",
        _ if d.out.is_some() => "Aussortiert",
        _ if d.pending => "Noch nicht geprüft",
        _ => "Lohnt sich nicht",
    };
    let saved = d.resale.filter(|r| *r > 0).map(|r| (r - d.price.unwrap_or(0), r)).filter(|s| s.0 > 0);
    let model = if !d.model.is_empty() { Some(d.model.clone()) } else if d.pending { None } else { Some("nicht zu erkennen".into()) };
    let facts = [
        ("Modell", model),
        ("Erschienen", d.year.map(|y| y.to_string())),
        ("Gebraucht", d.resale.map(say::eur)),
        ("Neu ähnlich", d.ai.as_ref().and_then(|l| l.new).map(say::eur)),
        ("Du sparst", saved.map(|(less, r)| format!("{} ({} %)", say::eur(less), 100 * less / r))),
    ];
    div()
        .flex()
        .flex_col()
        .gap(px(9.))
        .p(px(14.))
        .rounded(px(7.))
        .border_1()
        .border_color(c(LINE_2))
        .child(
            div()
                .flex()
                .justify_between()
                .items_baseline()
                .child(div().text_size(px(16.)).font_weight(FontWeight::SEMIBOLD).text_color(c(grade_ink(d.sheen()))).child(word))
                .when_some(d.ai.as_ref().and_then(|l| l.points), |b, p| b.child(mono().text_size(px(12.5)).text_color(c(SOFT)).child(format!("{p} von 10")))),
        )
        .children(facts.into_iter().filter_map(|(name, what)| Some(div().flex().justify_between().gap(px(14.)).child(small(name).flex_none()).child(div().min_w_0().text_right().child(what?)))))
        .when_some(d.ai.as_ref(), |b, l| b.child(small(l.by.clone())).child(div().child(l.line.clone())))
}

/// How good it is, in a word, on a bar and in a sentence.
fn rating(d: &Deal) -> Option<Div> {
    // somebody took a second look, or will
    if d.pending || d.ai.is_some() || !d.model.is_empty() {
        return (d.risk_level != "high").then(|| verdict(d));
    }
    let score = d.score.filter(|_| d.risk_level != "high" && (d.free || d.price.is_some()))?;
    let word = match d.grade.as_str() {
        "krass" => "Krasser Deal",
        "gut" => "Guter Deal",
        "ok" => "Okayer Preis",
        _ => "Kein Deal",
    };
    let saved = d.usual().map(|u| (u - d.price.unwrap_or(0), u)).filter(|s| s.0 > 0);
    // the marks stand where "gut" and "krass" begin
    let mark = |at: f32| div().absolute().left(relative(at)).top(px(-2.)).h(px(11.)).w(px(1.)).bg(c(SOFT));
    let part = |w: f32, name: &'static str| div().w(relative(w)).flex().justify_center().child(small(name));
    Some(
        div()
            .flex()
            .flex_col()
            .gap(px(9.))
            .p(px(14.))
            .rounded(px(7.))
            .border_1()
            .border_color(c(LINE_2))
            .child(
                div()
                    .flex()
                    .justify_between()
                    .items_baseline()
                    .child(div().text_size(px(16.)).font_weight(FontWeight::SEMIBOLD).text_color(c(grade_ink(d.sheen()))).child(word))
                    .child(mono().text_size(px(12.5)).text_color(c(SOFT)).child(format!("{} von 100", score.round() as i64))),
            )
            .child(
                div()
                    .relative()
                    .w_full()
                    .h(px(7.))
                    .rounded(px(3.))
                    .bg(c(RAISED))
                    .child(div().h_full().rounded(px(3.)).w(relative((score as f32 / 100.).clamp(0.03, 1.))).bg(c(grade_ink(d.sheen()))))
                    .child(mark(0.52))
                    .child(mark(0.75)),
            )
            .child(div().flex().child(div().w(relative(0.3))).child(part(0.22, "okay")).child(part(0.23, "gut")).child(part(0.25, "krass")))
            .when_some(saved, |b, (less, usual)| {
                b.child(div().text_color(c(SOFT)).child(format!("{} billiger als üblich ({}, nach ähnlichen Anzeigen).", say::eur(less), say::eur(usual))))
            }),
    )
}

/// Where the price lies between cheap and dear.
fn scale(d: &Deal) -> Div {
    let (Some(fair), Some(low), Some(high)) = (d.fair, d.low, d.high) else {
        return div().text_color(c(DIM)).child("Noch zu wenige Vergleiche für eine Preisskala.");
    };
    let price = if d.free { Some(0) } else { d.price };
    let all = [low, high, fair, price.unwrap_or(fair)].map(|v| v as f32);
    let (least, most) = (all.iter().copied().fold(f32::MAX, f32::min), all.iter().copied().fold(0., f32::max));
    let pad = ((most - least) * 0.1).max(5.);
    let (from, to) = ((least - pad).max(0.), most + pad);
    let x = |v: i64| ((v as f32 - from) / (to - from)).clamp(0., 1.);
    let part = |a: f32, b: f32| div().absolute().left(relative(a)).w(relative((b - a).max(0.)));
    let sure = match d.confidence {
        Some(v) if v >= 0.7 => ", recht sicher",
        Some(v) if v >= 0.4 => ", ungefähr",
        Some(_) => ", unsicher",
        None => "",
    };
    let label = |name: &'static str, v: i64| div().flex().flex_col().child(small(name)).child(mono().text_size(px(13.)).child(say::eur(v)));
    div()
        .flex()
        .flex_col()
        .gap(px(10.))
        .child(
            div()
                .relative()
                .h(px(22.))
                .w_full()
                .child(div().absolute().top(px(9.)).h(px(4.)).w_full().rounded(px(2.)).bg(c(RAISED)))
                .child(part(x(low), x(high)).top(px(9.)).h(px(4.)).rounded(px(2.)).bg(c(LINE_2)))
                .when_some(price.filter(|p| *p < fair), |b, p| b.child(sheen(false).absolute().left(relative(x(p))).w(relative(x(fair) - x(p))).top(px(9.)).h(px(4.))))
                .child(div().absolute().left(relative(x(fair))).top(px(3.)).h(px(16.)).w(px(2.)).bg(c(SOFT)))
                .when_some(price, |b, p| b.child(div().absolute().left(relative(x(p))).ml(px(-6.)).top(px(5.)).size(px(12.)).rounded_full().bg(c(BONE)).border_2().border_color(c(GROUND)))),
        )
        .child(div().flex().justify_between().child(label("günstig", low)).child(label("Marktpreis", fair)).child(label("teuer", high)))
        .when_some(d.basis, |b, n| b.child(small(format!("Aus {} ähnlichen Anzeigen{sure}", say::count(n)))))
}

/// The prices of a search as small bars.
pub fn histogram(m: &Market) -> Div {
    let most = m.hist.iter().map(|b| b.n).max().unwrap_or(1).max(1) as f32;
    let (from, to) = (m.hist.first().map_or(0, |b| b.from), m.hist.last().map_or(0, |b| b.to));
    div()
        .flex()
        .flex_col()
        .gap(px(3.))
        .child(div().flex().items_end().gap(px(2.)).h(px(34.)).children(m.hist.iter().map(|b| {
            let cheap = m.low.is_some_and(|low| b.from < low);
            div().flex_1().h(relative((b.n as f32 / most).max(0.05))).rounded_t(px(1.5)).bg(c(if cheap { PETROL } else { LINE_2 }))
        })))
        .child(div().flex().justify_between().child(small(say::eur(from))).child(small(say::eur(to))))
}

fn market(w: &Watch, now: i64) -> Div {
    let m = w.market.clone().unwrap_or_default();
    let next = match (w.active, w.next_scan) {
        (false, _) => "pausiert".into(),
        (_, Some(t)) => say::until(t - now),
        _ => "gleich".into(),
    };
    let fact = |k: &'static str, v: String| div().flex().gap(px(6.)).child(small(k)).child(mono().text_size(px(11.5)).text_color(c(SOFT)).child(v));
    div()
        .flex()
        .flex_col()
        .gap(px(8.))
        .child(
            div()
                .flex()
                .items_end()
                .gap(px(20.))
                .child(
                    div()
                        .flex_none()
                        .child(mono().text_size(px(20.)).font_weight(FontWeight::MEDIUM).child(m.median.map_or("–".into(), say::eur)))
                        .child(small(if m.median.is_some() { format!("Marktpreis aus {} Anzeigen", say::count(m.n)) } else { "noch kein Marktpreis".into() })),
                )
                .when(!m.hist.is_empty(), |b| b.child(histogram(&m).flex_1())),
        )
        .child(div().flex().flex_wrap().gap(px(16.)).child(fact("schaut alle", say::short(w.every_s))).child(fact("nächstes Mal", next)).child(fact("heute neu", say::count(w.today))))
        .when_some(w.book.filter(|b| b.models > 0), |b, x| {
            let line = format!("Kennt {} gute Modelle mit Gebrauchtpreis und {} alte Reihen, die gleich rausfliegen.", say::count(x.models), say::count(x.old));
            b.child(div().text_size(px(12.5)).text_color(c(DIM)).child(line))
        })
        .when(w.waiting > 0, |b| {
            let line = if w.waiting == 1 { "Eine vielversprechende wird noch geprüft.".to_string() } else { format!("{} vielversprechende werden noch geprüft.", say::count(w.waiting)) };
            b.child(div().text_size(px(12.5)).text_color(c(DIM)).child(line))
        })
        .when_some(w.sweep.filter(|_| w.active), |b, x| {
            let line = format!("Geht alles durch, was in deiner Nähe schon steht: {} von {} Bundesländern, {} Anzeigen gelesen.", x.places - x.left, x.places, say::count(x.read));
            b.child(div().text_size(px(12.5)).text_color(c(DIM)).child(line))
        })
        .when_some(w.error.clone(), |b, e| b.child(div().text_color(c(RED)).child(e)))
        .when(w.learning && w.error.is_none(), |b| b.child(div().text_size(px(12.5)).text_color(c(DIM)).child("Lernt noch die Preise. Einschätzungen sind unsicher.")))
}

impl Render for Main {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.arrange(cx);
        self.fill_message(window, cx);
        // a field that had the keyboard is gone: the shortcuts get it back
        if window.focused(cx).is_none() {
            self.focus.focus(window, cx);
        }
        let s = self.store.read(cx);
        let known = s.state.is_some();
        let none = s.state.as_ref().is_some_and(|s| s.watches.is_empty());
        let pane = |b: Div| b.flex_1().min_w_0().h_full();
        let body = div().flex_1().min_h_0().flex().map(|b| {
            if let Some(settings) = self.settings.clone() {
                return b.child(self.side(cx)).child(pane(div()).child(settings));
            }
            if !known {
                return b.child(self.first(cx));
            }
            if none {
                return b.child(self.side(cx)).map(|b| match self.search.clone() {
                    Some(form) => b.child(pane(div()).child(form)),
                    None => b.child(self.none_yet(cx)),
                });
            }
            let wide = (window.viewport_size().width * 0.36).clamp(px(368.), px(600.));
            let list = self.list(window, cx);
            b.child(self.side(cx))
                .child(div().w(wide).flex_none().h_full().flex().flex_col().border_r_1().border_color(c(LINE)).child(self.head(cx)).children(self.best(cx)).child(list))
                .child(match self.search.clone() {
                    Some(form) => pane(div()).child(form),
                    None => pane(div()).child(self.deal(cx)),
                })
        });
        let toast = self.toast.clone();
        div()
            .size_full()
            .relative()
            .flex()
            .flex_col()
            .bg(c(GROUND))
            .text_color(c(BONE))
            .text_size(px(14.))
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::key))
            .child(self.title_bar(cx))
            .child(body)
            .when_some(toast, |b, (text, back)| {
                b.child(
                    div().absolute().bottom(px(18.)).left(px(244.)).right(px(18.)).flex().child(
                        div()
                            .occlude()
                            .flex()
                            .items_center()
                            .gap(px(14.))
                            .max_w(px(620.))
                            .px(px(16.))
                            .py(px(10.))
                            .rounded(px(7.))
                            .bg(c(RAISED))
                            .border_1()
                            .border_color(c(LINE_2))
                            .shadow_lg()
                            .child(div().min_w_0().child(text))
                            .when_some(back, |b, (id, status)| {
                                b.child(div().id("undo").cursor_pointer().text_color(c(BLUE)).child("Rückgängig").on_click(cx.listener(move |m, _, _, cx| {
                                    m.toast = None;
                                    m.set_status(id, &status, true, cx);
                                    m.load(cx);
                                    cx.notify();
                                })))
                            }),
                    ),
                )
            })
    }
}

impl Focusable for Main {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

#[cfg(test)]
#[path = "tests.rs"]
mod tests;
