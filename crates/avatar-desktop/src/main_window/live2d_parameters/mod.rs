//! Grouped manual parameter inspector with draggable native sliders.

mod slider;

use avatar_core::{Live2DTrackingMode, live2d::PARAM_DEFINITIONS};
use nsh_core::prelude::*;

use super::live2d_inspector::l2d_pill_button;
use super::{WorkbenchSignals, widgets::*};
use crate::core::AppController;

pub(super) fn params_tab(controller: AppController, ui: WorkbenchSignals) -> impl IntoElement {
    let groups = [
        ("head", "头部"),
        ("eyes", "眼部"),
        ("brows", "眉毛"),
        ("mouth", "嘴部"),
        ("body", "身体"),
    ];
    let undo = controller.clone();
    let redo = controller.clone();
    view()
        .flex()
        .flex_col()
        .w_full()
        .gap(px(8.0))
        .child(
            view()
                .flex()
                .flex_row()
                .gap(px(6.0))
                .child(action_button("撤销", move || {
                    undo.undo_parameter_edit();
                }))
                .child(action_button("重做", move || {
                    redo.redo_parameter_edit();
                })),
        )
        .children(
            groups
                .into_iter()
                .map(move |(group, label)| parameter_group(controller.clone(), ui, group, label)),
        )
}

fn parameter_group(
    controller: AppController,
    ui: WorkbenchSignals,
    group: &'static str,
    label: &'static str,
) -> impl IntoElement {
    let expanded = signal(true);
    let reset_ctrl = controller.clone();
    let head_ctrl = controller.clone();
    view()
        .flex()
        .flex_col()
        .w_full()
        .rounded(px(6.0))
        .border(px(1.0))
        .border_color(rgb(L2D_BORDER))
        .bg(rgb(L2D_BG_CARD))
        .overflow_hidden()
        .child(
            view()
                .flex()
                .flex_row()
                .w_full()
                .h(px(30.0))
                .px(px(9.0))
                .items_center()
                .gap(px(8.0))
                .bg(rgb(L2D_BG_TAB_TRACK))
                .child(
                    view()
                        .flex_1()
                        .h_full()
                        .items_center()
                        .cursor_pointer()
                        .on_press(move || expanded.update(|v| *v = !*v))
                        .child(
                            text(label)
                                .text_sm()
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(rgb(TEXT_PRIMARY)),
                        ),
                )
                .child(action_button("重置", move || {
                    enter_manual(&reset_ctrl, ui);
                    reset_ctrl.reset_live2d_param_group(group);
                    if group == "body" {
                        ui.live2d_hand_l.set(0);
                        ui.live2d_hand_r.set(0);
                    }
                    ui.live2d_param_rev.update(|n| *n = n.wrapping_add(1));
                }))
                .child(
                    view()
                        .cursor_pointer()
                        .px(px(5.0))
                        .on_press(move || expanded.update(|v| *v = !*v))
                        .child(
                            text(move || {
                                SharedString::from(if expanded.get() { "⌃" } else { "⌄" })
                            })
                            .text_xs()
                            .text_color(rgb(TEXT_MUTED)),
                        ),
                ),
        )
        .child(when(
            move || expanded.get(),
            move || {
                let head_ctrl = head_ctrl.clone();
                view()
                    .flex()
                    .flex_col()
                    .w_full()
                    .p(px(10.0))
                    .gap(px(9.0))
                    .child(when(
                        move || group == "head",
                        move || {
                            let c = head_ctrl.clone();
                            l2d_pill_button(
                                move || {
                                    SharedString::from(if ui.live2d_head9axis.get() {
                                        "头部九轴：开"
                                    } else {
                                        "头部九轴：关"
                                    })
                                },
                                move || ui.live2d_head9axis.get(),
                                move || ui.live2d_head9axis.set(c.toggle_live2d_head9axis()),
                            )
                            .w_full()
                        },
                    ))
                    .children(
                        PARAM_DEFINITIONS
                            .iter()
                            .filter(move |d| !d.read_only_physics && d.group == group)
                            .map({
                                let c = controller.clone();
                                move |def| slider::parameter_slider(c.clone(), ui, def)
                            }),
                    )
            },
        ))
}

pub(super) fn enter_manual(controller: &AppController, ui: WorkbenchSignals) {
    if ui.live2d_mode.get() != Live2DTrackingMode::Manual {
        controller.set_live2d_tracking_mode(Live2DTrackingMode::Manual);
        ui.live2d_mode.set(Live2DTrackingMode::Manual);
    }
}
