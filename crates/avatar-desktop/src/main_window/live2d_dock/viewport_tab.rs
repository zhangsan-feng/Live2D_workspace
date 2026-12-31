//! Quick 2D viewport controls (tracking mode, background, display toggles, reset)
//! hosted in the right-dock Properties `视角` tab, mirroring the 3D view tab.

use avatar_core::{BackgroundMode, Live2DTrackingMode};
use nsh_core::prelude::*;

use crate::{
    core::{AppController, Live2DCameraPreset},
    main_window::{
        WorkbenchSignals,
        live2d_inspector::{l2d_card, l2d_pill_button},
    },
};

fn control_row() -> View {
    view().flex().flex_row().flex_wrap().w_full().gap(px(6.0))
}

pub(super) fn viewport_tab(controller: AppController, ui: WorkbenchSignals) -> impl IntoElement {
    let mode_ctrl = controller.clone();
    let strength_ctrl = controller.clone();
    let bg_ctrl = controller.clone();
    let physics_ctrl = controller.clone();
    let wire_ctrl = controller.clone();
    let light_ctrl = controller.clone();
    let reset_ctrl = controller.clone();
    let center_ctrl = controller;

    let modes = [
        ("自然站立", Live2DTrackingMode::NaturalStand),
        ("静止", Live2DTrackingMode::Still),
        ("视角跟随鼠标", Live2DTrackingMode::Cursor),
    ];

    let backgrounds: [(&'static str, BackgroundMode); 4] = [
        ("白网格", BackgroundMode::WhiteGrid),
        ("深色画布", BackgroundMode::StudioDark),
        ("透明背景", BackgroundMode::Transparent),
        ("绿幕背景", BackgroundMode::ChromaGreen),
    ];

    view()
        .flex()
        .flex_col()
        .w_full()
        .gap(px(10.0))
        .child(
            l2d_card("姿态模式").child(control_row().children(modes.into_iter().map(
                move |(label, mode)| {
                    let c = mode_ctrl.clone();
                    l2d_pill_button(
                        move || SharedString::from(label),
                        move || ui.live2d_mode.get() == mode,
                        move || {
                            c.set_live2d_tracking_mode(mode);
                            ui.live2d_mode.set(mode);
                        },
                    )
                    .py(px(5.0))
                },
            ))),
        )
        .child(
            l2d_card("站立摆动幅度").child(control_row().children(
                [("轻柔", 0.65_f32), ("自然", 1.0), ("明显", 1.25)].into_iter().map(move |(label, strength)| {
                    let c = strength_ctrl.clone();
                    l2d_pill_button(
                        move || SharedString::from(label),
                        move || (ui.natural_stand_strength.get() - strength).abs() < 0.001,
                        move || {
                            c.set_natural_stand_strength(strength);
                            ui.natural_stand_strength.set(strength);
                        },
                    ).flex_1().py(px(5.0))
                }),
            )),
        )
        .child(
            l2d_card("画布背景").child(
                view()
                    .grid()
                    .grid_cols(2)
                    .w_full()
                    .gap(px(6.0))
                    .children(backgrounds.into_iter().map(move |(label, mode)| {
                        let c = bg_ctrl.clone();
                        l2d_pill_button(
                            move || SharedString::from(label),
                            move || ui.live2d_bg_mode.get() == mode,
                            move || {
                                c.set_background_mode(mode);
                                ui.live2d_bg_mode.set(mode);
                            },
                        )
                        .w_full()
                        .py(px(5.0))
                        .into_element()
                    })),
            ),
        )
        .child(
            l2d_card("视角显示").child(
                control_row()
                    .child(
                        l2d_pill_button(
                            || SharedString::from("物理"),
                            move || ui.physics_on.get(),
                            move || ui.physics_on.set(physics_ctrl.toggle_physics()),
                        )
                        .flex_1()
                        .py(px(5.0)),
                    )
                    .child(
                        l2d_pill_button(
                            || SharedString::from("线框"),
                            move || ui.live2d_wireframe.get(),
                            move || {
                                ui.live2d_wireframe
                                    .set(wire_ctrl.toggle_live2d_wireframe())
                            },
                        )
                        .flex_1()
                        .py(px(5.0)),
                    )
                    .child(
                        l2d_pill_button(
                            || SharedString::from("光照"),
                            move || ui.lighting_on.get(),
                            move || ui.lighting_on.set(light_ctrl.toggle_lighting()),
                        )
                        .flex_1()
                        .py(px(5.0)),
                    ),
            ),
        )
        .child(
            l2d_card("视角与姿态").child(
                control_row()
                    .child(
                        l2d_pill_button(
                            || SharedString::from("重置姿态"),
                            || false,
                            move || {
                                reset_ctrl.reset_camera_and_pose();
                                ui.live2d_expr.set(SharedString::from("default"));
                                ui.live2d_vowel.set(SharedString::from("REST"));
                                ui.live2d_hand_l.set(0);
                                ui.live2d_hand_r.set(0);
                                ui.live2d_zoom_pct.set(95);
                                ui.live2d_fx_rev.update(|n| *n = n.wrapping_add(1));
                                ui.layer_revision.update(|n| *n = n.wrapping_add(1));
                            },
                        )
                        .flex_1()
                        .py(px(5.0)),
                    )
                    .child(
                        l2d_pill_button(
                            || SharedString::from("居中视角"),
                            || false,
                            move || {
                                let z = center_ctrl.center_camera_2d();
                                ui.live2d_camera_preset.set(Live2DCameraPreset::FullBody);
                                ui.live2d_zoom_pct.set((z * 100.0).round() as i32);
                            },
                        )
                        .flex_1()
                        .py(px(5.0)),
                    ),
            ),
        )
}
