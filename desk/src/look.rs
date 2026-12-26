//! Colours and the small parts everything is made of: the page in `web/` set the tone.

use std::sync::{Arc, LazyLock};

use gpui_kit::component::{Theme, ThemeMode};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

pub const GROUND: u32 = 0x08090b;
pub const PANEL: u32 = 0x0e1012;
pub const RAISED: u32 = 0x15181b;
pub const HOVER: u32 = 0x1a1e22;
pub const LINE: u32 = 0x22262b;
pub const LINE_2: u32 = 0x30353c;
pub const BONE: u32 = 0xe9e6dd;
pub const SOFT: u32 = 0xb9b8b2;
pub const DIM: u32 = 0x8d9095;
pub const RED: u32 = 0xe0685c;
pub const AMBER: u32 = 0xd6a552;
pub const PETROL: u32 = 0x3fc7b2;
pub const BLUE: u32 = 0x6f97ff;
pub const VIOLET: u32 = 0xab86f7;

pub const MONO: &str = "Magpie Mono";

pub fn c(hex: u32) -> Hsla {
    rgb(hex).into()
}

pub static LOGO: LazyLock<Arc<Image>> =
    LazyLock::new(|| Arc::new(Image::from_bytes(ImageFormat::Png, include_bytes!("../assets/magpie-64.png").to_vec())));

pub fn dress(cx: &mut App) {
    let _ = cx.text_system().add_fonts(vec![
        include_bytes!("../assets/mono-regular.ttf").as_slice().into(),
        include_bytes!("../assets/mono-medium.ttf").as_slice().into(),
    ]);
    Theme::change(ThemeMode::Dark, None, cx);
    Theme::update(cx, |t| {
        t.font_family = "Segoe UI Variable Text".into();
        t.mono_font_family = MONO.into();
        t.font_size = px(14.);
        t.radius = px(5.);
        let k = &mut t.colors;
        k.background = c(GROUND);
        k.foreground = c(BONE);
        k.border = c(LINE);
        k.input = c(LINE_2);
        k.ring = c(BLUE);
        k.caret = c(BONE);
        k.selection = c(0x35508f);
        k.muted = c(RAISED);
        k.muted_foreground = c(DIM);
        k.popover = c(RAISED);
        k.popover_foreground = c(BONE);
        k.primary = c(BONE);
        k.primary_foreground = c(GROUND);
        k.switch = c(LINE_2);
        k.title_bar = c(PANEL);
        k.title_bar_border = c(LINE);
        k.scrollbar = c(GROUND).opacity(0.);
        k.scrollbar_thumb = c(LINE_2);
        k.scrollbar_thumb_hover = c(DIM);
    });
}

pub fn icon(name: &'static str, size: f32, color: u32) -> Svg {
    svg().path(SharedString::from(format!("icons/{name}.svg"))).size(px(size)).flex_none().text_color(c(color))
}

pub fn mono() -> Div {
    div().font_family(MONO)
}

/// A small caption in the quiet type.
pub fn small(text: impl Into<SharedString>) -> Div {
    mono().text_size(px(11.5)).text_color(c(DIM)).child(text.into())
}

pub fn heading(text: impl Into<SharedString>) -> Div {
    div().text_size(px(12.5)).font_weight(FontWeight::SEMIBOLD).text_color(c(SOFT)).child(text.into())
}

#[derive(Clone, Copy, PartialEq)]
pub enum Kind {
    Main,
    Plain,
    Quiet,
    Danger,
}

pub fn button(id: impl Into<ElementId>, kind: Kind, sign: Option<&'static str>, text: impl Into<SharedString>) -> Stateful<Div> {
    let text: SharedString = text.into();
    let ink = match kind {
        Kind::Main => GROUND,
        Kind::Danger => RED,
        _ => BONE,
    };
    div()
        .id(id)
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .gap(px(7.))
        .h(px(33.))
        .px(px(12.))
        .rounded(px(5.))
        .cursor_pointer()
        .text_size(px(13.5))
        .text_color(c(ink))
        .whitespace_nowrap()
        .border_1()
        .map(|b| match kind {
            Kind::Main => b.bg(c(BONE)).border_color(c(BONE)).font_weight(FontWeight::SEMIBOLD).hover(|s| s.bg(c(0xffffff))),
            Kind::Plain => b.bg(c(RAISED)).border_color(c(LINE_2)).hover(|s| s.bg(c(HOVER))),
            Kind::Danger => b.bg(c(RAISED)).border_color(c(RED).opacity(0.45)).hover(|s| s.bg(c(HOVER))),
            Kind::Quiet => b.border_color(transparent_black()).hover(|s| s.bg(c(HOVER))),
        })
        .active(|s| s.opacity(0.8))
        .when_some(sign, |b, n| b.child(icon(n, 15., ink)))
        .when(!text.is_empty(), |b| b.child(text))
}

/// One of a few choices side by side.
pub fn choice(id: impl Into<ElementId>, on: bool) -> Stateful<Div> {
    div()
        .id(id)
        .flex()
        .items_center()
        .justify_center()
        .gap(px(6.))
        .h(px(27.))
        .px(px(10.))
        .rounded(px(4.))
        .border_1()
        .cursor_pointer()
        .whitespace_nowrap()
        .text_size(px(13.))
        .map(|b| if on { b.bg(c(RAISED)).border_color(c(LINE_2)).text_color(c(BONE)) } else { b.border_color(transparent_black()).text_color(c(DIM)).hover(|s| s.text_color(c(BONE))) })
}

pub fn choices() -> Div {
    div().flex().flex_none().gap(px(2.)).p(px(2.)).rounded(px(6.)).border_1().border_color(c(LINE)).bg(c(0x090a0c))
}

/// The light on a magpie's wing: petrol, blue, violet.
pub fn sheen(upright: bool) -> Div {
    let (angle, bar) = if upright { (180., div().flex().flex_col()) } else { (90., div().flex()) };
    let half = |a: u32, b: u32| div().flex_1().bg(linear_gradient(angle, linear_color_stop(c(a), 0.), linear_color_stop(c(b), 1.)));
    bar.overflow_hidden().child(half(PETROL, BLUE)).child(half(BLUE, VIOLET))
}

pub fn grade_ink(grade: &str) -> u32 {
    match grade {
        "krass" => PETROL,
        "gut" => BLUE,
        "ok" => SOFT,
        _ => DIM,
    }
}

/// A picture in a box of its size, or a quiet sign while there is none.
pub fn photo(image: Option<Arc<Image>>, fit: ObjectFit) -> Div {
    let place = div().flex().flex_none().items_center().justify_center().overflow_hidden().rounded(px(5.)).bg(c(RAISED));
    match image {
        Some(i) => place.child(img(i).size_full().object_fit(fit)),
        None => place.child(icon("image", 18., LINE_2)),
    }
}
