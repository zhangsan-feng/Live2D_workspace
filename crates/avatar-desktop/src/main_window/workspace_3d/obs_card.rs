//! OBS broadcast output channel card for the 3D Properties Output tab (supports both 2D & 3D).

use avatar_core::{ChannelOutputSource, ObsBackdropMode, RenderDimension};
use nsh_core::prelude::*;

use super::{b3d_toggle, properties_panels::panel_card};
use crate::core::AppController;
use crate::main_window::{WorkbenchSignals, widgets::*};

pub(super) fn obs_output_card(controller: AppController, ui: WorkbenchSignals) -> impl IntoElement {
    let w3d = ui.w3d;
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
        ("竖720", 720, 1280),
        ("竖1080", 1080, 1920),
    ];

    panel_card()
        .p(px(8.0))
        .gap(px(6.0))
        .child(
            text("OBS 直播输出通道（2D / 3D）")
                .text_xs()
                .font_weight(FontWeight::MEDIUM)
                .text_color(rgb(B3D_TEXT_PRIMARY)),
        )
        .child(
            text(move || {
                let st = ui.obs_channel.get();
                let dim = st.source.resolved_dimension(ui.workspace.get());
                let src = match dim {
                    RenderDimension::Mode3D => "3D 转 2D",
                    RenderDimension::Mode2D => "2D Live2D",
                };
                let bg = match st.backdrop {
                    ObsBackdropMode::Transparent => "透明",
                    ObsBackdropMode::ChromaGreen => "绿幕",
                };
                SharedString::from(if ui.obs_open.get() {
                    format!("输出中 · {src} · {bg} · {}×{}", st.width, st.height)
                } else {
                    format!("未开启 · 预设：{src} · {bg}")
                })
            })
            .text_xs()
            .text_color(rgb(B3D_TEXT_SECONDARY)),
        )
        .child(
            view()
                .flex()
                .flex_row()
                .flex_wrap()
                .gap(px(4.0))
                .children(sources.into_iter().map(move |(label, source)| {
                    let c = src_ctrl.clone();
                    b3d_toggle(
                        label,
                        move || ui.obs_channel.get().source == source,
                        move || {
                            ui.set_obs_output_source(&c, source);
                            w3d.set_hint(format!("OBS 输出源已切换：{label}"));
                        },
                    )
                })),
        )
        .child(
            view()
                .flex()
                .flex_row()
                .gap(px(4.0))
                .children(backdrops.into_iter().map(move |(label, mode)| {
                    let c = bg_ctrl.clone();
                    b3d_toggle(
                        label,
                        move || ui.obs_channel.get().backdrop == mode,
                        move || {
                            ui.set_obs_backdrop(&c, mode);
                            w3d.set_hint(format!("OBS 背景已切换：{label}"));
                        },
                    )
                })),
        )
        .child(
            view()
                .flex()
                .flex_row()
                .flex_wrap()
                .gap(px(4.0))
                .children(presets.into_iter().map(move |(label, w, h)| {
                    let c = res_ctrl.clone();
                    b3d_toggle(
                        label,
                        move || {
                            let st = ui.obs_channel.get();
                            st.width == w && st.height == h
                        },
                        move || {
                            ui.set_obs_resolution(&c, w, h);
                            w3d.set_hint(format!("OBS 分辨率已设为 {w}×{h}"));
                        },
                    )
                })),
        )
        .child(b3d_toggle(
            "开启 OBS 采集窗口",
            move || ui.obs_open.get(),
            move || {
                let opened = ui.toggle_obs(&toggle_ctrl);
                w3d.set_hint(if opened {
                    "已开启 OBS 采集窗口（Live2D Studio - OBS Output）"
                } else {
                    "已关闭 OBS 采集窗口"
                });
            },
        ))
}
