//! External pose tracking controls and broadcast backdrop hosted in the 2D right dock.
use crate::{
    core::AppController,
    main_window::{WorkbenchSignals, live2d_inspector::{l2d_card, l2d_pill_button}, widgets::*},
};
use avatar_core::{BackgroundMode, Live2DTrackingMode};
use nsh_core::prelude::*;

pub(in crate::main_window) fn tracking_tab(
    controller: AppController,
    ui: WorkbenchSignals,
) -> impl IntoElement {
    let ctrl = controller.clone();
    let obs_ctrl = controller.clone();
    let system_ctrl = controller.clone();
    let settings_ctrl = controller;

    view()
        .flex()
        .flex_col()
        .w_full()
        .gap(px(10.0))
        .child(
            l2d_card("OpenPose / 外部识别")
                .child(
                    view()
                        .flex()
                        .flex_col()
                        .w_full()
                        .p(px(10.0))
                        .gap(px(6.0))
                        .rounded(px(8.0))
                        .bg(rgb(L2D_BG_PREVIEW))
                        .child(
                            text(move || {
                                SharedString::from(
                                    if ui.live2d_mode.get() != Live2DTrackingMode::Pose {
                                        "姿态模式未启用"
                                    } else if ui.pose_active.get() {
                                        "正在接收姿态与表情数据"
                                    } else {
                                        "等待外部识别数据"
                                    },
                                )
                            })
                            .text_xs()
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(rgb(L2D_TEXT_PRIMARY)),
                        )
                        .child(
                            text("使用外部 OpenPose / MCP 提交关键点；此处不直接启动摄像头。")
                                .text_xs()
                                .text_color(rgb(L2D_TEXT_MUTED)),
                        ),
                )
                .child(
                    view()
                        .flex()
                        .w_full()
                        .h(px(32.0))
                        .rounded(px(L2D_PILL_RADIUS))
                        .bg(rgb(L2D_ACCENT))
                        .hover(|s| s.bg(rgb(L2D_ACCENT_HOVER)))
                        .items_center()
                        .justify_center()
                        .cursor_pointer()
                        .on_press(move || {
                            let next = if ui.live2d_mode.get() == Live2DTrackingMode::Pose {
                                Live2DTrackingMode::Cursor
                            } else {
                                Live2DTrackingMode::Pose
                            };
                            ctrl.set_live2d_tracking_mode(next);
                            ui.live2d_mode.set(next);
                        })
                        .child(
                            text(move || {
                                SharedString::from(
                                    if ui.live2d_mode.get() == Live2DTrackingMode::Pose {
                                        "停止姿态跟踪"
                                    } else {
                                        "启用姿态跟踪"
                                    },
                                )
                            })
                            .text_xs()
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(rgb(0xffffff)),
                        ),
                ),
        )
        .child(l2d_card("跟踪参数与校准").child(super::settings::settings(settings_ctrl, ui)))
        .child(l2d_card("系统输入").child(l2d_pill_button(
            || SharedString::from("键鼠输入跟随"),
            move || ui.live2d_mode.get() == Live2DTrackingMode::SystemInput,
            move || {
                let next = if ui.live2d_mode.get() == Live2DTrackingMode::SystemInput {
                    Live2DTrackingMode::NaturalStand
                } else {
                    Live2DTrackingMode::SystemInput
                };
                system_ctrl.set_live2d_tracking_mode(next);
                ui.live2d_mode.set(next);
            },
        )))
        .child(obs_transparent_card(obs_ctrl, ui))
}

fn obs_transparent_card(controller: AppController, ui: WorkbenchSignals) -> impl IntoElement {
    view()
        .flex()
        .flex_col()
        .flex_none()
        .w_full()
        .p(px(12.0))
        .gap(px(8.0))
        .rounded(px(6.0))
        .bg(rgb(L2D_BG_CARD))
        .border(px(1.0))
        .border_color(rgb(L2D_BORDER_SOFT))
        .child(
            view()
                .flex()
                .flex_row()
                .w_full()
                .items_center()
                .justify_between()
                .child(
                    text("OBS 透明源")
                        .text_xs()
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(rgb(L2D_TEXT_SECONDARY)),
                )
                .child(
                    text(move || {
                        SharedString::from(
                            if ui.live2d_bg_mode.get() == BackgroundMode::Transparent {
                                "透明已开启"
                            } else {
                                "画布模式"
                            },
                        )
                    })
                    .text_xs()
                    .text_color(move || {
                        rgb(if ui.live2d_bg_mode.get() == BackgroundMode::Transparent {
                            L2D_ACCENT
                        } else {
                            L2D_TEXT_MUTED
                        })
                    }),
                ),
        )
        .child(
            view()
                .flex()
                .w_full()
                .h(px(28.0))
                .rounded(px(L2D_PILL_RADIUS))
                .items_center()
                .justify_center()
                .cursor_pointer()
                .bg(move || {
                    rgb(if ui.live2d_bg_mode.get() == BackgroundMode::Transparent {
                        L2D_ACCENT_SOFT
                    } else {
                        L2D_SECONDARY_SOFT
                    })
                })
                .hover(|s| s.bg(rgb(L2D_BG_HOVER)))
                .on_press(move || {
                    let next = if ui.live2d_bg_mode.get() == BackgroundMode::Transparent {
                        BackgroundMode::WhiteGrid
                    } else {
                        BackgroundMode::Transparent
                    };
                    controller.set_background_mode(next);
                    ui.live2d_bg_mode.set(next);
                })
                .child(
                    text(move || {
                        SharedString::from(
                            if ui.live2d_bg_mode.get() == BackgroundMode::Transparent {
                                "恢复白网格背景"
                            } else {
                                "切换 OBS 透明背景"
                            },
                        )
                    })
                    .text_xs()
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(rgb(L2D_SECONDARY_TEXT)),
                ),
        )
}
