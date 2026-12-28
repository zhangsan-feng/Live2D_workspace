//! Slim Blender-style bottom status bar for the 3D workspace.

use nsh_core::prelude::*;

use crate::core::AppController;
use crate::main_window::{WorkbenchSignals, widgets::*};

pub fn status_bar(controller: AppController, ui: WorkbenchSignals) -> impl IntoElement {
    let w3d = ui.w3d;

    view()
        .flex()
        .flex_none()
        .flex_row()
        .w_full()
        .h(px(B3D_STATUS_HEIGHT))
        .px(px(10.0))
        .items_center()
        .justify_between()
        .bg(rgb(B3D_STATUS_BG))
        .border_t(px(1.0))
        .border_color(rgb(B3D_BORDER_DARK))
        .child(
            view()
                .flex()
                .flex_row()
                .items_center()
                .gap(px(12.0))
                .child(
                    text(move || w3d.status_hint.get())
                        .text_xs()
                        .text_color(rgb(B3D_TEXT_SECONDARY)),
                )
                .child(
                    text("中键旋转 · Shift+中键平移 · 滚轮缩放")
                        .text_xs()
                        .text_color(rgb(B3D_TEXT_MUTED)),
                ),
        )
        .child(
            view()
                .flex()
                .flex_row()
                .items_center()
                .gap(px(10.0))
                .child(
                    text(move || {
                        let _ = ui.model_revision.get();
                        let objects = controller.objects_3d();
                        let tris: usize = objects.iter().map(|o| o.1).sum();
                        let fps = ui.live2d_fps.get();
                        SharedString::from(format!(
                            "物体 {} · 三角面 {} · {} FPS",
                            objects.len(),
                            tris,
                            fps
                        ))
                    })
                    .text_xs()
                    .text_color(rgb(B3D_TEXT_MUTED)),
                )
                .child(
                    text("3D Layout")
                        .text_xs()
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(rgb(B3D_TEXT_SECONDARY)),
                ),
        )
}
