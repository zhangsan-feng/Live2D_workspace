//! Inspector for the viewport-authored local Warp lattice of a group or artwork node.
use super::properties::{apply, row};
use super::*;
use avatar_core::live2d::layer_tree::local_warp::{LocalWarp, NamedWarp};
use avatar_pipeline::{LayerTreeEdit, LayerTreeSnapshot};

pub(super) fn panel(
    c: &AppController,
    ui: WorkbenchSignals,
    snap: &LayerTreeSnapshot,
    node: NodeId,
    status: Signal<SharedString>,
) -> View {
    let stack = &snap.tree.nodes[node].capabilities.local_warps;
    let open_grid = ui
        .warp_editor
        .grid
        .get()
        .filter(|(n, _)| *n == node)
        .map(|(_, id)| id);
    let mut list = view()
        .flex()
        .flex_col()
        .gap(px(4.0))
        .p(px(5.0))
        .rounded(px(4.0))
        .bg(rgb(L2D_BG_CARD))
        .child(
            view()
                .flex()
                .flex_row()
                .items_center()
                .gap(px(4.0))
                .child(
                    text(format!("网格列表 ({})", stack.0.len()))
                        .text_xs()
                        .font_weight(FontWeight::MEDIUM)
                        .flex_1(),
                )
                .child({
                    let c = c.clone();
                    let revision = snap.model_revision;
                    tree_view::mini_btn("＋ 新建网格", move || {
                        let fresh = c.layer_tree_snapshot();
                        if fresh.model_revision != revision || ui.layer_selected_node.get() != node
                        {
                            return;
                        }
                        let Some(grid) = fresh
                            .tree
                            .node(node)
                            .and_then(|n| n.capabilities.local_warps.next_id())
                        else {
                            status.set("网格数量已达上限".into());
                            return;
                        };
                        let pose = match c.current_local_warp_pose(revision, node, None) {
                            Ok(pose) => pose,
                            Err(e) => {
                                status.set(e.into());
                                return;
                            }
                        };
                        match c.edit_layer_tree_batch(vec![
                            LayerTreeEdit::SetLocalWarp {
                                node,
                                grid,
                                warp: Some(LocalWarp::default()),
                            },
                            LayerTreeEdit::SetLocalWarpPose { node, grid, pose },
                        ]) {
                            Ok(_) => {
                                status.set("".into());
                                ui.layer_revision.update(|r| *r = r.wrapping_add(1));
                            }
                            Err(e) => status.set(e.into()),
                        }
                        if status.get().is_empty() {
                            begin_viewport_edit(ui, node, grid);
                            ui.warp_editor.base_mode.set(true);
                        }
                    })
                }),
        );
    for entry in &stack.0 {
        let grid = entry.id;
        let open = open_grid == Some(grid);
        let enabled = entry.warp.enabled;
        let ctrl = c.clone();
        let revision = snap.model_revision;
        let header = view()
            .flex()
            .flex_row()
            .items_center()
            .gap(px(6.0))
            .w_full()
            .px(px(7.0))
            .py(px(6.0))
            .rounded(px(4.0))
            .bg(rgb(if open { L2D_BG_HOVER } else { L2D_BG_CONTROL }))
            .cursor_pointer()
            .hover(|v| v.bg(rgb(L2D_BG_HOVER)))
            .child(
                text(entry.name.clone())
                    .text_xs()
                    .font_weight(FontWeight::MEDIUM)
                    .flex_1()
                    .truncate(),
            )
            .child(
                text(if enabled { "启用" } else { "停用" })
                    .text_xs()
                    .text_color(rgb(if enabled {
                        L2D_ACCENT_TEXT
                    } else {
                        L2D_TEXT_MUTED
                    })),
            )
            .child(
                text(if open { "▾" } else { "▸" })
                    .text_xs()
                    .text_color(rgb(L2D_TEXT_SECONDARY)),
            )
            .on_press(move || {
                if open {
                    ui.warp_editor.reset();
                } else {
                    restore_pose(&ctrl, ui, revision, node, grid, status);
                    ui.warp_editor.grid.set(Some((node, grid)));
                    ui.warp_editor.selected.set(None);
                    ui.warp_editor.posed.set(None);
                    ui.warp_editor.base_mode.set(false);
                    ui.warp_editor.enabled.set(enabled);
                    if enabled {
                        ui.skeleton_ui.viewport.set(false);
                    }
                }
            });
        let mut section = view()
            .flex()
            .flex_col()
            .w_full()
            .rounded(px(5.0))
            .border(px(1.0))
            .border_color(rgb(if open {
                L2D_ACCENT_TEXT
            } else {
                L2D_BORDER_SOFT
            }))
            .bg(rgb(L2D_BG_CONTROL))
            .child(header);
        if open {
            section = section.child(
                view()
                    .flex()
                    .flex_col()
                    .w_full()
                    .p(px(5.0))
                    .gap(px(4.0))
                    .child(grid_details(c, ui, snap, node, entry, status)),
            );
        }
        list = list.child(section);
    }
    list
}

fn grid_details(
    c: &AppController,
    ui: WorkbenchSignals,
    snap: &LayerTreeSnapshot,
    node: NodeId,
    entry: &NamedWarp,
    status: Signal<SharedString>,
) -> View {
    let grid = entry.id;
    let warp = entry.warp.clone();
    let name = entry.name.clone();
    let rename = c.clone();
    let enabled = warp.enabled;
    let mut toggled = warp.clone();
    toggled.enabled = !enabled;
    let ctrl = c.clone();
    let reset = c.clone();
    let remove = c.clone();
    let mut neutral = warp.clone();
    neutral.offsets.fill([0.0; 2]);
    let mut panel = view()
        .flex()
        .flex_col()
        .gap(px(4.0))
        .child(row(
            "网格名称",
            super::properties::editable(
                format!("grid-name-{node}-{grid}-{name}"),
                name,
                move |s| {
                    apply(
                        &rename,
                        ui,
                        status,
                        LayerTreeEdit::RenameLocalWarp {
                            node,
                            grid,
                            name: s.to_owned(),
                        },
                    );
                },
            ),
        ))
        .child(row(
            "局部网格",
            tree_view::mini_btn(if enabled { "已开启" } else { "已关闭" }, move || {
                apply(
                    &ctrl,
                    ui,
                    status,
                    LayerTreeEdit::SetLocalWarp {
                        node,
                        grid,
                        warp: Some(toggled.clone()),
                    },
                );
                if status.get().is_empty() {
                    if enabled {
                        ui.warp_editor.reset();
                        ui.warp_editor.grid.set(Some((node, grid)));
                    } else {
                        begin_viewport_edit(ui, node, grid);
                    }
                }
            }),
        ))
        .child(
            view()
                .flex()
                .flex_row()
                .flex_wrap()
                .gap(px(4.0))
                .child(l2d_pill_button(
                    move || {
                        SharedString::from(if ui.warp_editor.enabled.get() {
                            "结束拖拽编辑"
                        } else {
                            "在人物上编辑网格"
                        })
                    },
                    move || ui.warp_editor.enabled.get(),
                    move || {
                        if ui.warp_editor.enabled.get() {
                            ui.warp_editor.reset();
                            ui.warp_editor.grid.set(Some((node, grid)));
                        } else if enabled {
                            begin_viewport_edit(ui, node, grid);
                        } else {
                            status.set("请先启用网格".into());
                        }
                    },
                ))
                .child(tree_view::mini_btn("重置基础", move || {
                    apply(
                        &reset,
                        ui,
                        status,
                        LayerTreeEdit::SetLocalWarp {
                            node,
                            grid,
                            warp: Some(neutral.clone()),
                        },
                    );
                }))
                .child(tree_view::mini_btn("删除", move || {
                    apply(
                        &remove,
                        ui,
                        status,
                        LayerTreeEdit::SetLocalWarp {
                            node,
                            grid,
                            warp: None,
                        },
                    );
                    if status.get().is_empty() {
                        ui.warp_editor.reset();
                    }
                })),
        );
    panel = panel.child(pose_panel(c, ui, snap.model_revision, node, entry, status));
    panel = panel.child(super::warp_keyforms_ui::panel(
        c, ui, snap, node, grid, &warp, status,
    ));
    if let Some(refined) = warp.refined() {
        let c = c.clone();
        panel = panel.child(tree_view::mini_btn(
            "细分网格（保留形状）",
            move || {
                apply(
                    &c,
                    ui,
                    status,
                    LayerTreeEdit::SetLocalWarp {
                        node,
                        grid,
                        warp: Some(refined.clone()),
                    },
                );
                if status.get().is_empty() {
                    if refined.enabled {
                        begin_viewport_edit(ui, node, grid);
                    } else {
                        ui.warp_editor.selected.set(None);
                    }
                }
            },
        ));
    }
    for (axis, label) in [(0, "网格列数"), (1, "网格行数")] {
        let c = c.clone();
        let w = warp.clone();
        panel = panel.child(row(
            label,
            super::properties::editable(
                format!("warp-size-{node}-{grid}-{axis}-{}", w.size[axis]),
                w.size[axis].to_string(),
                move |s| {
                    let Ok(value) = s.trim().parse::<usize>() else {
                        status.set("请输入 2–16 的整数".into());
                        return;
                    };
                    let mut size = w.size;
                    size[axis] = value;
                    let Some(next) = w.resized(size) else {
                        status.set("请输入 2–16 的整数".into());
                        return;
                    };
                    apply(
                        &c,
                        ui,
                        status,
                        LayerTreeEdit::SetLocalWarp {
                            node,
                            grid,
                            warp: Some(next),
                        },
                    );
                    if status.get().is_empty() {
                        ui.warp_editor.selected.set(None);
                    }
                },
            ),
        ));
    }
    let revision = snap.model_revision;
    let ctrl = c.clone();
    panel
        .child(when(
            move || ui.warp_editor.enabled.get(),
            move || {
                text("网格跟随当前人物姿态，可在主视口拖动网格交点。")
                    .text_xs()
                    .text_color(rgb(L2D_TEXT_SECONDARY))
            },
        ))
        .child(dynamic(move || {
            let Some(selection) = ui.warp_editor.selected.get().filter(|s| {
                s.model_revision == revision
                    && s.node == node
                    && s.grid == grid
                    && s.index < warp.offsets.len()
            }) else {
                return vec![];
            };
            let i = selection.index;
            let base = ui.warp_editor.base_mode.get() || warp.keyforms.is_none();
            let _ = ui.live2d_param_rev.get();
            let _ = ui.warp_editor.posed.get();
            let offsets = if base {
                warp.offsets.clone()
            } else {
                super::warp_keyforms_ui::current_delta(&ctrl, &warp)
            };
            let [cols, _] = warp.size;
            let mut form = view().flex().flex_col().gap(px(3.0)).child(
                text(format!(
                    "选中控制点：第 {} 行 / 第 {} 列",
                    i / cols + 1,
                    i % cols + 1
                ))
                .text_xs(),
            );
            for (axis, label) in [(0, "X 偏移 px"), (1, "Y 偏移 px")] {
                let c = ctrl.clone();
                form = form.child(row(
                    label,
                    super::properties::editable(
                        format!("warp-{node}-{grid}-{i}-{axis}-{base}-{}", offsets[i][axis]),
                        offsets[i][axis].to_string(),
                        move |s| {
                            let Ok(v) = s.trim().parse::<f32>() else {
                                status.set("请输入有效偏移".into());
                                return;
                            };
                            let snap = c.layer_tree_snapshot();
                            if snap.model_revision != revision
                                || ui.layer_selected_node.get() != node
                            {
                                return;
                            }
                            match c.begin_local_warp_edit(
                                revision,
                                snap.tree_revision,
                                node,
                                grid,
                                i,
                                base,
                            ) {
                                Ok(mut edit) => {
                                    let mut next = edit.initial();
                                    next[axis] = v;
                                    if let Err(err) = c.update_local_warp_edit(&mut edit, next) {
                                        status.set(err.into());
                                    }
                                }
                                Err(err) => status.set(err.into()),
                            }
                        },
                    ),
                ));
            }
            vec![form.into_element()]
        }))
        .child(when(
            move || !ui.warp_editor.status.get().is_empty(),
            move || text(move || ui.warp_editor.status.get()).text_xs(),
        ))
}

fn begin_viewport_edit(ui: WorkbenchSignals, node: NodeId, grid: u32) {
    ui.warp_editor.grid.set(Some((node, grid)));
    ui.skeleton_ui.viewport.set(false);
    ui.warp_editor.selected.set(None);
    ui.warp_editor.status.set("".into());
    ui.warp_editor.enabled.set(true);
}

fn restore_pose(
    c: &AppController,
    ui: WorkbenchSignals,
    revision: u64,
    node: NodeId,
    grid: u32,
    status: Signal<SharedString>,
) {
    if ui.layer_selected_node.get() != node {
        return;
    }
    match c.restore_local_warp_pose(revision, node, grid) {
        Ok(true) => {
            ui.live2d_mode.set(avatar_core::Live2DTrackingMode::Manual);
            ui.live2d_param_rev.update(|r| *r = r.wrapping_add(1));
            status.set("".into());
        }
        Ok(false) => status.set("".into()),
        Err(e) => status.set(e.into()),
    }
}

fn pose_panel(
    c: &AppController,
    ui: WorkbenchSignals,
    revision: u64,
    node: NodeId,
    entry: &NamedWarp,
    status: Signal<SharedString>,
) -> View {
    let grid = entry.id;
    let pose = entry.preview_pose();
    let has_pose = !pose.is_empty();
    let label = if has_pose {
        let values = pose
            .iter()
            .map(|(id, v)| format!("{} {:.2}", id.strip_prefix("Param").unwrap_or(id), v))
            .collect::<Vec<_>>()
            .join("  /  ");
        if entry.edit_pose.is_empty() {
            format!("已有形状：{values}")
        } else {
            values
        }
    } else {
        "尚未记录 · 编辑或记录当前姿态后自动跳转".into()
    };
    let capture = c.clone();
    let restore = c.clone();
    let mut buttons = view()
        .flex()
        .flex_row()
        .flex_wrap()
        .gap(px(4.0))
        .child(tree_view::mini_btn("记录当前姿态", move || {
            if ui.layer_selected_node.get() != node {
                return;
            }
            match capture.current_local_warp_pose(revision, node, Some(grid)) {
                Ok(pose) => apply(
                    &capture,
                    ui,
                    status,
                    LayerTreeEdit::SetLocalWarpPose { node, grid, pose },
                ),
                Err(e) => status.set(e.into()),
            }
        }));
    if has_pose {
        buttons = buttons.child(tree_view::mini_btn("恢复姿态", move || {
            restore_pose(&restore, ui, revision, node, grid, status)
        }));
    }
    view()
        .flex()
        .flex_col()
        .gap(px(4.0))
        .p(px(5.0))
        .rounded(px(4.0))
        .bg(rgb(L2D_BG_CARD))
        .child(
            text("编辑姿态 · 展开时自动恢复")
                .text_xs()
                .font_weight(FontWeight::MEDIUM),
        )
        .child(text(label).text_xs().text_color(rgb(L2D_TEXT_SECONDARY)))
        .child(buttons)
}
