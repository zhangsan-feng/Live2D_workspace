//! Clean OBS broadcast capture window UI (`avatar-obs`).
//!
//! Shares the unified `AppController` scene and renders either 2D Live2D or 3D-to-2D
//! with true transparent (`alpha = 0`) or chroma-green backdrop and zero editor chrome.

use std::time::Duration;

use avatar_core::RenderDimension;
use avatar_pipeline::{AppController, PipelineTopic};
use nsh_core::{
    desktop::{WindowAttributes, WindowLevel},
    prelude::*,
};
use nsh_gpu::GpuViewExt;

use crate::core;

pub(crate) fn obs_window_attributes() -> WindowAttributes {
    let mut attrs = WindowAttributes::default();
    attrs.title = Some(core::OBS_WINDOW_TITLE.to_owned());
    attrs.transparent = Some(true);
    attrs.shadow = Some(false);
    attrs.level = Some(WindowLevel::Normal);
    attrs.resizable = Some(true);
    attrs.movable = Some(true);
    attrs.minimizable = Some(true);
    attrs.maximizable = Some(true);
    attrs.closable = Some(true);
    attrs.focusable = Some(true);
    attrs.taskbar = Some(true);
    attrs.activate = Some(false);
    attrs.close_on_press = Some(false);
    attrs.close_on_escape = Some(false);
    attrs
}

pub(crate) fn obs_window_content(controller: AppController) -> impl IntoElement {
    let (init_has, init_ready, init_dim) = controller.obs_content_status();
    let has_content = signal(init_has);
    let content_ready = signal(init_ready);
    let active_dim = signal(init_dim);

    // Event-driven refresh on scene/rig/3D/OBS changes, plus a light check until GPU upload completes.
    let mut sub = controller.subscribe_events(&[
        PipelineTopic::ObsOutput,
        PipelineTopic::Scene,
        PipelineTopic::Rig,
        PipelineTopic::Models3d,
    ]);
    let sub_ctrl = controller.clone();
    spawn(async move {
        while sub.changed().await.is_some() {
            let (loaded, ready, dim) = sub_ctrl.obs_content_status();
            has_content.set(loaded);
            content_ready.set(ready);
            active_dim.set(dim);
        }
    });

    let poll_ctrl = controller.clone();
    let _ready_poll = set_interval(Duration::from_millis(250), move || {
        let (loaded, ready, dim) = poll_ctrl.obs_content_status();
        if has_content.get() != loaded {
            has_content.set(loaded);
        }
        if content_ready.get() != ready {
            content_ready.set(ready);
        }
        if active_dim.get() != dim {
            active_dim.set(dim);
        }
    });

    view()
        .relative()
        .flex()
        .flex_col()
        .size_full()
        .overflow_hidden()
        .child(
            gpu_view()
                .renderer(move || controller.build_obs_gpu_renderer())
                .flex_1()
                .w_full()
                .h_full(),
        )
        .child(when(
            move || !content_ready.get(),
            move || status_pill(has_content, active_dim),
        ))
}

fn status_pill(has_content: Signal<bool>, dim: Signal<RenderDimension>) -> impl IntoElement {
    view()
        .absolute()
        .bottom(px(18.0))
        .left(px(0.0))
        .right(px(0.0))
        .flex()
        .items_center()
        .justify_center()
        .pointer_events(PointerEvents::None)
        .child(
            view()
                .px(px(12.0))
                .py(px(6.0))
                .rounded(px(999.0))
                .bg(rgba(0x181c26c8))
                .child(
                    text(move || {
                        SharedString::from(match (dim.get(), has_content.get()) {
                            (RenderDimension::Mode2D, true) => "OBS 输出：正在准备 2D 角色…",
                            (RenderDimension::Mode2D, false) => "OBS 输出：请先在 2D 工作区加载角色",
                            (RenderDimension::Mode3D, true) => "OBS 输出：正在准备 3D 转 2D 画面…",
                            (RenderDimension::Mode3D, false) => "OBS 输出：请先在 3D 工作区导入模型",
                        })
                    })
                    .text_xs()
                    .text_color(rgb(0xf4f6fb)),
                ),
        )
}
