//! Right inspector: parameters, layer visibility, physics and motion editing.

use nsh_core::prelude::*;

use super::{
    WorkbenchSignals, live2d_inspector_tabs, live2d_layers_tab, live2d_parameters, widgets::*,
};
use crate::core::AppController;

const INSPECTOR_WIDTH: f32 = 304.0;

/// Active top tab in the 2D right inspector.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
pub enum Live2DInspectorTab {
    #[default]
    #[serde(alias = "Expression")]
    Params,
    Physics,
    Layers,
    Motion,
    Bones,
}

/// Right-side 2D Live2D inspector panel matching the reference studio layout.
pub fn inspector(controller: AppController, ui: WorkbenchSignals) -> impl IntoElement {
    let motion_ctrl = controller.clone();
    let params_ctrl = controller.clone();
    let phys_ctrl = controller.clone();
    let layer_ctrl = controller;
    let bone_ctrl = layer_ctrl.clone();

    view()
        .flex()
        .flex_col()
        .flex_none()
        .w(px(INSPECTOR_WIDTH))
        .h_full()
        .min_h(px(0.0))
        .bg(rgb(L2D_BG_SIDEBAR))
        .border_l(px(1.0))
        .border_color(rgb(L2D_BORDER))
        .overflow_hidden()
        .child(top_tab_bar(ui))
        .child(
            scroll().flex_1().w_full().min_h(px(0.0)).child(
                view()
                    .flex()
                    .flex_col()
                    .w_full()
                    .p(px(12.0))
                    .gap(px(10.0))
                    .child(when(
                        move || ui.live2d_inspector_tab.get() == Live2DInspectorTab::Motion,
                        move || live2d_inspector_tabs::motion_tab(motion_ctrl.clone(), ui),
                    ))
                    .child(when(
                        move || ui.live2d_inspector_tab.get() == Live2DInspectorTab::Params,
                        move || live2d_parameters::params_tab(params_ctrl.clone(), ui),
                    ))
                    .child(when(
                        move || ui.live2d_inspector_tab.get() == Live2DInspectorTab::Physics,
                        move || live2d_inspector_tabs::physics_tab(phys_ctrl.clone(), ui),
                    ))
                    .child(when(
                        move || ui.live2d_inspector_tab.get() == Live2DInspectorTab::Layers,
                        move || live2d_layers_tab::layers_tab(layer_ctrl.clone(), ui),
                    ))
                    .child(when(
                        move || ui.live2d_inspector_tab.get() == Live2DInspectorTab::Bones,
                        move || super::live2d_bones::tab(bone_ctrl.clone(), ui),
                    )),
            ),
        )
}

fn top_tab_bar(ui: WorkbenchSignals) -> impl IntoElement {
    let tabs: [(&'static str, Live2DInspectorTab); 5] = [
        ("骨骼", Live2DInspectorTab::Bones),
        ("参数", Live2DInspectorTab::Params),
        ("图层", Live2DInspectorTab::Layers),
        ("物理", Live2DInspectorTab::Physics),
        ("动作", Live2DInspectorTab::Motion),
    ];

    view()
        .flex()
        .flex_row()
        .flex_none()
        .w_full()
        .px(px(12.0))
        .py(px(10.0))
        .bg(rgb(L2D_BG_SIDEBAR))
        .border_b(px(1.0))
        .border_color(rgb(L2D_BORDER_SOFT))
        .child(
            view()
                .flex()
                .flex_row()
                .w_full()
                .p(px(3.0))
                .gap(px(2.0))
                .rounded(px(L2D_CONTROL_RADIUS))
                .bg(rgb(L2D_BG_TAB_TRACK))
                .children(tabs.into_iter().map(|(label, tab)| {
                    view()
                        .flex()
                        .flex_1()
                        .py(px(6.0))
                        .rounded(px(L2D_CONTROL_RADIUS))
                        .items_center()
                        .justify_center()
                        .cursor_pointer()
                        .bg(move || {
                            rgb(if ui.live2d_inspector_tab.get() == tab {
                                L2D_ACCENT_SOFT
                            } else {
                                L2D_BG_TAB_TRACK
                            })
                        })
                        .hover(|s| s.bg(rgb(L2D_BG_HOVER)))
                        .on_press(move || ui.live2d_inspector_tab.set(tab))
                        .child(
                            text(label)
                                .text_xs()
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(move || {
                                    rgb(if ui.live2d_inspector_tab.get() == tab {
                                        L2D_ACCENT_TEXT
                                    } else {
                                        L2D_TEXT_SECONDARY
                                    })
                                }),
                        )
                        .into_element()
                })),
        )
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
