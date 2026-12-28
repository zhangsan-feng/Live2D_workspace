//! 3D Material and Texture inspector: toggle textures, per-material visibility, replace/restore albedo.

use nsh_core::{
    file_dialog::{FileFilter, OpenDialog},
    prelude::*,
};

use super::{b3d_action, b3d_toggle, core::OutlinerItem, properties_panels::panel_card};
use crate::core::AppController;
use crate::main_window::{WorkbenchSignals, widgets::*};

fn active_model_index(controller: &AppController, ui: WorkbenchSignals) -> Option<usize> {
    let count = controller.objects_3d().len();
    if count == 0 {
        return None;
    }
    match ui.w3d.selected.get() {
        OutlinerItem::Model(i) if i < count => Some(i),
        _ => Some(0),
    }
}

fn pick_replacement_texture(
    controller: AppController,
    ui: WorkbenchSignals,
    obj_idx: usize,
    mat_idx: usize,
) {
    let mut dialog = OpenDialog::files()
        .title("替换材质基础贴图")
        .multiple(false)
        .filter(FileFilter::new(
            "贴图图片",
            ["png", "jpg", "jpeg", "bmp", "tga", "webp"],
        ));
    if let Ok(models) = std::path::Path::new("models/3D").canonicalize() {
        dialog = dialog.directory(models);
    }
    let pick = pick_paths(dialog);
    spawn(async move {
        if let Ok(Some(paths)) = pick.await
            && let Some(path) = paths.into_iter().next()
        {
            let name = path
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned();
            controller.replace_material_texture_3d(obj_idx, mat_idx, Some(path));
            ui.w3d.set_hint(format!("已替换材质 #{mat_idx} 贴图：{name}"));
            ui.model_revision.update(|n| *n = n.wrapping_add(1));
        }
    });
}

pub(super) fn materials_panel(controller: AppController, ui: WorkbenchSignals) -> impl IntoElement {
    let w3d = ui.w3d;
    let c_tex = controller.clone();
    let c_list = controller;

    view()
        .flex()
        .flex_col()
        .w_full()
        .gap(px(6.0))
        .child(
            panel_card()
                .p(px(8.0))
                .gap(px(6.0))
                .child(
                    view()
                        .flex()
                        .flex_row()
                        .items_center()
                        .justify_between()
                        .child(
                            text("材质与贴图管理")
                                .text_xs()
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(rgb(B3D_TEXT_PRIMARY)),
                        )
                        .child(b3d_toggle(
                            "显示贴图",
                            move || w3d.render_opts.get().textures_enabled,
                            move || {
                                let o = c_tex.update_render_options_3d(|o| {
                                    o.textures_enabled = !o.textures_enabled;
                                });
                                w3d.render_opts.set(o);
                            },
                        )),
                ),
        )
        .child(dynamic(move || {
            let _ = ui.model_revision.get();
            let Some(obj_idx) = active_model_index(&c_list, ui) else {
                return vec![
                    panel_card()
                        .p(px(8.0))
                        .child(
                            text("尚未加载 3D 模型；请先在大纲视图加载模型。")
                                .text_xs()
                                .text_color(rgb(B3D_TEXT_MUTED)),
                        )
                        .into_element(),
                ];
            };
            let mats = c_list.model_materials_3d(obj_idx);
            let tex_count = mats.iter().filter(|m| m.texture_name.is_some()).count();
            let mut card = panel_card().p(px(6.0)).gap(px(4.0)).child(
                text(format!("共 {} 个材质 · {} 张已绑定贴图", mats.len(), tex_count))
                    .text_xs()
                    .text_color(rgb(B3D_TEXT_SECONDARY)),
            );

            for mat in mats {
                let mat_idx = mat.index;
                let c_vis = c_list.clone();
                let c_rep = c_list.clone();
                let c_rst = c_list.clone();
                let tex_label = mat
                    .texture_name
                    .as_deref()
                    .unwrap_or("无贴图（纯漫反射）")
                    .to_owned();
                card = card.child(
                    view()
                        .flex()
                        .flex_col()
                        .w_full()
                        .p(px(5.0))
                        .gap(px(3.0))
                        .rounded(px(B3D_CONTROL_RADIUS))
                        .bg(rgb(if mat.visible {
                            B3D_BG_PANEL
                        } else {
                            B3D_BG_FIELD
                        }))
                        .border(px(1.0))
                        .border_color(rgb(B3D_BORDER_DARK))
                        .child(
                            view()
                                .flex()
                                .flex_row()
                                .items_center()
                                .justify_between()
                                .gap(px(4.0))
                                .child(
                                    text(format!("#{} {} ({}面)", mat_idx, mat.name, mat.triangles))
                                        .text_xs()
                                        .truncate()
                                        .text_color(rgb(if mat.visible {
                                            B3D_TEXT_PRIMARY
                                        } else {
                                            B3D_TEXT_MUTED
                                        })),
                                )
                                .child(b3d_action(
                                    if mat.visible { "显" } else { "隐" },
                                    move || {
                                        c_vis.toggle_material_3d(obj_idx, mat_idx);
                                    },
                                )),
                        )
                        .child(
                            view()
                                .flex()
                                .flex_row()
                                .items_center()
                                .justify_between()
                                .gap(px(4.0))
                                .child(
                                    text(tex_label)
                                        .text_xs()
                                        .truncate()
                                        .text_color(rgb(if mat.overridden {
                                            B3D_ORANGE
                                        } else {
                                            B3D_TEXT_MUTED
                                        })),
                                )
                                .child(
                                    view()
                                        .flex()
                                        .flex_row()
                                        .gap(px(3.0))
                                        .child(b3d_action("换图", move || {
                                            pick_replacement_texture(
                                                c_rep.clone(),
                                                ui,
                                                obj_idx,
                                                mat_idx,
                                            );
                                        }))
                                        .child(when(
                                            move || mat.overridden,
                                            move || {
                                                let rst = c_rst.clone();
                                                b3d_action("还原", move || {
                                                    rst.restore_material_texture_3d(
                                                        obj_idx, mat_idx,
                                                    );
                                                })
                                            },
                                        )),
                                ),
                        ),
                );
            }
            vec![card.into_element()]
        }))
}
