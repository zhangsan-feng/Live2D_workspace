//! Visual hierarchy shared by the parameter authoring subpanels.
use super::*;

#[derive(Clone, Copy)]
pub(super) enum SectionTone {
    Preview,
    Custom,
    Keyforms,
}

impl SectionTone {
    fn palette(self) -> (u32, u32, u32) {
        match self {
            Self::Preview => (0xe8effc, 0x31569a, 0xd4e0f4),
            Self::Custom => (0xe7f2ed, 0x31674e, 0xd5e6dc),
            Self::Keyforms => (0xeee9f8, 0x664599, 0xe0d7ef),
        }
    }
}

pub(super) fn section(title: &'static str, tone: SectionTone, content: impl IntoElement) -> View {
    let (fill, ink, border) = tone.palette();
    view()
        .flex()
        .flex_col()
        .w_full()
        .min_w(px(0.0))
        .rounded(px(6.0))
        .border(px(1.0))
        .border_color(rgb(border))
        .bg(rgb(L2D_BG_CONTROL))
        .overflow_hidden()
        .child(
            view().w_full().px(px(8.0)).py(px(5.0)).bg(rgb(fill)).child(
                text(title)
                    .text_xs()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(rgb(ink)),
            ),
        )
        .child(
            view()
                .flex()
                .flex_col()
                .min_w(px(0.0))
                .w_full()
                .p(px(6.0))
                .child(content),
        )
}

pub(super) fn inset() -> View {
    view()
        .flex()
        .flex_col()
        .gap(px(5.0))
        .w_full()
        .min_w(px(0.0))
        .rounded(px(5.0))
        .border(px(1.0))
        .border_color(rgb(L2D_BORDER_SOFT))
        .bg(rgb(L2D_BG_CARD))
        .p(px(6.0))
}

#[derive(Clone, Copy)]
enum ButtonTone {
    Primary,
    Secondary,
    Danger,
}

fn button(label: impl Into<SharedString>, tone: ButtonTone, click: impl Fn() + 'static) -> View {
    let (fill, ink, border, hover) = match tone {
        ButtonTone::Primary => (0x2557d6, 0xffffff, 0x2557d6, 0x1e49ba),
        ButtonTone::Secondary => (0xffffff, L2D_TEXT_SECONDARY, L2D_BORDER, L2D_BG_HOVER),
        ButtonTone::Danger => (0xfff8f7, 0xa44841, 0xe9cdca, 0xfbe9e6),
    };
    let label = label.into();
    view()
        .flex()
        .flex_row()
        .items_center()
        .justify_center()
        .min_w(px(0.0))
        .min_h(px(24.0))
        .px(px(6.0))
        .py(px(3.0))
        .rounded(px(4.0))
        .bg(rgb(fill))
        .border(px(1.0))
        .border_color(rgb(border))
        .cursor_pointer()
        .hover(move |s| s.bg(rgb(hover)))
        .on_press(move || click())
        .child(text(label).text_xs().text_color(rgb(ink)).truncate())
}

pub(super) fn primary(label: impl Into<SharedString>, click: impl Fn() + 'static) -> View {
    button(label, ButtonTone::Primary, click)
}

pub(super) fn secondary(label: impl Into<SharedString>, click: impl Fn() + 'static) -> View {
    button(label, ButtonTone::Secondary, click)
}

pub(super) fn danger(label: impl Into<SharedString>, click: impl Fn() + 'static) -> View {
    button(label, ButtonTone::Danger, click)
}

/// Compact disclosure with clear closed/open state, not an action styled as a heading.
pub(super) fn disclosure(label: &'static str, open: Signal<bool>) -> View {
    view()
        .flex()
        .flex_row()
        .items_center()
        .gap(px(4.0))
        .min_h(px(24.0))
        .px(px(6.0))
        .py(px(3.0))
        .rounded(px(4.0))
        .border(px(1.0))
        .border_color(rgb(L2D_BORDER))
        .bg(move || rgb(if open.get() { L2D_BG_TAB_TRACK } else { 0xffffff }))
        .cursor_pointer()
        .hover(|s| s.bg(rgb(L2D_BG_HOVER)))
        .on_press(move || open.update(|v| *v = !*v))
        .child(
            text(move || if open.get() { "▾" } else { "▸" })
                .text_xs()
                .text_color(rgb(L2D_TEXT_MUTED)),
        )
        .child(
            text(label)
                .flex_1()
                .truncate()
                .text_xs()
                .text_color(rgb(L2D_TEXT_SECONDARY)),
        )
}

pub(super) fn subsection(label: &'static str) -> View {
    view().w_full().py(px(2.0)).child(
        text(label)
            .text_xs()
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(rgb(L2D_TEXT_SECONDARY)),
    )
}
