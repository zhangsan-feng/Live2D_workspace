//! Universal Desktop Pet and OBS Broadcast output controls hosted inside the 2D right-dock menu.

use avatar_core::{ChannelOutputSource, ObsBackdropMode, PetOutputSource, RenderDimension};
use nsh_core::prelude::*;

use crate::{
    core::AppController,
    main_window::{
        WorkbenchSignals,
        live2d_inspector::{l2d_card, l2d_pill_button},
        widgets::*,
    },
};

pub(super) fn pet_tab(controller: AppController, ui: WorkbenchSignals) -> impl IntoElement {
    let toggle_ctrl = controller.clone();
    let src_ctrl = controller.clone();
    let obs_ctrl = controller;

    let sources: [(&'static str, PetOutputSource); 3] = [
        ("跟随工作区", PetOutputSource::FollowWorkspace),
        ("2D 角色", PetOutputSource::Live2D),
        ("3D 转 2D", PetOutputSource::Scene3DAs2D),
    ];

    view()
        .flex()
        .flex_col()
        .w_full()
        .gap(px(10.0))
        .child(
            l2d_card("通用桌宠输出")
                .child(
                    view()
                        .flex()
                        .flex_col()
                        .w_full()
                        .p(px(10.0))
                        .gap(px(5.0))
                        .rounded(px(8.0))
                        .bg(rgb(L2D_BG_PREVIEW))
                        .child(
                            text(move || {
                                let dim = ui
                                    .pet_output_source
                                    .get()
                                    .resolved_dimension(ui.workspace.get());
                                let target = match dim {
                                    RenderDimension::Mode2D => "2D Live2D",
                                    RenderDimension::Mode3D => "3D 转 2D 透明渲染",
                                };
                                SharedString::from(if ui.pet_open.get() {
                                    format!("运行中 · 当前输出：{target}")
                                } else {
                                    format!("未启动 · 将输出：{target}")
                                })
                            })
                            .text_xs()
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(rgb(L2D_TEXT_PRIMARY)),
                        )
                        .child(
                            text("通用透明输出窗口同时支持 2D 角色与 3D 转 2D 渲染画面，可随时在 2D/3D 之间切换输出源。")
                                .text_xs()
                                .text_color(rgb(L2D_TEXT_MUTED)),
                        ),
                )
                .child(
                    view()
                        .flex()
                        .flex_row()
                        .flex_wrap()
                        .w_full()
                        .gap(px(6.0))
                        .children(sources.into_iter().map(move |(label, source)| {
                            let c = src_ctrl.clone();
                            l2d_pill_button(
                                move || SharedString::from(label),
                                move || ui.pet_output_source.get() == source,
                                move || ui.set_pet_output_source(&c, source),
                            )
                            .flex_1()
                            .py(px(5.0))
                        })),
                )
                .child(
                    view()
                        .flex()
                        .w_full()
                        .h(px(32.0))
                        .rounded(px(L2D_PILL_RADIUS))
                        .bg(move || {
                            rgb(if ui.pet_open.get() {
                                L2D_ACCENT_HOVER
                            } else {
                                L2D_ACCENT
                            })
                        })
                        .hover(|s| s.bg(rgb(L2D_ACCENT_HOVER)))
                        .items_center()
                        .justify_center()
                        .cursor_pointer()
                        .on_press(move || {
                            ui.toggle_pet(&toggle_ctrl);
                        })
                        .child(
                            text(move || {
                                SharedString::from(if ui.pet_open.get() {
                                    "关闭桌宠"
                                } else {
                                    "开启桌宠"
                                })
                            })
                            .text_xs()
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(rgb(0xffffff)),
                        ),
                ),
        )
        .child(when(
            move || ui.pet_open.get(),
            move || {
                l2d_card("窗口交互").child(
                    l2d_pill_button(
                        move || {
                            SharedString::from(if ui.pet_click_through.get() {
                                "点击穿透: 开"
                            } else {
                                "点击穿透: 关"
                            })
                        },
                        move || ui.pet_click_through.get(),
                        move || {
                            ui.toggle_pet_click_through();
                        },
                    )
                    .w_full(),
                )
            },
        ))
        .child(obs_card_2d(obs_ctrl, ui))
}

fn obs_card_2d(controller: AppController, ui: WorkbenchSignals) -> impl IntoElement {
    let src_ctrl = controller.clone();
    let bg_ctrl = controller.clone();
    let res_ctrl = controller.clone();
    let toggle_ctrl = controller;

    let sources: [(&'static str, ChannelOutputSource); 3] = [
        ("跟随工作区", ChannelOutputSource::FollowWorkspace),
        ("2D 角色", ChannelOutputSource::Live2D),
        ("3D 转 2D", ChannelOutputSource::Scene3DAs2D),
    ];
    let backdrops: [(&'static str, ObsBackdropMode); 2] = [
        ("透明 Alpha", ObsBackdropMode::Transparent),
        ("直播绿幕", ObsBackdropMode::ChromaGreen),
    ];
    let presets: [(&'static str, u32, u32); 4] = [
        ("720p", 1280, 720),
        ("1080p", 1920, 1080),
        ("竖屏720", 720, 1280),
        ("竖屏1080", 1080, 1920),
    ];

    l2d_card("OBS 直播输出通道（2D / 3D）")
        .child(
            view()
                .flex()
                .flex_col()
                .w_full()
                .p(px(10.0))
                .gap(px(5.0))
                .rounded(px(8.0))
                .bg(rgb(L2D_BG_PREVIEW))
                .child(
                    text(move || {
                        let st = ui.obs_channel.get();
                        let dim = st.source.resolved_dimension(ui.workspace.get());
                        let target = match dim {
                            RenderDimension::Mode2D => "2D Live2D",
                            RenderDimension::Mode3D => "3D 转 2D",
                        };
                        let bg = match st.backdrop {
                            ObsBackdropMode::Transparent => "透明",
                            ObsBackdropMode::ChromaGreen => "绿幕",
                        };
                        SharedString::from(if ui.obs_open.get() {
                            format!("输出中 · {target} · {bg} · {}×{}", st.width, st.height)
                        } else {
                            format!("未启动 · 预设：{target} · {bg}")
                        })
                    })
                    .text_xs()
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(rgb(L2D_TEXT_PRIMARY)),
                )
                .child(
                    text("在 OBS 中添加「窗口采集」选择 Live2D Studio - OBS Output；勾选“允许透明度”可直接透明叠加。")
                        .text_xs()
                        .text_color(rgb(L2D_TEXT_MUTED)),
                ),
        )
        .child(
            view()
                .flex()
                .flex_row()
                .flex_wrap()
                .w_full()
                .gap(px(6.0))
                .children(sources.into_iter().map(move |(label, source)| {
                    let c = src_ctrl.clone();
                    l2d_pill_button(
                        move || SharedString::from(label),
                        move || ui.obs_channel.get().source == source,
                        move || ui.set_obs_output_source(&c, source),
                    )
                    .flex_1()
                    .py(px(5.0))
                })),
        )
        .child(
            view()
                .flex()
                .flex_row()
                .w_full()
                .gap(px(6.0))
                .children(backdrops.into_iter().map(move |(label, mode)| {
                    let c = bg_ctrl.clone();
                    l2d_pill_button(
                        move || SharedString::from(label),
                        move || ui.obs_channel.get().backdrop == mode,
                        move || ui.set_obs_backdrop(&c, mode),
                    )
                    .flex_1()
                    .py(px(5.0))
                })),
        )
        .child(
            view()
                .flex()
                .flex_row()
                .flex_wrap()
                .w_full()
                .gap(px(4.0))
                .children(presets.into_iter().map(move |(label, w, h)| {
                    let c = res_ctrl.clone();
                    l2d_pill_button(
                        move || SharedString::from(label),
                        move || {
                            let st = ui.obs_channel.get();
                            st.width == w && st.height == h
                        },
                        move || ui.set_obs_resolution(&c, w, h),
                    )
                    .py(px(4.0))
                })),
        )
        .child(
            view()
                .flex()
                .w_full()
                .h(px(32.0))
                .rounded(px(L2D_PILL_RADIUS))
                .bg(move || {
                    rgb(if ui.obs_open.get() {
                        L2D_ACCENT_HOVER
                    } else {
                        L2D_ACCENT
                    })
                })
                .hover(|s| s.bg(rgb(L2D_ACCENT_HOVER)))
                .items_center()
                .justify_center()
                .cursor_pointer()
                .on_press(move || {
                    ui.toggle_obs(&toggle_ctrl);
                })
                .child(
                    text(move || {
                        SharedString::from(if ui.obs_open.get() {
                            "关闭 OBS 采集窗口"
                        } else {
                            "开启 OBS 采集窗口"
                        })
                    })
                    .text_xs()
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(rgb(0xffffff)),
                ),
        )
}
