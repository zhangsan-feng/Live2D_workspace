//! Native controls for shared external tracking settings.
use crate::{
    core::AppController,
    main_window::{WorkbenchSignals, widgets::*},
};
use avatar_core::input::TrackingSettings;
use nsh_core::prelude::*;

pub(super) fn settings(controller: AppController, ui: WorkbenchSignals) -> impl IntoElement {
    let hold = controller.clone();
    let mirror = controller.clone();
    let eyes = controller.clone();
    let calibrate = controller.clone();
    let reset = controller.clone();
    let status = signal(SharedString::from("请保持正视后校准"));
    view()
        .flex()
        .flex_col()
        .w_full()
        .gap(px(6.0))
        .child(toggle(
            ui,
            "丢失时保持姿态",
            |s| s.hold_pose,
            move || {
                let mut s = hold.tracking_settings();
                s.hold_pose = !s.hold_pose;
                hold.set_tracking_settings(s);
                ui.tracking_settings.set(s);
            },
        ))
        .child(toggle(
            ui,
            "镜像跟踪",
            |s| s.mirror,
            move || {
                let mut s = mirror.tracking_settings();
                s.mirror = !s.mirror;
                mirror.set_tracking_settings(s);
                ui.tracking_settings.set(s);
            },
        ))
        .child(toggle(
            ui,
            "眼睛低头补偿",
            |s| s.eye_compensation,
            move || {
                let mut s = eyes.tracking_settings();
                s.eye_compensation = !s.eye_compensation;
                eyes.set_tracking_settings(s);
                ui.tracking_settings.set(s);
            },
        ))
        .child(gain(
            controller.clone(),
            ui,
            "平滑度",
            |s| s.smoothing,
            |s, v| s.smoothing = v,
            0.05,
        ))
        .child(gain(
            controller.clone(),
            ui,
            "头部灵敏度",
            |s| s.head_sensitivity,
            |s, v| s.head_sensitivity = v,
            0.1,
        ))
        .child(gain(
            controller.clone(),
            ui,
            "眼部灵敏度",
            |s| s.eye_sensitivity,
            |s, v| s.eye_sensitivity = v,
            0.1,
        ))
        .child(gain(
            controller.clone(),
            ui,
            "姿态采样帧率",
            |s| s.pose_fps_limit as f32,
            |s, v| s.pose_fps_limit = v.max(0.0) as u32,
            5.0,
        ))
        .child(gain(
            controller,
            ui,
            "嘴部灵敏度",
            |s| s.mouth_sensitivity,
            |s, v| s.mouth_sensitivity = v,
            0.1,
        ))
        .child(
            view()
                .flex()
                .flex_row()
                .gap(px(5.0))
                .child(action_button("校准 Ctrl+Shift+C", move || {
                    status.set(SharedString::from(match calibrate.calibrate_pose() {
                        Ok(()) => "姿态已校准",
                        Err(_) => "等待有效姿态输入",
                    }));
                }))
                .child(action_button("清除校准", move || {
                    reset.reset_pose_calibration();
                    status.set(SharedString::from("已恢复默认校准"));
                })),
        )
        .child(
            text(move || status.get())
                .text_xs()
                .text_color(rgb(L2D_TEXT_MUTED)),
        )
}

fn toggle(
    ui: WorkbenchSignals,
    label: &'static str,
    get: fn(TrackingSettings) -> bool,
    click: impl Fn() + 'static,
) -> impl IntoElement {
    view()
        .flex()
        .flex_row()
        .w_full()
        .items_center()
        .justify_between()
        .child(text(label).text_xs().text_color(rgb(L2D_TEXT_PRIMARY)))
        .child(reactive_button(
            move || {
                SharedString::from(if get(ui.tracking_settings.get()) {
                    "开"
                } else {
                    "关"
                })
            },
            click,
        ))
}
fn gain(
    controller: AppController,
    ui: WorkbenchSignals,
    label: &'static str,
    get: fn(TrackingSettings) -> f32,
    set: fn(&mut TrackingSettings, f32),
    step: f32,
) -> impl IntoElement {
    let minus = controller.clone();
    let update = move |c: &AppController, delta: f32| {
        let mut s = c.tracking_settings();
        let v = get(s) + delta;
        set(&mut s, v);
        s = s.validated();
        c.set_tracking_settings(s);
        ui.tracking_settings.set(s);
    };
    view()
        .flex()
        .flex_row()
        .w_full()
        .items_center()
        .gap(px(5.0))
        .child(
            view()
                .flex_1()
                .child(text(label).text_xs().text_color(rgb(L2D_TEXT_PRIMARY))),
        )
        .child(action_button("-", move || update(&minus, -step)))
        .child(
            text(move || SharedString::from(format!("{:.2}", get(ui.tracking_settings.get()))))
                .text_xs()
                .text_color(rgb(L2D_TEXT_PRIMARY)),
        )
        .child(action_button("+", move || update(&controller, step)))
}
