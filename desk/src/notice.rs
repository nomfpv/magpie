//! The small window in the corner when a deal turns up. Windows' own notifications need Explorer; this one
//! always comes, shows the picture and the price, and never takes the keyboard.

use std::time::Duration;

use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::api::Deal;
use crate::look::*;
use crate::store::Store;
use crate::{Desk, say};

const WIDTH: f32 = 392.;
const ROW: f32 = 92.;
const HEAD: f32 = 34.;
const MOST: usize = 3;
const STAYS: u32 = 14;

pub struct Notice {
    store: Entity<Store>,
    pub deals: Vec<Deal>,
    left: u32,
    under: bool,
}

/// Shows them, together with the ones still on screen.
pub fn show(mut deals: Vec<Deal>, cx: &mut App) {
    let store = Desk::get(cx).store.clone();
    if let Some(old) = Desk::get_mut(cx).notice.take() {
        let kept = old.update(cx, |n, window, _| {
            window.remove_window();
            std::mem::take(&mut n.deals)
        });
        for d in kept.unwrap_or_default() {
            if !deals.iter().any(|x| x.id == d.id) {
                deals.push(d);
            }
        }
    }
    if deals.is_empty() {
        return;
    }
    deals.sort_by(|a, b| b.score.unwrap_or(0.).total_cmp(&a.score.unwrap_or(0.)));
    let height = HEAD + ROW * deals.len().min(MOST) as f32 + 8.;
    let Some(display) = cx.primary_display() else { return };
    let free = display.visible_bounds();
    let size = size(px(WIDTH), px(height));
    let origin = point(free.right() - size.width - px(16.), free.bottom() - size.height - px(16.));
    let options = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(Bounds { origin, size })),
        titlebar: None,
        focus: false,
        show: true,
        kind: WindowKind::PopUp,
        is_movable: false,
        is_resizable: false,
        is_minimizable: false,
        display_id: Some(display.id()),
        window_background: WindowBackgroundAppearance::Transparent,
        app_id: Some("nomfpv.magpie".into()),
        ..Default::default()
    };
    let window = cx.open_window(options, |window, cx| {
        cx.new(|cx| {
            cx.observe(&store, |_, _, cx| cx.notify()).detach();
            cx.spawn_in(window, async move |this, cx| {
                loop {
                    cx.background_executor().timer(Duration::from_secs(1)).await;
                    let gone = this.update_in(cx, |n: &mut Notice, window, _| {
                        // it waits while the pointer is on it
                        n.left = if n.under { n.left.max(4) } else { n.left.saturating_sub(1) };
                        if n.left == 0 {
                            window.remove_window();
                        }
                        n.left == 0
                    });
                    if gone.unwrap_or(true) {
                        break;
                    }
                }
            })
            .detach();
            Notice { store, deals, left: STAYS, under: false }
        })
    });
    Desk::get_mut(cx).notice = window.ok();
}

impl Notice {
    fn row(&mut self, d: Deal, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let pic = self.store.update(cx, |s, cx| s.picture(d.picture(false), cx));
        let shines = matches!(d.sheen(), "krass" | "gut");
        let id = d.id;
        div()
            .id(("deal", id as u64))
            .h(px(ROW))
            .flex()
            .items_center()
            .gap(px(12.))
            .px(px(12.))
            .cursor_pointer()
            .border_t_1()
            .border_color(c(LINE))
            .hover(|s| s.bg(c(HOVER)))
            .on_click(cx.listener(move |_, _, window, cx| {
                window.remove_window();
                cx.defer(move |cx| crate::open(Some(id), cx));
            }))
            .child(photo(pic, ObjectFit::Cover).w(px(84.)).h(px(66.)))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(px(3.))
                    .child(div().truncate().text_size(px(14.)).font_weight(FontWeight::SEMIBOLD).child(d.title.clone()))
                    .child(
                        div()
                            .flex()
                            .items_baseline()
                            .gap(px(8.))
                            .child(mono().text_size(px(17.)).font_weight(FontWeight::MEDIUM).child(say::price(&d)))
                            .when_some(d.off.filter(|_| !d.free), |b, off| b.child(mono().text_size(px(13.)).text_color(c(grade_ink(d.sheen()))).child(say::off(off))))
                            .when_some(d.fair, |b, fair| b.child(small(format!("statt {}", say::eur(fair))))),
                    )
                    .child(small(say::place(&d)).truncate()),
            )
            .when(shines, |b| b.child(sheen(true).w(px(3.)).h(px(66.)).rounded(px(2.))))
    }
}

impl Render for Notice {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let n = self.deals.len();
        let title = match (n, self.deals.first()) {
            (1, Some(d)) if !d.model.is_empty() => d.model.clone(),
            (1, _) => "Neuer Deal".into(),
            _ => format!("{n} neue Deals"),
        };
        let rows: Vec<_> = self.deals.iter().take(MOST).cloned().collect::<Vec<_>>().into_iter().map(|d| self.row(d, cx).into_any_element()).collect();
        div()
            .id("notice")
            .size_full()
            .flex()
            .flex_col()
            .overflow_hidden()
            .rounded(px(9.))
            .bg(c(PANEL))
            .border_1()
            .border_color(c(LINE_2))
            .font_family("Segoe UI Variable Text")
            .text_color(c(BONE))
            .on_hover(cx.listener(|n, under: &bool, _, _| n.under = *under))
            .child(
                div()
                    .h(px(HEAD))
                    .flex_none()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .pl(px(12.))
                    .pr(px(6.))
                    .child(img(LOGO.clone()).size(px(16.)).rounded(px(3.)))
                    .child(div().flex_1().text_size(px(12.5)).text_color(c(SOFT)).child(title))
                    .child(
                        div()
                            .id("close")
                            .size(px(24.))
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded(px(4.))
                            .cursor_pointer()
                            .hover(|s| s.bg(c(HOVER)))
                            .child(icon("x", 14., DIM))
                            .on_click(|_, window, _| window.remove_window()),
                    ),
            )
            .children(rows)
    }
}
