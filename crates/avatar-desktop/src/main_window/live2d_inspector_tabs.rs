//! Secondary tabs (`参数`, `物理`) for the right 2D Live2D inspector.

use avatar_core::Live2DTrackingMode;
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
                                        ui.timeline_source.set(super::live2d_timeline::Source::Clip);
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
                                    ui.timeline_source.set(super::live2d_timeline::Source::Clip);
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
                                            ui.timeline_source.set(super::live2d_timeline::Source::Clip);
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
