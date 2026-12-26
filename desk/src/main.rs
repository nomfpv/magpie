//! magpie as a window of its own: a native client for the server that does the looking.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod api;
mod config;
mod form;
mod look;
mod notice;
mod say;
mod store;
mod view;
mod win;

use futures::StreamExt as _;
use gpui_kit::component::{Root, TitleBar};
use gpui_kit::*;

use store::{Event, Store};

/// What the whole program shares.
pub struct Desk {
    pub store: Entity<Store>,
    main: Option<(AnyWindowHandle, WeakEntity<view::Main>)>,
    notice: Option<WindowHandle<notice::Notice>>,
    /// Turned up while a game filled the screen.
    waiting: Vec<api::Deal>,
    #[cfg(windows)]
    tray: Option<tray_icon::TrayIcon>,
}

impl Global for Desk {}

impl Desk {
    pub fn get(cx: &App) -> &Desk {
        cx.global::<Desk>()
    }
    pub fn get_mut(cx: &mut App) -> &mut Desk {
        cx.global_mut::<Desk>()
    }
}

/// Brings the window to the front, or opens it, and shows that deal.
pub fn open(deal: Option<i64>, cx: &mut App) {
    if let Some((window, main)) = Desk::get(cx).main.clone() {
        let there = window.update(cx, |_, window, cx| {
            window.activate_window();
            let _ = main.update(cx, |m, cx| m.show(deal, cx));
        });
        if there.is_ok() {
            return cx.activate(true);
        }
    }
    let store = Desk::get(cx).store.clone();
    let (width, height) = (store.read(cx).config.width.max(980.), store.read(cx).config.height.max(560.));
    let options = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(Bounds::centered(None, size(px(width), px(height)), cx))),
        window_min_size: Some(size(px(980.), px(560.))),
        app_id: Some("nomfpv.magpie".into()),
        titlebar: Some(TitlebarOptions { title: Some("magpie".into()), ..TitleBar::title_bar_options() }),
        ..TitleBar::window_options()
    };
    let mut view = None;
    let opened = cx.open_window(options, |window, cx| {
        let main = cx.new(|cx| view::Main::new(store.clone(), deal, window, cx));
        view = Some(main.downgrade());
        cx.new(|cx| Root::new(main, window, cx))
    });
    let (Ok(window), Some(view)) = (opened, view) else {
        eprintln!("the window could not be opened");
        return cx.quit();
    };
    Desk::get_mut(cx).main = Some((window.into(), view));
    store.update(cx, |s, cx| {
        s.watched = true;
        s.ask(cx);
    });
    cx.activate(true);
}

fn main() {
    let quiet = std::env::args().any(|a| a == "--tray");
    if win::already_here() {
        return;
    }
    let (calls, mut heard) = futures::channel::mpsc::unbounded();
    gpui_kit::application().with_quit_mode(QuitMode::Explicit).with_assets(gpui_kit::assets::AllAssets).run(move |cx| {
        gpui_kit::init(cx);
        look::dress(cx);
        win::listen(calls.clone());
        let store = cx.new(|cx| Store::new(config::Config::load(), cx));
        cx.set_global(Desk {
            store: store.clone(),
            main: None,
            notice: None,
            waiting: Vec::new(),
            #[cfg(windows)]
            tray: win::tray(calls.clone()),
        });
        cx.subscribe(&store, |store, event, cx| {
            if let Event::News(deals) = event
                && store.read(cx).config.popups
            {
                Desk::get_mut(cx).waiting.extend(deals.iter().cloned());
                tell(cx);
            }
        })
        .detach();
        // the tray may come later than we do, a game may end
        cx.spawn(async move |cx| {
            loop {
                cx.background_executor().timer(std::time::Duration::from_secs(15)).await;
                cx.update(|cx| {
                    #[cfg(windows)]
                    if Desk::get(cx).tray.is_none() {
                        Desk::get_mut(cx).tray = win::tray(calls.clone());
                    }
                    tell(cx);
                });
            }
        })
        .detach();
        cx.spawn(async move |cx| {
            while let Some(call) = heard.next().await {
                cx.update(|cx| match call {
                    win::Call::Show => open(None, cx),
                    win::Call::Quit => cx.quit(),
                });
            }
        })
        .detach();
        cx.on_window_closed(|cx, id| {
            let desk = Desk::get_mut(cx);
            if desk.main.as_ref().is_some_and(|(w, _)| w.window_id() == id) {
                desk.main = None;
                let store = desk.store.clone();
                store.update(cx, |s, _| {
                    s.watched = false;
                    s.config.save();
                });
                // nothing left to come back through
                #[cfg(windows)]
                if Desk::get(cx).tray.is_none() {
                    cx.quit();
                }
                #[cfg(not(windows))]
                cx.quit();
            }
        })
        .detach();
        if !quiet {
            open(None, cx);
        }
    });
}

/// Shows what waits, unless a game or a film fills the screen.
fn tell(cx: &mut App) {
    if Desk::get(cx).waiting.is_empty() || win::busy() {
        return;
    }
    let deals = std::mem::take(&mut Desk::get_mut(cx).waiting);
    notice::show(deals, cx);
}
