//! Secondary tabs (`参数`, `物理`) for the right 2D Live2D inspector.

use avatar_core::{LightRig, Live2DTrackingMode};
use nsh_core::prelude::*;

use super::{
    WorkbenchSignals,
    live2d_inspector::{l2d_card, l2d_pill_button},
    widgets::*,
};
use crate::core::AppController;

/// Tab 2: Tracking mode, motion clips, and interactive Live2D parameter steppers.
pub fn motion_tab(controller: AppController, ui: WorkbenchSignals) -> impl IntoElement {
    let mode_cur = controller.clone();
    let mode_demo = controller.clone();
    let mode_man = controller.clone();
    let play_ctrl = controller.clone();
    let spd_ctrl = controller.clone();
    let motion_ctrl = controller.clone();
    let reset_ctrl = controller.clone();
    view().flex().flex_col().w_full().gap(px(10.0)).child(
        l2d_card("动作与表情").child(
            view()
                .flex()
                .flex_col()
                .w_full()
                .gap(px(8.0))
                .child(playback_progress(ui))
                .child(
                    view()
                        .flex()
                        .flex_row()
                        .w_full()
                        .gap(px(6.0))
                        .child(
                            l2d_pill_button(
                                move || {
                                    SharedString::from(
                                        if ui.live2d_mode.get() == Live2DTrackingMode::Demo
                                            && ui.live2d_motion_playing.get()
                                        {
                                            "暂停"
                                        } else {
                                            "播放"
                                        },
                                    )
                                },
                                move || {
                                    ui.live2d_mode.get() == Live2DTrackingMode::Demo
                                        && ui.live2d_motion_playing.get()
                                },
                                move || {
                                    if ui.live2d_mode.get() == Live2DTrackingMode::Demo {
                                        play_ctrl.toggle_live2d_motion_playing();
                                    } else {
                                        play_ctrl.select_live2d_motion(ui.live2d_motion_idx.get());
                                    }
                                },
                            )
                            .flex_1(),
                        )
                        .child(
                            l2d_pill_button(
                                move || {
                                    SharedString::from(format!(
                                        "倍速 {:.1}x",
                                        ui.live2d_motion_speed.get()
                                    ))
                                },
                                || false,
                                move || {
                                    let spd = spd_ctrl.cycle_live2d_motion_speed();
                                    ui.live2d_motion_speed.set(spd);
                                },
                            )
                            .flex_1(),
                        )
                        .child(
                            l2d_pill_button(
                                || SharedString::from("重置参数"),
                                || false,
                                move || {
                                    reset_ctrl.reset_live2d_manual_params();
                                    ui.live2d_expr.set(SharedString::from("default"));
                                    ui.live2d_vowel.set(SharedString::from("REST"));
                                    ui.live2d_hand_l.set(0);
                                    ui.live2d_hand_r.set(0);
                                    ui.live2d_fx_rev.update(|n| *n = n.wrapping_add(1));
                                    ui.live2d_param_rev.update(|n| *n = n.wrapping_add(1));
                                },
                            )
                            .flex_1(),
                        ),
                )
                .child(
                    view()
                        .flex()
                        .flex_row()
                        .w_full()
                        .gap(px(6.0))
                        .child(
                            l2d_pill_button(
                                || SharedString::from("鼠标跟随"),
                                move || ui.live2d_mode.get() == Live2DTrackingMode::Cursor,
                                move || {
                                    mode_cur.set_live2d_tracking_mode(Live2DTrackingMode::Cursor);
                                    ui.live2d_mode.set(Live2DTrackingMode::Cursor);
                                },
                            )
                            .flex_1(),
                        )
                        .child(
                            l2d_pill_button(
                                || SharedString::from("演示动作"),
                                move || ui.live2d_mode.get() == Live2DTrackingMode::Demo,
                                move || {
                                    mode_demo.select_live2d_motion(ui.live2d_motion_idx.get());
                                    ui.live2d_mode.set(Live2DTrackingMode::Demo);
                                },
                            )
                            .flex_1(),
                        )
                        .child(
                            l2d_pill_button(
                                || SharedString::from("手动"),
                                move || ui.live2d_mode.get() == Live2DTrackingMode::Manual,
                                move || {
                                    mode_man.set_live2d_tracking_mode(Live2DTrackingMode::Manual);
                                    ui.live2d_mode.set(Live2DTrackingMode::Manual);
                                },
                            )
                            .flex_1(),
                        ),
                )
                .child(
                    view()
                        .flex()
                        .flex_row()
                        .flex_wrap()
                        .gap(px(6.0))
                        .child(dynamic(move || {
                            let _ = ui.live2d_revision.get();
                            motion_ctrl
                                .live2d_motions()
                                .into_iter()
                                .enumerate()
                                .map(|(idx, clip)| {
                                    let c = motion_ctrl.clone();
                                    let label = SharedString::from(clip.name_zh);
                                    l2d_pill_button(
                                        move || label.clone(),
                                        move || {
                                            ui.live2d_mode.get() == Live2DTrackingMode::Demo
                                                && ui.live2d_motion_idx.get() == idx
                                        },
                                        move || {
                                            c.select_live2d_motion(idx);
                                            ui.live2d_motion_idx.set(idx);
                                            ui.live2d_mode.set(Live2DTrackingMode::Demo);
                                            ui.live2d_motion_playing.set(true);
                                        },
                                    )
                                    .py(px(5.0))
                                    .into_element()
                                })
                                .collect::<Vec<_>>()
                        })),
                ),
        ),
    )
}

fn playback_progress(ui: WorkbenchSignals) -> impl IntoElement {
    let clock = move || {
        if ui.live2d_mode.get() == Live2DTrackingMode::Demo {
            ui.motion_clock.get()
        } else {
            [0.; 2]
        }
    };
    let fraction = move || {
        let [time, total] = clock();
        (time / total.max(0.001)).clamp(0., 1.)
    };
    view()
        .flex()
        .flex_row()
        .items_center()
        .gap(px(8.))
        .w_full()
        .child(
            view()
                .flex()
                .flex_row()
                .flex_1()
                .h(px(6.))
                .rounded(px(L2D_CONTROL_RADIUS))
                .overflow_hidden()
                .bg(rgb(L2D_BORDER))
                .child(view().h_full().flex_grow(fraction).bg(rgb(L2D_SECONDARY)))
                .child(view().h_full().flex_grow(move || 1. - fraction())),
        )
        .child(
            text(move || {
                let [time, total] = clock();
                SharedString::from(format!("{time:.1} / {total:.1} s"))
            })
            .text_xs()
            .text_color(rgb(L2D_TEXT_SECONDARY)),
        )
}

/// Tab 3: Physics3 switches, tuning steppers, wireframe overlay, and LightRig lighting.
pub fn physics_tab(controller: AppController, ui: WorkbenchSignals) -> impl IntoElement {
    let p_toggle = controller.clone();
    let idle_ctrl = controller.clone();
    let breath_ctrl = controller.clone();
    let blink_ctrl = controller.clone();
    let bust_ctrl = controller.clone();
    let h9_ctrl = controller.clone();
    let wire_ctrl = controller.clone();
    let light_toggle = controller.clone();
    let light_rot = controller.clone();
    let light_studio = controller.clone();
    let light_neon = controller.clone();
    let light_soft = controller.clone();
    let tune_ctrl = controller;

    view()
        .flex()
        .flex_col()
        .w_full()
        .gap(px(10.0))
        .child(
            l2d_card("Physics3 物理与变形开关").child(
                view()
                    .grid()
                    .grid_cols(2)
                    .w_full()
                    .gap(px(8.0))
                    .child(
                        l2d_pill_button(
                            move || {
                                SharedString::from(if ui.physics_on.get() {
                                    "Physics3: 开"
                                } else {
                                    "Physics3: 关"
                                })
                            },
                            move || ui.physics_on.get(),
                            move || ui.physics_on.set(p_toggle.toggle_physics()),
                        )
                        .w_full(),
                    )
                    .child(
                        l2d_pill_button(
                            move || {
                                SharedString::from(if ui.idle_on.get() {
                                    "自动待机: 开"
                                } else {
                                    "自动待机: 关"
                                })
                            },
                            move || ui.idle_on.get(),
                            move || ui.idle_on.set(idle_ctrl.toggle_idle()),
                        )
                        .w_full(),
                    )
                    .child(
                        l2d_pill_button(
                            move || {
                                SharedString::from(if ui.live2d_breath.get() {
                                    "呼吸动画: 开"
                                } else {
                                    "呼吸动画: 关"
                                })
                            },
                            move || ui.live2d_breath.get(),
                            move || ui.live2d_breath.set(breath_ctrl.toggle_live2d_breath()),
                        )
                        .w_full(),
                    )
                    .child(
                        l2d_pill_button(
                            move || {
                                SharedString::from(if ui.live2d_autoblink.get() {
                                    "自动眨眼: 开"
                                } else {
                                    "自动眨眼: 关"
                                })
                            },
                            move || ui.live2d_autoblink.get(),
                            move || {
                                ui.live2d_autoblink
                                    .set(blink_ctrl.toggle_live2d_autoblink())
                            },
                        )
                        .w_full(),
                    )
                    .child(
                        l2d_pill_button(
                            move || {
                                SharedString::from(if ui.live2d_bust.get() {
                                    "胸物理: 开"
                                } else {
                                    "胸物理: 关"
                                })
                            },
                            move || ui.live2d_bust.get(),
                            move || ui.live2d_bust.set(bust_ctrl.toggle_live2d_bust()),
                        )
                        .w_full(),
                    )
                    .child(
                        l2d_pill_button(
                            move || {
                                SharedString::from(if ui.live2d_head9axis.get() {
                                    "九轴头部: 开"
                                } else {
                                    "九轴头部: 关"
                                })
                            },
                            move || ui.live2d_head9axis.get(),
                            move || ui.live2d_head9axis.set(h9_ctrl.toggle_live2d_head9axis()),
                        )
                        .w_full(),
                    )
                    .child(
                        l2d_pill_button(
                            move || {
                                SharedString::from(if ui.live2d_wireframe.get() {
                                    "网格线框: 开"
                                } else {
                                    "网格线框: 关"
                                })
                            },
                            move || ui.live2d_wireframe.get(),
                            move || ui.live2d_wireframe.set(wire_ctrl.toggle_live2d_wireframe()),
                        )
                        .w_full(),
                    ),
            ),
        )
        .child(
            l2d_card("物理手感微调")
                .child(physics_stepper_row(
                    "头部回弹",
                    tune_ctrl.clone(),
                    ui,
                    |cfg| cfg.head_rebound,
                    |cfg, d| cfg.head_rebound = rebound_step(cfg.head_rebound, d),
                ))
                .child(physics_stepper_row(
                    "躯干回弹",
                    tune_ctrl.clone(),
                    ui,
                    |cfg| cfg.body_rebound,
                    |cfg, d| cfg.body_rebound = rebound_step(cfg.body_rebound, d),
                ))
                .child(physics_stepper_row(
                    "四肢回弹",
                    tune_ctrl.clone(),
                    ui,
                    |cfg| cfg.limb_rebound,
                    |cfg, d| cfg.limb_rebound = rebound_step(cfg.limb_rebound, d),
                ))
                .child(physics_stepper_row(
                    "发丝刚度",
                    tune_ctrl.clone(),
                    ui,
                    |cfg| cfg.hair_stiffness,
                    |cfg, d| cfg.hair_stiffness = (cfg.hair_stiffness + d).clamp(0.2, 2.0),
                ))
                .child(physics_stepper_row(
                    "发丝阻尼",
                    tune_ctrl.clone(),
                    ui,
                    |cfg| cfg.hair_damping,
                    |cfg, d| cfg.hair_damping = (cfg.hair_damping + d).clamp(0.1, 1.8),
                ))
                .child(physics_stepper_row(
                    "布料摆幅",
                    tune_ctrl.clone(),
                    ui,
                    |cfg| cfg.cloth_intensity,
                    |cfg, d| cfg.cloth_intensity = (cfg.cloth_intensity + d).clamp(0.0, 2.0),
                ))
                .child(physics_stepper_row(
                    "胸物理幅度",
                    tune_ctrl,
                    ui,
                    |cfg| cfg.bust_intensity,
                    |cfg, d| cfg.bust_intensity = (cfg.bust_intensity + d).clamp(0.0, 2.0),
                )),
        )
        .child(
            l2d_card("实时光照 (LightRig)").child(
                view()
                    .grid()
                    .grid_cols(2)
                    .w_full()
                    .gap(px(8.0))
                    .child(
                        l2d_pill_button(
                            move || {
                                SharedString::from(if ui.lighting_on.get() {
                                    "光照: 开"
                                } else {
                                    "光照: 关"
                                })
                            },
                            move || ui.lighting_on.get(),
                            move || ui.lighting_on.set(light_toggle.toggle_lighting()),
                        )
                        .w_full(),
                    )
                    .child(
                        l2d_pill_button(
                            move || {
                                SharedString::from(format!("主光 {}°", ui.light_angle_deg.get()))
                            },
                            || false,
                            move || {
                                let next = (ui.light_angle_deg.get() + 30) % 360;
                                ui.light_angle_deg.set(next);
                                light_rot.rotate_key_light((next as f32).to_radians());
                            },
                        )
                        .w_full(),
                    )
                    .child(
                        l2d_pill_button(
                            || SharedString::from("影棚光"),
                            || false,
                            move || {
                                light_studio.set_light_rig(LightRig::studio());
                                ui.lighting_on.set(true);
                            },
                        )
                        .w_full(),
                    )
                    .child(
                        l2d_pill_button(
                            || SharedString::from("霓虹光"),
                            || false,
                            move || {
                                light_neon.set_light_rig(LightRig::broadcast_neon());
                                ui.lighting_on.set(true);
                            },
                        )
                        .w_full(),
                    )
                    .child(
                        l2d_pill_button(
                            || SharedString::from("柔光"),
                            || false,
                            move || {
                                light_soft.set_light_rig(LightRig::desktop_pet_soft());
                                ui.lighting_on.set(true);
                            },
                        )
                        .w_full(),
                    ),
            ),
        )
}

fn rebound_step(value: f32, delta: f32) -> f32 {
    ((value + delta) * 10.).round().clamp(0., 10.) / 10.
}

fn physics_stepper_row(
    label: &'static str,
    controller: AppController,
    ui: WorkbenchSignals,
    getter: fn(&avatar_core::Live2DPhysicsConfig) -> f32,
    updater: fn(&mut avatar_core::Live2DPhysicsConfig, f32),
) -> impl IntoElement {
    let dec = controller.clone();
    let inc = controller.clone();
    let read = controller;
    view()
        .flex()
        .flex_row()
        .w_full()
        .items_center()
        .justify_between()
        .child(text(label).text_xs().text_color(rgb(L2D_TEXT_PRIMARY)))
        .child(
            view()
                .flex()
                .flex_row()
                .items_center()
                .gap(px(4.0))
                .child(stepper_btn("−", move || {
                    dec.update_physics_config(|c| updater(c, -0.1));
                }))
                .child(
                    view().w(px(38.0)).items_center().justify_center().child(
                        text(move || {
                            let _ = ui.physics_revision.get();
                            let v = getter(&read.physics_config());
                            SharedString::from(format!("{v:.2}"))
                        })
                        .text_xs()
                        .text_color(rgb(L2D_TEXT_SECONDARY)),
                    ),
                )
                .child(stepper_btn("+", move || {
                    inc.update_physics_config(|c| updater(c, 0.1));
                })),
        )
}

fn stepper_btn(glyph: &'static str, on_click: impl Fn() + 'static) -> impl IntoElement {
    view()
        .w(px(22.0))
        .h(px(22.0))
        .rounded(px(6.0))
        .bg(rgb(L2D_BG_CONTROL))
        .border(px(1.0))
        .border_color(rgb(L2D_BORDER))
        .items_center()
        .justify_center()
        .cursor_pointer()
        .hover(|s| s.bg(rgb(L2D_BG_HOVER)))
        .on_press(move || on_click())
        .child(text(glyph).text_xs().text_color(rgb(L2D_TEXT_PRIMARY)))
}
