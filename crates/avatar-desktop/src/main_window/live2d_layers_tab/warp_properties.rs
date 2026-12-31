//! Compact resource selector and actual imported Warp property projection.
use super::properties::{row, value};
use super::*;
use avatar_core::live2d::layer_tree::warp_info::{WarpInfo, WarpSubdivision};
use avatar_pipeline::{LayerTreeEdit, LayerTreeSnapshot};
pub(super) fn panel(
    c: &AppController,
    ui: WorkbenchSignals,
    snap: &LayerTreeSnapshot,
    node: NodeId,
    status: Signal<SharedString>,
) -> View {
    let n = &snap.tree.nodes[node];
    let effective = snap.tree.effective_deformers(node);
    let ids = n
        .capabilities
        .deformer
        .as_ref()
        .map(|d| d.deformer_ids.clone())
        .unwrap_or_default();
    let open = signal(false);
    let choose = signal(false);
    let query = signal(String::new());
    let ctrl = c.clone();
    let available = snap.tree.deformer_catalog.clone();
    let current = ids.clone();
    let mut out =
        view()
            .flex()
            .flex_col()
            .gap(px(3.0))
            .child(row(
                "当前生效",
                view()
                    .flex()
                    .flex_row()
                    .gap(px(3.0))
                    .flex_1()
                    .child(
                        text(if effective.is_empty() {
                            "无共享变形器".into()
                        } else {
                            effective.join(" / ")
                        })
                        .flex_1()
                        .truncate()
                        .text_xs(),
                    )
                    .child(tree_view::mini_btn("选择 ▾", move || {
                        open.update(|v| *v = !*v)
                    })),
            ))
            .child(when(
                move || open.get(),
                move || {
                    let list = available.clone();
                    let selected = current.clone();
                    let c = ctrl.clone();
                    view()
                        .flex()
                        .flex_col()
                        .gap(px(3.0))
                        .child(
                            nsh_core::element::input()
                                .placeholder("搜索已有变形器")
                                .h(px(24.0))
                                .text_xs()
                                .on_change(move |s: &str| query.set(s.to_owned())),
                        )
                        .child(scroll().h(px(112.0)).w_full().child(
                            view().flex().flex_col().child(dynamic(move || {
                                let search = query.get().to_lowercase();
                                list.iter()
                                    .filter(|id| id.to_lowercase().contains(&search))
                                    .map(|id| {
                                        let mut next = selected.clone();
                                        let bound = next.contains(id);
                                        if bound {
                                            next.retain(|x| x != id);
                                        } else {
                                            next.push(id.clone());
                                        }
                                        let c = c.clone();
                                        view()
                                            .w_full()
                                            .px(px(4.0))
                                            .py(px(3.0))
                                            .cursor_pointer()
                                            .hover(|s| s.bg(rgb(L2D_BG_HOVER)))
                                            .child(
                                                text(format!(
                                                    "{} {id}",
                                                    if bound { "☑" } else { "☐" }
                                                ))
                                                .text_xs(),
                                            )
                                            .on_press(move || {
                                                match c.edit_layer_tree(
                                                    LayerTreeEdit::SetDeformerStack {
                                                        node,
                                                        ids: next.clone(),
                                                    },
                                                ) {
                                                    Ok(_) => {
                                                        ui.layer_revision
                                                            .update(|r| *r = r.wrapping_add(1));
                                                        status.set("".into());
                                                    }
                                                    Err(e) => status.set(e.into()),
                                                }
                                            })
                                            .into_element()
                                    })
                                    .collect::<Vec<_>>()
                            })),
                        ))
                },
            ));
    let resources: Vec<_> = snap
        .tree
        .effective_warp_chain(node)
        .iter()
        .filter_map(|id| snap.tree.warp_info.get(id).cloned())
        .collect();
    if resources.is_empty() {
        return out;
    }
    let choose_resources = resources.clone();
    if resources.len() > 1 {
        out = out.child(row(
            "共享 Warp",
            view()
                .flex_1()
                .flex()
                .flex_row()
                .gap(px(3.0))
                .child(
                    text(move || {
                        let selected = ui.warp_selection.get();
                        if choose_resources.iter().any(|r| r.id == selected) {
                            selected
                        } else {
                            choose_resources[0].id.clone()
                        }
                    })
                    .text_xs()
                    .flex_1()
                    .truncate(),
                )
                .child(tree_view::mini_btn("▾", move || {
                    choose.update(|v| *v = !*v)
                })),
        ));
    }
    let choices = resources.clone();
    out = out.child(when(
        move || choose.get(),
        move || {
            view()
                .flex()
                .flex_col()
                .children(choices.clone().into_iter().map(|r| {
                    let id = r.id.clone();
                    view()
                        .w_full()
                        .px(px(4.0))
                        .py(px(3.0))
                        .cursor_pointer()
                        .hover(|s| s.bg(rgb(L2D_BG_HOVER)))
                        .child(text(r.id).text_xs())
                        .on_press(move || {
                            ui.warp_selection.set(id.clone());
                            choose.set(false);
                        })
                }))
        },
    ));
    let edit = c.clone();
    let settings = snap.tree.warp_subdivision.clone();
    let binding = n.capabilities.parameter_binding.clone();
    out.child(dynamic(move || {
        let id = ui.warp_selection.get();
        let r = resources
            .iter()
            .find(|r| r.id == id)
            .unwrap_or(&resources[0]);
        let preview = edit.clone();
        let source = r.clone();
        let bound = binding.clone();
        let mut details = view()
            .flex()
            .flex_col()
            .gap(px(3.0))
            .child(
                text(format!(
                    "{} · {} 个源关键形状",
                    if r.rotation {
                        "旋转变形器"
                    } else {
                        "弯曲变形器"
                    },
                    r.stored_locations.len()
                ))
                .text_xs()
                .font_weight(FontWeight::SEMIBOLD),
            )
            .child(row("Runtime ID", value(r.id.clone())))
            .child(row(
                "父变形器",
                value(r.parent.clone().unwrap_or_else(|| "模型空间".into())),
            ))
            .child(row(
                "编辑目标",
                text(move || {
                    let _ = ui.live2d_param_rev.get();
                    let _ = ui.live2d_mode.get();
                    let at = |axes: &[String], location: &[f32]| {
                        axes.iter()
                            .zip(location)
                            .all(|(id, v)| (preview.get_studio_live2d_param(id) - v).abs() < 0.001)
                    };
                    if let Some(b) = &bound {
                        if b.forms.iter().any(|f| at(&b.axes, &f.location)) {
                            "节点已存储的关键形状"
                        } else {
                            "节点插值形状（可新增）"
                        }
                    } else if source
                        .stored_locations
                        .iter()
                        .any(|loc| at(&source.axes, loc))
                    {
                        "源关键形状（预览）"
                    } else {
                        "源插值形状（预览）"
                    }
                })
                .text_xs()
                .flex_1()
                .truncate(),
            ));
        if let Some(grid) = r.lattice {
            let current = settings.get(&r.id).copied().unwrap_or_default();
            let open = signal(false);
            let edit = edit.clone();
            let r = r.clone();
            details = details
                .child(tree_view::mini_btn("共享资源细分 ▾", move || {
                    open.update(|v| *v = !*v)
                }))
                .child(when(
                    move || open.get(),
                    move || {
                        view()
                            .flex()
                            .flex_col()
                            .gap(px(3.0))
                            .child(
                                text("修改会影响引用此 Warp 的所有节点。")
                                    .text_xs()
                                    .text_color(rgb(L2D_TEXT_MUTED)),
                            )
                            .child(dimensions(&edit, ui, status, &r, current, grid, false))
                            .child(dimensions(&edit, ui, status, &r, current, [1, 1], true))
                    },
                ));
        }
        vec![details.into_element()]
    }))
}

fn dimensions(
    c: &AppController,
    ui: WorkbenchSignals,
    status: Signal<SharedString>,
    r: &WarpInfo,
    current: WarpSubdivision,
    original: [usize; 2],
    bezier: bool,
) -> View {
    let override_value = if bezier { current.bezier } else { current.grid };
    let pair = override_value.unwrap_or(original);
    let mut controls = view()
        .flex()
        .flex_row()
        .gap(px(3.0))
        .items_center()
        .flex_1();
    for axis in 0..2 {
        if axis == 1 {
            controls = controls.child(text("×").text_xs());
        }
        let ctrl = c.clone();
        let id = r.id.clone();
        let initial = if bezier && override_value.is_none() {
            String::new()
        } else {
            pair[axis].to_string()
        };
        controls = controls.child(
            nsh_core::element::input()
                .key(format!("warp-subdiv-{id}-{bezier}-{axis}-{initial}"))
                .default_value(initial)
                .placeholder("自动")
                .select_text_on_focus(true)
                .flex_1()
                .min_w(px(0.0))
                .h(px(22.0))
                .px(px(3.0))
                .text_xs()
                .border(px(1.0))
                .border_color(rgb(L2D_BORDER_SOFT))
                .bg(rgb(L2D_BG_CONTROL))
                .rounded(px(3.0))
                .on_submit(move |s: &str| {
                    let Ok(v) = s.trim().parse::<usize>() else {
                        status.set("请输入细分整数（回车应用）".into());
                        return;
                    };
                    let mut next = ctrl
                        .layer_tree_snapshot()
                        .tree
                        .warp_subdivision
                        .get(&id)
                        .copied()
                        .unwrap_or_default();
                    let field = if bezier {
                        &mut next.bezier
                    } else {
                        &mut next.grid
                    };
                    let mut values = field.unwrap_or(original);
                    values[axis] = v;
                    *field = Some(values);
                    commit_subdivision(&ctrl, ui, status, id.clone(), next);
                }),
        );
    }
    let ctrl = c.clone();
    let id = r.id.clone();
    row(
        if bezier {
            "贝塞尔细分"
        } else {
            "网格细分"
        },
        controls.child(tree_view::mini_btn("↺", move || {
            let mut next = ctrl
                .layer_tree_snapshot()
                .tree
                .warp_subdivision
                .get(&id)
                .copied()
                .unwrap_or_default();
            if bezier {
                next.bezier = None;
            } else {
                next.grid = None;
            }
            commit_subdivision(&ctrl, ui, status, id.clone(), next);
        })),
    )
}

fn commit_subdivision(
    c: &AppController,
    ui: WorkbenchSignals,
    status: Signal<SharedString>,
    id: String,
    value: WarpSubdivision,
) {
    if !value.valid() {
        status.set("网格范围 1–64，贝塞尔范围 1–16".into());
        return;
    }
    match c.edit_layer_tree(LayerTreeEdit::SetWarpSubdivision { id, value }) {
        Ok(_) => {
            status.set("".into());
            ui.layer_revision.update(|v| *v = v.wrapping_add(1));
        }
        Err(e) => status.set(e.into()),
    }
}
