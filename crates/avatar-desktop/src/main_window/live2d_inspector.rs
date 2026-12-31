//! Shared 2D inspector tab enum and reusable light-mode card/button primitives.

use nsh_core::prelude::*;

use super::widgets::*;

/// Active tab in the 2D right-dock Properties vertical rail.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
pub enum Live2DInspectorTab {
    #[default]
    Viewport,
    Tracking,
    Bones,
    Params,
    Layers,
    Physics,
    #[serde(alias = "Expression")]
    Motion,
    Pet,
}

impl Live2DInspectorTab {
    pub const ALL: &'static [Self] = &[
        Self::Viewport,
        Self::Tracking,
        Self::Layers,
        Self::Pet,
    ];

    pub fn unified(self) -> Self {
        match self {
            Self::Bones | Self::Params | Self::Physics | Self::Motion => Self::Layers,
            other => other,
        }
    }

    pub fn short_label(self) -> &'static str {
        match self {
            Self::Viewport => "视角",
            Self::Tracking => "面捕",
            Self::Bones => "骨骼",
            Self::Params => "参数",
            Self::Layers => "图层",
            Self::Physics => "物理",
            Self::Motion => "动作",
            Self::Pet => "输出",
        }
    }

    pub fn title(self) -> &'static str {
        match self {
            Self::Viewport => "视角与显示",
            Self::Tracking => "姿态 / 面捕",
            Self::Bones => "骨骼绑定",
            Self::Params => "参数调节",
            Self::Layers => "图层与贴图",
            Self::Physics => "物理与光照",
            Self::Motion => "动作与表情",
            Self::Pet => "桌宠与 OBS 输出",
        }
    }
}

pub(crate) fn l2d_card(title: &'static str) -> View {
    view()
        .flex()
        .flex_col()
        .w_full()
        .p(px(12.0))
        .gap(px(10.0))
        .rounded(px(6.0))
        .bg(rgb(L2D_BG_CARD))
        .border(px(1.0))
        .border_color(rgb(L2D_BORDER_SOFT))
        .child(
            text(title)
                .text_xs()
                .font_weight(FontWeight::MEDIUM)
                .text_color(rgb(L2D_TEXT_SECONDARY)),
        )
}

pub(crate) fn l2d_pill_button(
    label: impl Fn() -> SharedString + 'static,
    selected: impl Fn() -> bool + Clone + 'static,
    on_click: impl Fn() + 'static,
) -> View {
    let sel_bg = selected.clone();
    let sel_border = selected.clone();
    let sel_text = selected;
    view()
        .flex()
        .px(px(10.0))
        .py(px(7.0))
        .rounded(px(4.0))
        .border(px(1.0))
        .items_center()
        .justify_center()
        .cursor_pointer()
        .bg(move || {
            rgb(if sel_bg() {
                L2D_ACCENT_SOFT
            } else {
                L2D_BG_CONTROL
            })
        })
        .border_color(move || {
            rgb(if sel_border() {
                L2D_ACCENT_BORDER
            } else {
                L2D_BORDER
            })
        })
        .hover(|s| s.bg(rgb(L2D_BG_HOVER)))
        .on_press(move || on_click())
        .child(
            text(label)
                .text_xs()
                .font_weight(FontWeight::MEDIUM)
                .text_color(move || {
                    rgb(if sel_text() {
                        L2D_ACCENT_TEXT
                    } else {
                        L2D_TEXT_PRIMARY
                    })
                }),
        )
}
