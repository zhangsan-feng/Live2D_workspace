//! Reusable studio controls shared by the main and settings windows.

use nsh_core::desktop::{TitleBarControls, TitleBarOptions, TitleBarStyle, WindowControl};
use nsh_core::prelude::*;

pub(crate) use crate::theme::*;

pub fn control_box() -> View {
    view()
        .rounded(px(CONTROL_RADIUS))
        .bg(rgb(BG_CARD))
        .px(px(6.0))
        .py(px(2.0))
        .items_center()
        .justify_center()
}

pub fn action_button(label: &'static str, on_click: impl Fn() + 'static) -> impl IntoElement {
    control_box()
        .hover(|style| style.bg(rgb(BG_HOVER)))
        .active(|style| style.bg(rgb(BG_PRESSED)))
        .on_press(move || on_click())
        .child(text(label).text_xs().text_color(rgb(TEXT_PRIMARY)))
}

#[allow(dead_code)]
pub fn reactive_button(
    label: impl Fn() -> SharedString + 'static,
    on_click: impl Fn() + 'static,
) -> impl IntoElement {
    control_box()
        .hover(|style| style.bg(rgb(BG_HOVER)))
        .active(|style| style.bg(rgb(BG_PRESSED)))
        .on_press(move || on_click())
        .child(text(label).text_xs().text_color(rgb(TEXT_PRIMARY)))
}

pub fn state_button(
    label: impl Fn() -> SharedString + 'static,
    selected: impl Fn() -> bool + 'static,
    on_click: impl Fn() + 'static,
) -> impl IntoElement {
    control_box()
        .bg(move || rgb(if selected() { BG_ACCENT } else { BG_CARD }))
        .hover(|style| style.bg(rgb(BG_HOVER)))
        .on_press(move || on_click())
        .child(text(label).text_xs().text_color(rgb(TEXT_PRIMARY)))
}

pub fn title_bar_options() -> TitleBarOptions {
    let mut options = TitleBarOptions::default();
    options.style = TitleBarStyle::Hidden;
    options.height = Some(px(TITLE_HEIGHT));
    options.controls = TitleBarControls::App;
    options
}

pub fn caption_button(glyph: &'static str, control: WindowControl) -> impl IntoElement {
    let hover = if control == WindowControl::Close {
        BG_DANGER
    } else {
        BG_HOVER
    };
    view()
        .w(px(44.0))
        .h_full()
        .items_center()
        .justify_center()
        .window_control(control)
        .hover(move |style| style.bg(rgb(hover)))
        .child(
            text(glyph)
                .text_sm()
                .font_weight(FontWeight::MEDIUM)
                .text_color(rgb(TEXT_PRIMARY)),
        )
}
