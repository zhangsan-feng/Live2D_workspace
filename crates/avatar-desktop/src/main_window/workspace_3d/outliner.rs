//! Blender-style Outliner (Scene Collection tree) stacked at the top-right of the 3D dock.

use avatar_core::scene3d::PreviewCameraSource3D;
use nsh_core::{
    file_dialog::{FileFilter, OpenDialog},
    prelude::*,
};

use super::{b3d_action, core::{OutlinerItem, PropertiesTab3D}, header_strip};
use crate::core::AppController;
use crate::main_window::{WorkbenchSignals, widgets::*};

pub fn import_models_3d(controller: AppController, ui: WorkbenchSignals) {
    let mut dialog = OpenDialog::files()
        .title("添加 3D 模型（可多选）")
        .multiple(true)
        .filter(FileFilter::new("3D 网格模型", ["obj", "glb", "vrm", "pmx"]));
    if let Ok(models) = std::path::Path::new("models").canonicalize() {
        dialog = dialog.directory(models);
    }
    let pick = pick_paths(dialog);
    spawn(async move {
        match pick.await {
            Ok(Some(paths)) => {
                let mut count = 0;
                let mut errors = Vec::new();
                ui.import_status.set(SharedString::from("正在加载 3D 模型…"));
                for p in paths {
                    let worker = controller.clone();
                    let path = p.clone();
                    let result = crate::background_task::BlockingTask::spawn(move || {
                        worker.import_model_3d(&path)
                    }).await;
                    match result {
                        Ok(()) => {
                            count += 1;
                            log::info!("3D model imported: {}", p.display());
                        }
                        Err(e) => {
                            log::error!("3D model import failed: {}: {e}", p.display());
                            errors.push(format!(
                                "{}: {e}",
                                p.file_name().unwrap_or_default().to_string_lossy()
                            ));
                        }
                    }
                }
                let msg = if errors.is_empty() {
                    format!("已添加 {count} 个 3D 模型")
                } else {
                    format!("已添加 {count} 个；失败：{}", errors.join("；"))
                };
                ui.import_status.set(SharedString::from(msg.clone()));
                ui.w3d.set_hint(msg);
                let total = controller.objects_3d().len();
                if total > 0 {
                    ui.w3d.selected.set(OutlinerItem::Model(total - 1));
                }
                ui.model_revision.update(|n| *n = n.wrapping_add(1));
            }
            Ok(None) => {}
            Err(e) => {
                let msg = format!("文件选择失败：{e}");
                ui.import_status.set(SharedString::from(msg.clone()));
                ui.w3d.set_hint(msg);
            }
        }
    });
}

fn mini_icon_btn(glyph: &'static str, color: u32, on_click: impl Fn() + 'static) -> impl IntoElement {
    view()
        .flex_none()
        .w(px(20.0))
        .h(px(18.0))
        .rounded(px(B3D_CONTROL_RADIUS))
        .items_center()
        .justify_center()
        .cursor_pointer()
        .hover(|s| s.bg(rgb(B3D_BG_HOVER)))
        .on_press(on_click)
        .child(text(glyph).text_xs().text_color(rgb(color)))
}

fn outliner_row(
    indent: f32,
    icon: &'static str,
    icon_color: u32,
    label: String,
    alt_bg: bool,
    selected: impl Fn() -> bool + Copy + 'static,
    on_select: impl Fn() + 'static,
    trailing: View,
) -> impl IntoElement {
    view()
        .flex()
        .flex_row()
        .w_full()
        .h(px(23.0))
        .pl(px(indent))
        .pr(px(6.0))
        .gap(px(5.0))
        .items_center()
        .cursor_pointer()
        .bg(move || {
            rgb(if selected() {
                B3D_SELECTED_ROW
            } else if alt_bg {
                B3D_BG_ROW_ALT
            } else {
                B3D_BG_PANEL
            })
        })
        .hover(|s| s.bg(rgb(B3D_BG_HOVER)))
        .on_press(on_select)
        .child(text(icon).text_xs().text_color(rgb(icon_color)))
        .child(
            view()
                .flex_1()
                .min_w(px(0.0))
                .overflow_hidden()
                .child(
                    text(label)
                        .text_xs()
                        .truncate()
                        .text_color(move || {
                            rgb(if selected() {
                                0xffffff
                            } else {
                                B3D_TEXT_PRIMARY
                            })
                        }),
                ),
        )
        .child(trailing)
}

pub(super) fn outliner_panel(controller: AppController, ui: WorkbenchSignals) -> impl IntoElement {
    let w3d = ui.w3d;
    let import_ctrl = controller.clone();
    let quick_ctrl = controller.clone();
    let cam_ctrl = controller.clone();
    let light_ctrl = controller.clone();
    let list_ctrl = controller;
    let discovered = signal(None::<Vec<avatar_asset::model3d::DiscoveredModel3D>>);
    let scan = quick_ctrl.clone();
    spawn(async move {
        let items = crate::background_task::BlockingTask::spawn(move || {
            scan.discovered_models_3d().into_iter().take(4).collect::<Vec<_>>()
        }).await;
        discovered.set(Some(items));
    });
    let quick_bar = dynamic(move || {
        let Some(items) = discovered.get() else {
            return Vec::new();
        };
        vec![quick_models(quick_ctrl.clone(), ui, items)]
    });

    view()
        .flex()
        .flex_col()
        .flex_1()
        .w_full()
        .min_h(px(0.0))
        .overflow_hidden()
        // Outliner header
        .child(
            header_strip()
                .justify_between()
                .child(
                    text("大纲视图")
                        .text_xs()
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(rgb(B3D_TEXT_PRIMARY)),
                )
                .child(
                    view()
                        .flex()
                        .flex_1()
                        .mx(px(6.0))
                        .h(px(19.0))
                        .px(px(6.0))
                        .items_center()
                        .rounded(px(B3D_CONTROL_RADIUS))
                        .bg(rgb(B3D_BG_FIELD))
                        .border(px(1.0))
                        .border_color(rgb(B3D_BORDER))
                        .cursor_pointer()
                        .on_press(move || w3d.set_hint("占位：大纲搜索过滤待接入"))
                        .child(text("⌕ 搜索…").text_xs().text_color(rgb(B3D_TEXT_MUTED))),
                )
                .child(b3d_action("+ 导入", move || {
                    import_models_3d(import_ctrl.clone(), ui);
                })),
        )
        .child(quick_bar)
        // Scene Collection tree
        .child(
            scroll().flex_1().min_h(px(0.0)).w_full().child(
                view()
                    .flex()
                    .flex_col()
                    .w_full()
                    // Root: Scene Collection
                    .child(
                        view()
                            .flex()
                            .flex_row()
                            .w_full()
                            .h(px(23.0))
                            .px(px(8.0))
                            .gap(px(5.0))
                            .items_center()
                            .bg(rgb(B3D_BG_PANEL))
                            .child(text("▾").text_xs().text_color(rgb(B3D_TEXT_MUTED)))
                            .child(text("▤").text_xs().text_color(rgb(B3D_TEXT_SECONDARY)))
                            .child(
                                text("场景集合 (Scene Collection)")
                                    .text_xs()
                                    .text_color(rgb(B3D_TEXT_PRIMARY)),
                            ),
                    )
                    // Default Collection
                    .child(
                        view()
                            .flex()
                            .flex_row()
                            .w_full()
                            .h(px(23.0))
                            .pl(px(18.0))
                            .pr(px(8.0))
                            .gap(px(5.0))
                            .items_center()
                            .cursor_pointer()
                            .bg(rgb(B3D_BG_ROW_ALT))
                            .hover(|s| s.bg(rgb(B3D_BG_HOVER)))
                            .on_press(move || {
                                w3d.collection_expanded.set(!w3d.collection_expanded.get());
                            })
                            .child(
                                text(move || {
                                    SharedString::from(if w3d.collection_expanded.get() {
                                        "▾"
                                    } else {
                                        "▸"
                                    })
                                })
                                .text_xs()
                                .text_color(rgb(B3D_TEXT_MUTED)),
                            )
                            .child(text("▣").text_xs().text_color(rgb(B3D_TEXT_PRIMARY)))
                            .child(
                                text("Collection")
                                    .text_xs()
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(rgb(B3D_TEXT_PRIMARY)),
                            ),
                    )
                    // Collection children
                    .child(when(
                        move || w3d.collection_expanded.get(),
                        move || {
                            let cam_select = cam_ctrl.clone();
                            let cam_focus = cam_ctrl.clone();
                            let light_toggle = light_ctrl.clone();
                            let models_ctrl = list_ctrl.clone();
                            view()
                                .flex()
                                .flex_col()
                                .w_full()
                                // Camera item (click opens Render tab with custom camera controls)
                                .child(outliner_row(
                                    30.0,
                                    "🎥",
                                    B3D_AXIS_Y,
                                    "Camera（渲染相机）".to_owned(),
                                    false,
                                    move || w3d.selected.get() == OutlinerItem::Camera,
                                    move || {
                                        w3d.selected.set(OutlinerItem::Camera);
                                        let o = cam_select.set_preview_camera_source_3d(
                                            PreviewCameraSource3D::CustomCamera,
                                        );
                                        w3d.render_opts.set(o);
                                        w3d.props_tab.set(PropertiesTab3D::Render);
                                        w3d.set_hint(
                                            "已切换至指定相机（右侧「渲」面板可调机位与实时预览）",
                                        );
                                    },
                                    view()
                                        .flex()
                                        .flex_row()
                                        .gap(px(2.0))
                                        .child(mini_icon_btn(
                                            "📷",
                                            B3D_ORANGE,
                                            move || {
                                                let on = cam_focus.toggle_preview_2d_3d();
                                                w3d.render_opts.set(cam_focus.render_options_3d());
                                                w3d.set_hint(if on {
                                                    "已进入渲染相机预览"
                                                } else {
                                                    "已退出渲染相机预览"
                                                });
                                            },
                                        )),
                                ))
                                // Light item (wired to real toggle_lighting)
                                .child(outliner_row(
                                    30.0,
                                    "☀",
                                    B3D_ORANGE,
                                    "Light".to_owned(),
                                    true,
                                    move || w3d.selected.get() == OutlinerItem::Light,
                                    move || w3d.selected.set(OutlinerItem::Light),
                                    view().flex().flex_row().gap(px(2.0)).child(
                                        view()
                                            .flex_none()
                                            .w(px(20.0))
                                            .h(px(18.0))
                                            .rounded(px(B3D_CONTROL_RADIUS))
                                            .items_center()
                                            .justify_center()
                                            .cursor_pointer()
                                            .hover(|s| s.bg(rgb(B3D_BG_HOVER)))
                                            .on_press(move || {
                                                let on = light_toggle.toggle_lighting();
                                                ui.lighting_on.set(on);
                                                w3d.set_hint(if on {
                                                    "灯光已开启"
                                                } else {
                                                    "灯光已关闭"
                                                });
                                            })
                                            .child(
                                                text(move || {
                                                    SharedString::from(if ui.lighting_on.get() {
                                                        "◉"
                                                    } else {
                                                        "○"
                                                    })
                                                })
                                                .text_xs()
                                                .text_color(move || {
                                                    rgb(if ui.lighting_on.get() {
                                                        B3D_TEXT_PRIMARY
                                                    } else {
                                                        B3D_TEXT_MUTED
                                                    })
                                                }),
                                            ),
                                    ),
                                ))
                                // Real imported 3D models or default Cube placeholder
                                .child(dynamic(move || {
                                    let _ = ui.model_revision.get();
                                    let items = models_ctrl.objects_3d();
                                    if items.is_empty() {
                                        return vec![
                                            outliner_row(
                                                30.0,
                                                "◇",
                                                B3D_ORANGE,
                                                "Cube（占位网格）".to_owned(),
                                                false,
                                                move || {
                                                    w3d.selected.get()
                                                        == OutlinerItem::PlaceholderCube
                                                },
                                                move || {
                                                    w3d.selected.set(OutlinerItem::PlaceholderCube);
                                                },
                                                view().flex().flex_row().gap(px(2.0)).child(
                                                    text("◉")
                                                        .text_xs()
                                                        .text_color(rgb(B3D_TEXT_MUTED)),
                                                ),
                                            )
                                            .into_element(),
                                        ];
                                    }
                                    items
                                        .into_iter()
                                        .enumerate()
                                        .map(|(index, (name, triangles, visible))| {
                                            let select_c = models_ctrl.clone();
                                            let toggle = models_ctrl.clone();
                                            let focus = models_ctrl.clone();
                                            let remove = models_ctrl.clone();
                                            let label = format!("{name} ({triangles})");
                                            outliner_row(
                                                30.0,
                                                "◇",
                                                B3D_ORANGE,
                                                label,
                                                index % 2 == 1,
                                                move || {
                                                    w3d.selected.get() == OutlinerItem::Model(index)
                                                },
                                                move || {
                                                    w3d.selected.set(OutlinerItem::Model(index));
                                                    select_c.select_model_3d(Some(index));
                                                    w3d.props_tab.set(PropertiesTab3D::Object);
                                                    w3d.set_hint(
                                                        "已选中人物：可拖动 3D 视口 X/Y/Z 轴或在「物」面板精调",
                                                    );
                                                },
                                                view()
                                                    .flex()
                                                    .flex_row()
                                                    .items_center()
                                                    .gap(px(2.0))
                                                    .child(mini_icon_btn(
                                                        if visible { "◉" } else { "○" },
                                                        if visible {
                                                            B3D_TEXT_PRIMARY
                                                        } else {
                                                            B3D_TEXT_MUTED
                                                        },
                                                        move || {
                                                            toggle.toggle_model_3d(index);
                                                            ui.model_revision
                                                                .update(|n| *n = n.wrapping_add(1));
                                                        },
                                                    ))
                                                    .child(mini_icon_btn(
                                                        "⌖",
                                                        B3D_TEXT_SECONDARY,
                                                        move || focus.focus_model_3d(index),
                                                    ))
                                                    .child(mini_icon_btn(
                                                        "×",
                                                        B3D_TEXT_MUTED,
                                                        move || {
                                                            remove.remove_model_3d(index);
                                                            if w3d.selected.get()
                                                                == OutlinerItem::Model(index)
                                                            {
                                                                w3d.selected.set(
                                                                    OutlinerItem::PlaceholderCube,
                                                                );
                                                            }
                                                            ui.model_revision
                                                                .update(|n| *n = n.wrapping_add(1));
                                                        },
                                                    )),
                                            )
                                            .into_element()
                                        })
                                        .collect::<Vec<_>>()
                                }))
                        },
                    )),
            ),
        )
        // Compact import status footer
        .child(
            view()
                .flex_none()
                .w_full()
                .px(px(8.0))
                .py(px(3.0))
                .bg(rgb(B3D_BG_HEADER))
                .border_t(px(1.0))
                .border_color(rgb(B3D_BORDER_DARK))
                .child(
                    text(move || ui.import_status.get())
                        .text_xs()
                        .truncate()
                        .text_color(rgb(B3D_TEXT_MUTED)),
                ),
        )
}


fn quick_models(
    quick_ctrl: AppController,
    ui: WorkbenchSignals,
    discovered: Vec<avatar_asset::model3d::DiscoveredModel3D>,
) -> impl IntoElement {
    let mut quick_bar = view()
        .flex()
        .flex_none()
        .flex_row()
        .flex_wrap()
        .w_full()
        .px(px(6.0))
        .py(px(4.0))
        .gap(px(4.0))
        .items_center()
        .bg(rgb(B3D_BG_FIELD))
        .border_b(px(1.0))
        .border_color(rgb(B3D_BORDER_DARK));
    if discovered.is_empty() {
        quick_bar = quick_bar.child(
            text("models/3D/ 未发现本地模型")
                .text_xs()
                .text_color(rgb(B3D_TEXT_MUTED)),
        );
    } else {
        quick_bar = quick_bar.child(text("快捷测试:").text_xs().text_color(rgb(B3D_TEXT_MUTED)));
        for item in discovered {
            let load_c = quick_ctrl.clone();
            let path = item.path.clone();
            let short = if item.name.contains("red") || item.name.contains("红") {
                "达妮娅(红)".to_owned()
            } else if item.name.contains("blue") || item.name.contains("蓝") {
                "达妮娅(蓝)".to_owned()
            } else {
                item.name.chars().take(10).collect()
            };
            quick_bar = quick_bar.child(
                view()
                    .flex_none()
                    .px(px(6.0))
                    .py(px(2.0))
                    .rounded(px(B3D_CONTROL_RADIUS))
                    .bg(rgb(B3D_BG_SUBPANEL))
                    .border(px(1.0))
                    .border_color(rgb(B3D_BORDER))
                    .cursor_pointer()
                    .hover(|s| s.bg(rgb(B3D_BG_HOVER)))
                    .on_press(move || {
                        let c = load_c.clone();
                        let p = path.clone();
                        ui.import_status.set(SharedString::from("正在加载 3D 模型…"));
                        spawn(async move {
                            let worker = c.clone();
                            let res = crate::background_task::BlockingTask::spawn(move || {
                                worker.import_model_3d(&p)
                            }).await;
                            match res {
                                Ok(()) => {
                                    let total = c.objects_3d().len();
                                    if total > 0 {
                                        ui.w3d.selected.set(OutlinerItem::Model(total - 1));
                                    }
                                    ui.import_status.set(SharedString::from("模型加载完成"));
                                    ui.w3d.set_hint("已加载 3D 测试模型（右侧可调三渲二/灯光/骨骼/贴图）");
                                    ui.model_revision.update(|n| *n = n.wrapping_add(1));
                                }
                                Err(e) => {
                                    ui.import_status.set(SharedString::from(format!("加载失败：{e}")));
                                }
                            }
                        });
                    })
                    .child(text(short).text_xs().text_color(rgb(B3D_TEXT_PRIMARY))),
            );
        }
    }
    quick_bar
}
