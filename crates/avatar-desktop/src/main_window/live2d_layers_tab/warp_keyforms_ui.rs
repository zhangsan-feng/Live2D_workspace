//! Parameter binding and key selection for a node's Warp lattice.
use super::{properties::apply, *};
use avatar_core::live2d::layer_tree::{
    local_warp::LocalWarp,
    warp_keyforms::{MAX_WARP_AXES, WarpKeyforms},
};
use avatar_pipeline::{LayerTreeEdit, LayerTreeSnapshot};
use nsh_core::element::input;

pub(super) fn current_delta(c: &AppController, warp: &LocalWarp) -> Vec<[f32; 2]> {
    let Some(keys) = &warp.keyforms else {
        return vec![[0.0; 2]; warp.offsets.len()];
    };
    let at: Vec<_> = keys
        .axes
        .iter()
        .map(|a| {
            c.get_studio_live2d_param(&a.parameter)
                .clamp(a.knots[0], a.knots[a.knots.len() - 1])
        })
        .collect();
    keys.sample(&at, warp.offsets.len())
}

pub(super) fn panel(
    c: &AppController,
    ui: WorkbenchSignals,
    snap: &LayerTreeSnapshot,
    node: NodeId,
    grid: u32,
    warp: &LocalWarp,
    status: Signal<SharedString>,
) -> View {
    let mode = ui.warp_editor.base_mode;
    let rev = snap.model_revision;
    let keyed = warp.keyforms.clone();
    let mut root = view()
        .flex()
        .flex_col()
        .gap(px(5.0))
        .p(px(5.0))
        .rounded(px(4.0))
        .bg(rgb(L2D_BG_CARD))
        .child(
            text("关联控制参数")
                .text_xs()
                .font_weight(FontWeight::MEDIUM),
        );
    if let Some(keys) = &keyed {
        for axis in &keys.axes {
            let current = c.clone();
            let id = axis.parameter.clone();
            let remove_id = id.clone();
            let remove_ctrl = c.clone();
            let line = view()
                .flex()
                .flex_row()
                .items_center()
                .gap(px(4.0))
                .child(text(name_for(&id)).text_xs().flex_1())
                .child(
                    text(move || {
                        let _ = ui.live2d_param_rev.get();
                        let _ = ui.warp_editor.posed.get();
                        format!("{:.2}", current.get_studio_live2d_param(&id))
                    })
                    .text_xs(),
                )
                .child(tree_view::mini_btn("移除", move || {
                    unbind_axis(&remove_ctrl, ui, rev, node, grid, &remove_id, status);
                }));
            let mut knots = view().flex().flex_row().flex_wrap().gap(px(3.0));
            for &v in &axis.knots {
                let id = axis.parameter.clone();
                let ctrl = c.clone();
                knots = knots.child(tree_view::mini_btn(format!("{v:.2}"), move || {
                    ctrl.set_parameter_for_revision(Some(rev), &id, v);
                    ui.live2d_param_rev.update(|r| *r = r.wrapping_add(1));
                    mode.set(false);
                }));
            }
            root = root.child(
                view()
                    .flex()
                    .flex_col()
                    .gap(px(3.0))
                    .p(px(4.0))
                    .rounded(px(3.0))
                    .bg(rgb(L2D_BG_CONTROL))
                    .child(line)
                    .child(knots),
            );
        }
        root = root.child(
            text("移除参数时固定该轴当前形状，保留其他轴，可撤销。")
                .text_xs()
                .text_color(rgb(L2D_TEXT_SECONDARY)),
        );
    } else {
        root = root.child(
            text("未关联参数 · 当前编辑基础形状")
                .text_xs()
                .text_color(rgb(L2D_TEXT_SECONDARY)),
        );
    }
    let bound: Vec<String> = keyed
        .as_ref()
        .map(|k| k.axes.iter().map(|a| a.parameter.clone()).collect())
        .unwrap_or_default();
    if bound.len() < MAX_WARP_AXES {
        let catalog = snap.tree.binding_parameter_catalog();
        let specs = catalog
            .engine
            .iter()
            .chain(&catalog.model)
            .filter(|p| !bound.contains(&p.id))
            .cloned()
            .collect::<Vec<_>>();
        let open = signal(false);
        let query = signal(String::new());
        let ctrl = c.clone();
        root = root
            .child(tree_view::mini_btn(
                "＋ 选择关联参数 ▾",
                move || open.update(|v| *v = !*v),
            ))
            .child(when(
                move || open.get(),
                move || {
                    let specs = specs.clone();
                    let ctrl = ctrl.clone();
                    view()
                        .flex()
                        .flex_col()
                        .gap(px(3.0))
                        .child(
                            input()
                                .placeholder("搜索引擎 / 模型参数")
                                .h(px(24.0))
                                .text_xs()
                                .on_change(move |s: &str| query.set(s.to_owned())),
                        )
                        .child(
                            scroll().h(px(132.0)).w_full().child(
                                view()
                                    .flex()
                                    .flex_col()
                                    .gap(px(2.0))
                                    .child(dynamic(move || {
                                        let q = query.get().to_lowercase();
                                        specs
                                            .iter()
                                            .filter(|p| {
                                                p.name.to_lowercase().contains(&q)
                                                    || p.id.to_lowercase().contains(&q)
                                            })
                                            .map(|p| {
                                                let id = p.id.clone();
                                                let ctrl = ctrl.clone();
                                                tree_view::mini_btn(
                                                    format!("{} · {}", p.name, name_for(&p.id)),
                                                    move || {
                                                        bind_axes(
                                                            &ctrl,
                                                            ui,
                                                            rev,
                                                            node,
                                                            grid,
                                                            std::slice::from_ref(&id),
                                                            status,
                                                        );
                                                    },
                                                )
                                                .into_element()
                                            })
                                            .collect::<Vec<_>>()
                                    })),
                            ),
                        )
                },
            ));
    } else {
        root = root.child(
            text("已关联 3 个参数（当前网格上限）")
                .text_xs()
                .text_color(rgb(L2D_TEXT_SECONDARY)),
        );
    }
    if keyed.is_some() {
        let ctrl = c.clone();
        root = root
            .child(
                view()
                    .flex()
                    .flex_row()
                    .flex_wrap()
                    .gap(px(4.0))
                    .child(l2d_pill_button(
                        || "参数形状".into(),
                        move || !mode.get(),
                        move || {
                            mode.set(false);
                            ui.warp_editor.selected.set(None);
                        },
                    ))
                    .child(l2d_pill_button(
                        || "基础形状".into(),
                        move || mode.get(),
                        move || {
                            mode.set(true);
                            ui.warp_editor.selected.set(None);
                        },
                    )),
            )
            .child(when(
                move || !mode.get(),
                move || {
                    let ctrl = ctrl.clone();
                    tree_view::mini_btn("重置当前参数形状", move || {
                        reset_key(&ctrl, ui, rev, node, grid, status)
                    })
                },
            ));
    }
    root
}

fn name_for(id: &str) -> String {
    id.strip_prefix("Param").unwrap_or(id).to_owned()
}

fn bind_axes(
    c: &AppController,
    ui: WorkbenchSignals,
    revision: u64,
    node: NodeId,
    grid: u32,
    ids: &[String],
    status: Signal<SharedString>,
) {
    let snap = c.layer_tree_snapshot();
    if snap.model_revision != revision || ui.layer_selected_node.get() != node {
        return;
    }
    let Some(mut warp) = snap
        .tree
        .node(node)
        .and_then(|n| n.capabilities.local_warps.get(grid).map(|g| g.warp.clone()))
    else {
        return;
    };
    let result = if let Some(keys) = &mut warp.keyforms {
        ids.iter()
            .filter(|id| !keys.axes.iter().any(|a| &a.parameter == *id))
            .cloned()
            .collect::<Vec<_>>()
            .iter()
            .try_for_each(|id| keys.add_axis(&snap.tree, id, warp.offsets.len()))
    } else {
        WarpKeyforms::new(&snap.tree, ids, warp.offsets.len())
            .map(|keys| warp.keyforms = Some(keys))
    };
    if let Err(err) = result {
        status.set(err.into());
        return;
    }
    apply(
        c,
        ui,
        status,
        LayerTreeEdit::SetLocalWarp {
            node,
            grid,
            warp: Some(warp),
        },
    );
    if status.get().is_empty() {
        ui.warp_editor.base_mode.set(false);
        ui.warp_editor.selected.set(None);
    }
}

fn unbind_axis(
    c: &AppController,
    ui: WorkbenchSignals,
    revision: u64,
    node: NodeId,
    grid: u32,
    id: &str,
    status: Signal<SharedString>,
) {
    let snap = c.layer_tree_snapshot();
    if snap.model_revision != revision || ui.layer_selected_node.get() != node {
        return;
    }
    let Some(mut warp) = snap
        .tree
        .node(node)
        .and_then(|n| n.capabilities.local_warps.get(grid).map(|g| g.warp.clone()))
    else {
        return;
    };
    if let Err(err) = warp.unbind_axis(id, c.get_studio_live2d_param(id)) {
        status.set(err.into());
        return;
    }
    let base = warp.keyforms.is_none();
    apply(
        c,
        ui,
        status,
        LayerTreeEdit::SetLocalWarp {
            node,
            grid,
            warp: Some(warp),
        },
    );
    if status.get().is_empty() {
        ui.warp_editor.base_mode.set(base);
        ui.warp_editor.selected.set(None);
    }
}

fn reset_key(
    c: &AppController,
    ui: WorkbenchSignals,
    revision: u64,
    node: NodeId,
    grid: u32,
    status: Signal<SharedString>,
) {
    let snap = c.layer_tree_snapshot();
    if snap.model_revision != revision || ui.layer_selected_node.get() != node {
        return;
    }
    let Some(mut warp) = snap
        .tree
        .node(node)
        .and_then(|n| n.capabilities.local_warps.get(grid).map(|g| g.warp.clone()))
    else {
        return;
    };
    let Some(keys) = &mut warp.keyforms else {
        return;
    };
    let at: Vec<_> = keys
        .axes
        .iter()
        .map(|a| {
            c.get_studio_live2d_param(&a.parameter)
                .clamp(a.knots[0], a.knots[a.knots.len() - 1])
        })
        .collect();
    match keys.ensure_key(&at, warp.offsets.len()) {
        Ok(i) => keys.forms[i].fill([0.0; 2]),
        Err(err) => {
            status.set(err.into());
            return;
        }
    }
    apply(
        c,
        ui,
        status,
        LayerTreeEdit::SetLocalWarp {
            node,
            grid,
            warp: Some(warp),
        },
    );
}
