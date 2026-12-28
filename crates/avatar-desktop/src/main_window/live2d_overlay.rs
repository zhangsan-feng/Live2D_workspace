//! Native 2D viewport bottom HUD pills: camera framing presets, zoom, centering, and GPU FPS.

use nsh_core::prelude::*;

use super::{WorkbenchSignals, widgets::*};
use crate::core::{AppController, Live2DCameraPreset};

/// Renders bottom floating HUD capsules over the 2D viewport canvas without blocking canvas events.
pub fn viewport_overlays(controller: AppController, ui: WorkbenchSignals) -> impl IntoElement {
    let cam_ctrl = controller.clone();
    let zoom_ctrl = controller;

    view()
        .absolute()
        .top(px(0.0))
        .left(px(0.0))
        .right(px(0.0))
        .bottom(px(0.0))
        .pointer_events(PointerEvents::None)
        .child(
            view()
                .absolute()
                .left(px(14.0))
                .right(px(14.0))
                .bottom(px(14.0))
                .flex()
                .flex_row()
                .items_center()
                .justify_center()
                .gap(px(8.0))
                .pointer_events(PointerEvents::None)
                .child(camera_preset_pill(cam_ctrl, ui))
                .child(zoom_and_fps_pill(zoom_ctrl, ui)),
        )
}

fn pill_container() -> View {
    view()
        .flex()
        .flex_row()
        .items_center()
        .rounded(px(L2D_PILL_RADIUS))
        .bg(rgb(L2D_BG_CONTROL))
        .border(px(1.0))
        .border_color(rgb(L2D_BORDER))
        .pointer_events(PointerEvents::Auto)
}

fn pill_choice(
    label: &'static str,
    selected: impl Fn() -> bool + Copy + 'static,
    on_click: impl Fn() + 'static,
) -> impl IntoElement {
    view()
        .flex()
        .flex_none()
        .px(px(10.0))
        .py(px(5.0))
        .rounded(px(L2D_PILL_RADIUS))
        .items_center()
        .justify_center()
        .cursor_pointer()
        .bg(move || {
            rgb(if selected() {
                L2D_ACCENT
            } else {
                L2D_BG_CONTROL
            })
        })
        .hover(|s| s.bg(rgb(L2D_BG_HOVER)))
        .on_press(move || on_click())
        .child(
            text(label)
                .text_xs()
                .font_weight(FontWeight::MEDIUM)
                .text_color(move || {
                    rgb(if selected() {
                        0xffffff
                    } else {
                        L2D_TEXT_SECONDARY
                    })
                }),
        )
}

fn camera_preset_pill(controller: AppController, ui: WorkbenchSignals) -> impl IntoElement {
    let face_ctrl = controller.clone();
    let upper_ctrl = controller.clone();
    let full_ctrl = controller;

    pill_container()
        .p(px(3.0))
        .gap(px(2.0))
        .child(pill_choice(
            "面部特写",
            move || ui.live2d_camera_preset.get() == Live2DCameraPreset::FaceCloseUp,
            move || {
                let z = face_ctrl.set_live2d_camera_preset(Live2DCameraPreset::FaceCloseUp);
                ui.live2d_camera_preset.set(Live2DCameraPreset::FaceCloseUp);
                ui.live2d_zoom_pct.set((z * 100.0).round() as i32);
            },
        ))
        .child(pill_choice(
            "半身",
            move || ui.live2d_camera_preset.get() == Live2DCameraPreset::UpperBody,
            move || {
                let z = upper_ctrl.set_live2d_camera_preset(Live2DCameraPreset::UpperBody);
                ui.live2d_camera_preset.set(Live2DCameraPreset::UpperBody);
                ui.live2d_zoom_pct.set((z * 100.0).round() as i32);
            },
        ))
        .child(pill_choice(
            "全身",
            move || ui.live2d_camera_preset.get() == Live2DCameraPreset::FullBody,
            move || {
                let z = full_ctrl.set_live2d_camera_preset(Live2DCameraPreset::FullBody);
                ui.live2d_camera_preset.set(Live2DCameraPreset::FullBody);
                ui.live2d_zoom_pct.set((z * 100.0).round() as i32);
            },
        ))
}

fn zoom_and_fps_pill(controller: AppController, ui: WorkbenchSignals) -> impl IntoElement {
    let zoom_out = controller.clone();
    let zoom_in = controller.clone();
    let center_ctrl = controller;

    pill_container()
        .px(px(6.0))
        .py(px(3.0))
        .gap(px(4.0))
        .child(
            view()
                .px(px(7.0))
                .py(px(4.0))
                .rounded(px(L2D_PILL_RADIUS))
                .cursor_pointer()
                .hover(|s| s.bg(rgb(L2D_BG_HOVER)))
                .on_press(move || {
                    let z = zoom_out.nudge_zoom(-1.0);
                    ui.live2d_zoom_pct.set((z * 100.0).round() as i32);
                })
                .child(text("−").text_xs().text_color(rgb(L2D_TEXT_SECONDARY))),
        )
        .child(
            text(move || SharedString::from(format!("{}%", ui.live2d_zoom_pct.get())))
                .text_xs()
                .font_weight(FontWeight::MEDIUM)
                .text_color(rgb(L2D_TEXT_PRIMARY)),
        )
        .child(
            view()
                .px(px(7.0))
                .py(px(4.0))
                .rounded(px(L2D_PILL_RADIUS))
                .cursor_pointer()
                .hover(|s| s.bg(rgb(L2D_BG_HOVER)))
                .on_press(move || {
                    let z = zoom_in.nudge_zoom(1.0);
                    ui.live2d_zoom_pct.set((z * 100.0).round() as i32);
                })
                .child(text("+").text_xs().text_color(rgb(L2D_TEXT_SECONDARY))),
        )
        .child(
            view()
                .w(px(1.0))
                .h(px(14.0))
                .mx(px(2.0))
                .bg(rgb(L2D_SEPARATOR)),
        )
        .child(
            view()
                .px(px(8.0))
                .py(px(4.0))
                .rounded(px(L2D_PILL_RADIUS))
                .cursor_pointer()
                .hover(|s| s.bg(rgb(L2D_BG_HOVER)))
                .on_press(move || {
                    let z = center_ctrl.center_camera_2d();
                    ui.live2d_camera_preset.set(Live2DCameraPreset::FullBody);
                    ui.live2d_zoom_pct.set((z * 100.0).round() as i32);
                })
                .child(text("居中").text_xs().text_color(rgb(L2D_TEXT_SECONDARY))),
        )
        .child(
            view()
                .w(px(1.0))
                .h(px(14.0))
                .mx(px(2.0))
                .bg(rgb(L2D_SEPARATOR)),
        )
        .child(
            view()
                .flex()
                .flex_row()
                .items_center()
                .gap(px(5.0))
                .px(px(6.0))
                .child(
                    view()
                        .w(px(7.0))
                        .h(px(7.0))
                        .rounded(px(L2D_PILL_RADIUS))
                        .bg(rgb(L2D_FPS_DOT)),
                )
                .child(
                    text(move || {
                        if ui.pet_open.get() {
                            SharedString::from("桌宠接管")
                        } else {
                            let fps = ui.live2d_fps.get();
                            SharedString::from(format!("{fps} FPS"))
                        }
                    })
                    .text_xs()
                    .text_color(rgb(L2D_TEXT_SECONDARY)),
                ),
        )
}
