//! 3D-aligned right dock for the 2D Live2D workspace:
//! - Top resizable/collapsible Character Library (mirrors 3D Outliner)
//! - Bottom Properties editor with a left vertical tab rail (mirrors 3D Properties)

pub mod core;
mod pet_tab;
mod viewport_tab;

pub use core::{L2D_DOCK_GAP, L2D_SPLITTER_THICKNESS, Live2DDockSignals, Live2DResizeSplitter};

use avatar_core::Live2DTrackingMode;
use nsh_core::prelude::*;

use super::{
    WorkbenchSignals, face_tracking, live2d_bones, live2d_inspector::Live2DInspectorTab,
    live2d_inspector_tabs, live2d_layers_tab, live2d_parameters, live2d_sidebar, widgets::*,
};
use crate::core::AppController;

const RAIL_WIDTH: f32 = 42.0;
const DOCK_RADIUS: f32 = 8.0;

/// Vertical draggable divider between the 2D viewport and the right dock.
pub fn vertical_splitter(ui: WorkbenchSignals) -> impl IntoElement {
    let dock = ui.l2d_dock;
    view()
        .flex()
        .flex_none()
        .w(px(L2D_SPLITTER_THICKNESS))
        .h_full()
        .items_center()
        .justify_center()
        .cursor(Cursor::ColResize)
        .on_press_down(move |_: &PressEvent| {
            dock.start_resize(Live2DResizeSplitter::RightDock);
        })
        .child(
            view()
                .w(px(2.0))
                .h_full()
                .rounded(px(1.0))
                .bg(move || {
                    rgb(if dock.active_resize.get() == Some(Live2DResizeSplitter::RightDock) {
                        L2D_ACCENT
                    } else {
                        L2D_BG_SURFACE
                    })
                })
                .hover(|s| s.bg(rgb(L2D_ACCENT))),
        )
}

/// Horizontal draggable divider between the top Character Library and bottom Properties panel.
fn horizontal_splitter(ui: WorkbenchSignals) -> impl IntoElement {
    let dock = ui.l2d_dock;
    view()
        .flex()
        .flex_none()
        .w_full()
        .h(px(L2D_SPLITTER_THICKNESS))
        .items_center()
        .justify_center()
        .cursor(Cursor::RowResize)
        .on_press_down(move |_: &PressEvent| {
            dock.start_resize(Live2DResizeSplitter::Library);
        })
        .child(
            view()
                .w_full()
                .h(px(2.0))
                .rounded(px(1.0))
                .bg(move || {
                    rgb(if dock.active_resize.get() == Some(Live2DResizeSplitter::Library) {
                        L2D_ACCENT
                    } else {
                        L2D_BG_SURFACE
                    })
                })
                .hover(|s| s.bg(rgb(L2D_ACCENT))),
        )
}

/// 2D right column mirroring 3D's Outliner-above-Properties right dock.
pub fn right_dock(controller: AppController, ui: WorkbenchSignals) -> impl IntoElement {
    let library_ctrl = controller.clone();
    let props_ctrl = controller;
    let dock = ui.l2d_dock;

    view()
        .flex()
        .flex_row()
        .flex_none()
        .min_h(px(0.0))
        .child(when(
            move || ui.show_work_menu.get(),
            move || {
                view()
                    .flex()
                    .flex_col()
                    .flex_none()
                    .w(move || px(dock.right_dock_width.get()))
                    .min_h(px(0.0))
                    .overflow_hidden()
                    .child(
                        dock_frame()
                            .flex_none()
                            .w_full()
                            .h(move || {
                                px(if dock.library_expanded.get() {
                                    dock.library_height.get()
                                } else {
                                    32.0
                                })
                            })
                            .mb(move || {
                                px(if dock.library_expanded.get() {
                                    0.0
                                } else {
                                    L2D_DOCK_GAP
                                })
                            })
                            .child(live2d_sidebar::character_outliner_panel(
                                library_ctrl.clone(),
                                ui,
                            )),
                    )
                    .child(when(
                        move || dock.library_expanded.get(),
                        move || horizontal_splitter(ui),
                    ))
                    .child(
                        dock_frame()
                            .flex_1()
                            .w_full()
                            .min_h(px(180.0))
                            .child(properties_panel(props_ctrl.clone(), ui)),
                    )
            },
        ))
        .child(when(
            move || !ui.show_work_menu.get(),
            move || {
                dock_frame().w(px(30.0)).items_center().py(px(6.0)).child(
                    view()
                        .w(px(22.0))
                        .h(px(22.0))
                        .rounded(px(6.0))
                        .items_center()
                        .justify_center()
                        .cursor_pointer()
                        .bg(rgb(L2D_BG_PILL))
                        .hover(|s| s.bg(rgb(L2D_BG_HOVER)))
                        .on_press(move || {
                            ui.show_work_menu.set(true);
                        })
                        .child(text("◂").text_xs().text_color(rgb(L2D_TEXT_PRIMARY))),
                )
            },
        ))
}

fn dock_frame() -> View {
    view()
        .flex()
        .flex_col()
        .min_h(px(0.0))
        .rounded(px(DOCK_RADIUS))
        .bg(rgb(L2D_BG_CONTROL))
        .border(px(1.0))
        .border_color(rgb(L2D_BORDER))
        .overflow_hidden()
}

fn properties_panel(controller: AppController, ui: WorkbenchSignals) -> impl IntoElement {
    let crumb_ctrl = controller.clone();
    let vp_ctrl = controller.clone();
    let expr_ctrl = controller.clone();
    let track_ctrl = controller.clone();
    let bone_ctrl = controller.clone();
    let params_ctrl = controller.clone();
    let layer_ctrl = controller.clone();
    let phys_ctrl = controller.clone();
    let motion_ctrl = controller.clone();
    let pet_ctrl = controller;

    view()
        .flex()
        .flex_col()
        .flex_1()
        .w_full()
        .min_h(px(0.0))
        .overflow_hidden()
        // Properties header strip (mirrors 3D Properties header)
        .child(
            view()
                .flex()
                .flex_none()
                .flex_row()
                .w_full()
                .h(px(30.0))
                .px(px(8.0))
                .gap(px(6.0))
                .items_center()
                .justify_between()
                .bg(rgb(L2D_BG_CARD))
                .border_b(px(1.0))
                .border_color(rgb(L2D_BORDER_SOFT))
                .child(
                    view()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap(px(5.0))
                        .min_w(px(0.0))
                        .child(
                            text("属性")
                                .text_xs()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(rgb(L2D_TEXT_PRIMARY)),
                        )
                        .child(text("·").text_xs().text_color(rgb(L2D_TEXT_MUTED)))
                        .child(
                            text(move || SharedString::from(ui.live2d_inspector_tab.get().title()))
                                .text_xs()
                                .font_weight(FontWeight::MEDIUM)
                                .truncate()
                                .text_color(rgb(L2D_ACCENT_TEXT)),
                        ),
                )
                .child(
                    view()
                        .flex_none()
                        .px(px(5.0))
                        .py(px(2.0))
                        .rounded(px(5.0))
                        .cursor_pointer()
                        .hover(|s| s.bg(rgb(L2D_BG_HOVER)))
                        .on_press(move || {
                            ui.show_work_menu.set(false);
                        })
                        .child(text("▸").text_xs().text_color(rgb(L2D_TEXT_SECONDARY))),
                ),
        )
        // Active 2D character breadcrumb row (mirrors 3D active object breadcrumb)
        .child(
            view()
                .flex()
                .flex_none()
                .flex_row()
                .w_full()
                .h(px(26.0))
                .px(px(8.0))
                .gap(px(6.0))
                .items_center()
                .justify_between()
                .bg(rgb(L2D_BG_CONTROL))
                .border_b(px(1.0))
                .border_color(rgb(L2D_BORDER_SOFT))
                .child(
                    view()
                        .flex()
                        .flex_row()
                        .flex_1()
                        .min_w(px(0.0))
                        .gap(px(5.0))
                        .items_center()
                        .child(text("◇").text_xs().text_color(rgb(L2D_ACCENT)))
                        .child(
                            text(move || {
                                let _ = ui.live2d_revision.get();
                                let name = crumb_ctrl.live2d_meta().display_name;
                                SharedString::from(if name.is_empty() {
                                    "未加载角色".to_owned()
                                } else {
                                    name
                                })
                            })
                            .text_xs()
                            .font_weight(FontWeight::MEDIUM)
                            .truncate()
                            .text_color(rgb(L2D_TEXT_PRIMARY)),
                        ),
                )
                .child(
                    text(move || SharedString::from(tracking_mode_badge(ui.live2d_mode.get())))
                        .text_xs()
                        .text_color(rgb(L2D_TEXT_MUTED)),
                ),
        )
        // Split body: left vertical tab rail + right scrollable tab content
        .child(
            view()
                .flex()
                .flex_row()
                .flex_1()
                .w_full()
                .min_h(px(0.0))
                .overflow_hidden()
                .child(vertical_tab_rail(ui))
                .child(
                    scroll().flex_1().min_w(px(0.0)).min_h(px(0.0)).child(
                        view()
                            .flex()
                            .flex_col()
                            .w_full()
                            .p(px(10.0))
                            .gap(px(10.0))
                            .child(when(
                                move || {
                                    ui.live2d_inspector_tab.get() == Live2DInspectorTab::Viewport
                                },
                                move || viewport_tab::viewport_tab(vp_ctrl.clone(), ui),
                            ))
                            .child(when(
                                move || {
                                    ui.live2d_inspector_tab.get() == Live2DInspectorTab::Expression
                                },
                                move || live2d_sidebar::expression_tab(expr_ctrl.clone(), ui),
                            ))
                            .child(when(
                                move || {
                                    ui.live2d_inspector_tab.get() == Live2DInspectorTab::Tracking
                                },
                                move || face_tracking::tracking_tab(track_ctrl.clone(), ui),
                            ))
                            .child(when(
                                move || ui.live2d_inspector_tab.get() == Live2DInspectorTab::Bones,
                                move || live2d_bones::tab(bone_ctrl.clone(), ui),
                            ))
                            .child(when(
                                move || ui.live2d_inspector_tab.get() == Live2DInspectorTab::Params,
                                move || live2d_parameters::params_tab(params_ctrl.clone(), ui),
                            ))
                            .child(when(
                                move || ui.live2d_inspector_tab.get() == Live2DInspectorTab::Layers,
                                move || live2d_layers_tab::layers_tab(layer_ctrl.clone(), ui),
                            ))
                            .child(when(
                                move || {
                                    ui.live2d_inspector_tab.get() == Live2DInspectorTab::Physics
                                },
                                move || live2d_inspector_tabs::physics_tab(phys_ctrl.clone(), ui),
                            ))
                            .child(when(
                                move || ui.live2d_inspector_tab.get() == Live2DInspectorTab::Motion,
                                move || live2d_inspector_tabs::motion_tab(motion_ctrl.clone(), ui),
                            ))
                            .child(when(
                                move || ui.live2d_inspector_tab.get() == Live2DInspectorTab::Pet,
                                move || pet_tab::pet_tab(pet_ctrl.clone(), ui),
                            )),
                    ),
                ),
        )
}

fn vertical_tab_rail(ui: WorkbenchSignals) -> impl IntoElement {
    view()
        .flex()
        .flex_col()
        .flex_none()
        .w(px(RAIL_WIDTH))
        .h_full()
        .py(px(6.0))
        .gap(px(4.0))
        .items_center()
        .bg(rgb(L2D_BG_CARD))
        .border_r(px(1.0))
        .border_color(rgb(L2D_BORDER_SOFT))
        .children(Live2DInspectorTab::ALL.iter().copied().map(move |tab| {
            view()
                .w(px(34.0))
                .h(px(28.0))
                .rounded(px(6.0))
                .items_center()
                .justify_center()
                .cursor_pointer()
                .bg(move || {
                    rgb(if ui.live2d_inspector_tab.get() == tab {
                        L2D_ACCENT
                    } else {
                        L2D_BG_CARD
                    })
                })
                .hover(|s| s.bg(rgb(L2D_BG_HOVER)))
                .on_press(move || {
                    ui.live2d_inspector_tab.set(tab);
                })
                .child(
                    text(tab.short_label())
                        .text_xs()
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(move || {
                            rgb(if ui.live2d_inspector_tab.get() == tab {
                                0xffffff
                            } else {
                                L2D_TEXT_SECONDARY
                            })
                        }),
                )
        }))
}

fn tracking_mode_badge(mode: Live2DTrackingMode) -> &'static str {
    match mode {
        Live2DTrackingMode::Cursor => "跟随",
        Live2DTrackingMode::SystemInput => "系统",
        Live2DTrackingMode::Pose => "姿态",
        Live2DTrackingMode::Demo => "演示",
        Live2DTrackingMode::Manual => "手动",
    }
}
