//! Layer visibility toggle list and texture inspector tab (`图层`) for the 2D Live2D inspector.

use nsh_core::prelude::*;

use super::{WorkbenchSignals, live2d_inspector::l2d_pill_button, widgets::*};
use crate::core::AppController;

/// Tab 4: Layer visibility toggle list and texture inspection.
pub fn layers_tab(controller: AppController, ui: WorkbenchSignals) -> impl IntoElement {
    let show_textures = ui.live2d_show_textures;
    let summary_ctrl = controller.clone();
    let list_ctrl = controller;

    view()
        .flex()
        .flex_col()
        .w_full()
        .gap(px(10.0))
        .child(
            view()
                .flex()
                .flex_row()
                .w_full()
                .gap(px(6.0))
                .child(
                    l2d_pill_button(
                        || SharedString::from("部件图层"),
                        move || !show_textures.get(),
                        move || show_textures.set(false),
                    )
                    .flex_1(),
                )
                .child(
                    l2d_pill_button(
                        || SharedString::from("贴图资源"),
                        move || show_textures.get(),
                        move || show_textures.set(true),
                    )
                    .flex_1(),
                ),
        )
        .child(
            text(move || {
                let _ = ui.live2d_revision.get();
                let meta = summary_ctrl.live2d_meta();
                if meta.loaded {
                    SharedString::from(format!(
                        "{} · {}×{} · {} 个部件",
                        meta.display_name,
                        meta.canvas_width,
                        meta.canvas_height,
                        meta.layers.len()
                    ))
                } else {
                    SharedString::from("未加载角色")
                }
            })
            .text_xs()
            .text_color(rgb(L2D_TEXT_MUTED)),
        )
        .child(
            view()
                .flex()
                .flex_col()
                .w_full()
                .gap(px(4.0))
                .child(dynamic(move || {
                    let _ = ui.live2d_revision.get();
                    if show_textures.get() {
                        build_texture_list(&list_ctrl)
                    } else {
                        build_layer_list(&list_ctrl, ui)
                    }
                })),
        )
}

fn build_layer_list(controller: &AppController, ui: WorkbenchSignals) -> Vec<AnyElement> {
    let live_layers = controller.live2d_layers();
    if !live_layers.is_empty() {
        return live_layers
            .into_iter()
            .map(|entry| {
                let layer_id = entry.id.clone();
                let vis_id = entry.id.clone();
                let mask_tag = if entry.is_clipped { " · 遮罩" } else { "" };
                let title = if entry.name_zh != entry.id {
                    format!("{}{mask_tag}", entry.name_zh)
                } else {
                    format!("{}{mask_tag}", entry.id)
                };
                let label = SharedString::from(title);
                let ctrl = controller.clone();
                let vis_ctrl = controller.clone();
                view()
                    .flex()
                    .flex_row()
                    .w_full()
                    .px(px(10.0))
                    .py(px(6.0))
                    .items_center()
                    .justify_between()
                    .rounded(px(8.0))
                    .bg(rgb(L2D_BG_CARD))
                    .border(px(1.0))
                    .border_color(rgb(L2D_BORDER_SOFT))
                    .cursor_pointer()
                    .hover(|s| s.bg(rgb(L2D_BG_HOVER)))
                    .on_press(move || {
                        ctrl.toggle_layer(&layer_id);
                        ui.layer_revision.update(|n| *n = n.wrapping_add(1));
                    })
                    .child(
                        view().flex_1().min_w(px(0.0)).overflow_hidden().child(
                            text(label)
                                .text_xs()
                                .truncate()
                                .text_color(rgb(L2D_TEXT_PRIMARY)),
                        ),
                    )
                    .child(
                        text(move || {
                            let _ = ui.layer_revision.get();
                            SharedString::from(if vis_ctrl.is_layer_visible(&vis_id) {
                                "显示"
                            } else {
                                "隐藏"
                            })
                        })
                        .text_xs()
                        .text_color(rgb(L2D_ACCENT_TEXT)),
                    )
                    .into_element()
            })
            .collect();
    }

    Vec::new()
}

fn build_texture_list(controller: &AppController) -> Vec<AnyElement> {
    let live_tex = controller.live2d_textures();
    if !live_tex.is_empty() {
        return live_tex
            .into_iter()
            .map(|tex| {
                let summary = format!("{} · {}×{}", tex.part_id, tex.width, tex.height);
                view()
                    .w_full()
                    .px(px(10.0))
                    .py(px(6.0))
                    .rounded(px(8.0))
                    .bg(rgb(L2D_BG_CARD))
                    .border(px(1.0))
                    .border_color(rgb(L2D_BORDER_SOFT))
                    .child(
                        text(SharedString::from(summary))
                            .text_xs()
                            .truncate()
                            .text_color(rgb(L2D_TEXT_SECONDARY)),
                    )
                    .into_element()
            })
            .collect();
    }

    Vec::new()
}
