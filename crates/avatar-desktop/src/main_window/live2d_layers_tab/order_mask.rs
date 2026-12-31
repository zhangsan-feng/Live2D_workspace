//! Independent ordering, clipping and physics controls for the selected node.
use super::properties::{apply, row};
use super::*;
use avatar_core::live2d::layer_tree::{LayerFlipRule, LayerNodeKind, PhysicsOwnership};
use avatar_pipeline::{LayerTreeEdit, LayerTreeSnapshot};

pub(super) fn order_panel(
    c: &AppController,
    ui: WorkbenchSignals,
    snap: &LayerTreeSnapshot,
    node: NodeId,
    status: Signal<SharedString>,
) -> View {
    let n = &snap.tree.nodes[node];
    let mut out = view().flex().flex_col().gap(px(5.0));
    let mut order = view().flex().flex_row().gap(px(3.0));
    for (label, edit) in [
        ("前移", LayerTreeEdit::ShiftDrawOrder { node, delta: 20.0 }),
        ("后移", LayerTreeEdit::ShiftDrawOrder { node, delta: -20.0 }),
        ("重置", LayerTreeEdit::ResetDrawOrder { node }),
    ] {
        let c = c.clone();
        order = order.child(tree_view::mini_btn(label, move || {
            apply(&c, ui, status, edit.clone())
        }));
    }
    out = out.child(row("绘制层序", order));
    if let LayerNodeKind::Group { composite } = n.kind {
        use avatar_core::live2d::layer_tree::GroupCompositeMode;
        let c = c.clone();
        out = out.child(row(
            "合成模式",
            l2d_pill_button(
                move || {
                    SharedString::from(if composite == GroupCompositeMode::Isolated {
                        "隔离合成"
                    } else {
                        "穿透合成"
                    })
                },
                move || composite == GroupCompositeMode::Isolated,
                move || {
                    apply(
                        &c,
                        ui,
                        status,
                        LayerTreeEdit::SetCompositeMode {
                            node,
                            composite: if composite == GroupCompositeMode::Isolated {
                                GroupCompositeMode::PassThrough
                            } else {
                                GroupCompositeMode::Isolated
                            },
                        },
                    )
                },
            ),
        ));
    }
    if n.parent.is_some() {
        let mut order = view().flex().flex_row().gap(px(3.0));
        for (label, delta) in [("上移", -1), ("下移", 1)] {
            let c = c.clone();
            order = order.child(tree_view::mini_btn(label, move || {
                apply(&c, ui, status, LayerTreeEdit::MoveSibling { node, delta })
            }));
        }
        out = out.child(row("同级排序", order));
    }

    out = out.child(
        text("参数驱动层序")
            .text_xs()
            .font_weight(FontWeight::MEDIUM),
    );
    for (i, rule) in n.flip_rules.iter().enumerate() {
        out = out.child(rule_editor(
            c,
            ui,
            snap,
            node,
            status,
            Some(i),
            rule.clone(),
        ));
    }
    let open = signal(false);
    let ctrl = c.clone();
    let snapshot = snap.clone();
    out.child(tree_view::mini_btn("＋ 反转规则", move || {
        open.update(|v| *v = !*v)
    }))
    .child(when(
        move || open.get(),
        move || {
            rule_editor(
                &ctrl,
                ui,
                &snapshot,
                node,
                status,
                None,
                LayerFlipRule {
                    param: String::new(),
                    direction: 1.0,
                    threshold: 0.0,
                    hysteresis: 0.05,
                    z_shift: 20.0,
                    group_key: None,
                },
            )
        },
    ))
}

fn rule_editor(
    c: &AppController,
    ui: WorkbenchSignals,
    snap: &LayerTreeSnapshot,
    node: NodeId,
    status: Signal<SharedString>,
    index: Option<usize>,
    rule: LayerFlipRule,
) -> View {
    let param = signal(rule.param.clone());
    let threshold = signal(rule.threshold.to_string());
    let hysteresis = signal(rule.hysteresis.to_string());
    let shift = signal(rule.z_shift.to_string());
    let direction = signal(rule.direction);
    let ctrl = c.clone();
    let remove = c.clone();
    let rules = snap.tree.nodes[node].flip_rules.clone();
    let old = rules.clone();
    let mut panel = view()
        .flex()
        .flex_col()
        .gap(px(2.0))
        .p(px(5.0))
        .rounded(px(4.0))
        .bg(rgb(L2D_BG_CARD))
        .child(row("参数 ID", edit_field(&rule.param, param)))
        .child(row(
            "方向",
            l2d_pill_button(
                move || {
                    SharedString::from(if direction.get() > 0.0 {
                        "正向"
                    } else {
                        "反向"
                    })
                },
                move || direction.get() > 0.0,
                move || direction.update(|v| *v = -*v),
            ),
        ))
        .child(row(
            "阈值",
            edit_field(&rule.threshold.to_string(), threshold),
        ))
        .child(row(
            "滞回",
            edit_field(&rule.hysteresis.to_string(), hysteresis),
        ))
        .child(row("Z 偏移", edit_field(&rule.z_shift.to_string(), shift)))
        .child(tree_view::mini_btn("应用规则", move || {
            let (Ok(t), Ok(h), Ok(z)) = (
                threshold.get().parse(),
                hysteresis.get().parse(),
                shift.get().parse(),
            ) else {
                status.set("请输入有效数值".into());
                return;
            };
            let mut next = rules.clone();
            let item = LayerFlipRule {
                param: param.get().trim().into(),
                direction: direction.get(),
                threshold: t,
                hysteresis: h,
                z_shift: z,
                group_key: rule.group_key.clone(),
            };
            if let Some(i) = index {
                next[i] = item;
            } else {
                next.push(item);
            }
            apply(
                &ctrl,
                ui,
                status,
                LayerTreeEdit::SetFlipRules { node, rules: next },
            );
        }));
    if let Some(i) = index {
        panel = panel.child(tree_view::mini_btn("删除规则", move || {
            let mut next = old.clone();
            next.remove(i);
            apply(
                &remove,
                ui,
                status,
                LayerTreeEdit::SetFlipRules { node, rules: next },
            );
        }));
    }
    panel
}
fn edit_field(initial: &str, state: Signal<String>) -> impl IntoElement {
    nsh_core::element::input()
        .default_value(initial.to_owned())
        .flex_1()
        .min_w(px(0.0))
        .h(px(23.0))
        .text_xs()
        .on_change(move |s: &str| state.set(s.to_owned()))
}

pub(super) fn mask_panel(
    c: &AppController,
    ui: WorkbenchSignals,
    snap: &LayerTreeSnapshot,
    node: NodeId,
    status: Signal<SharedString>,
) -> View {
    let LayerNodeKind::ArtLayer {
        clip_by,
        clip_invert,
        mask_only,
        ..
    } = &snap.tree.nodes[node].kind
    else {
        return view();
    };
    let source = signal(clip_by.clone().unwrap_or_default());
    let invert = signal(*clip_invert);
    let only = signal(*mask_only);
    let ctrl = c.clone();
    let query = signal(String::new());
    let open = signal(false);
    let options: Vec<_> = snap
        .tree
        .nodes
        .iter()
        .filter(|n| n.id != node)
        .filter_map(|n| n.part_id().map(|id| (id.to_owned(), n.name.clone())))
        .collect();
    view()
        .flex()
        .flex_col()
        .gap(px(5.0))
        .child(row(
            "遮罩来源",
            view()
                .flex()
                .flex_row()
                .flex_1()
                .gap(px(3.0))
                .child(
                    text(move || {
                        let s = source.get();
                        if s.is_empty() { "无".to_owned() } else { s }
                    })
                    .text_xs()
                    .flex_1()
                    .truncate(),
                )
                .child(tree_view::mini_btn("选择", move || {
                    open.update(|v| *v = !*v)
                }))
                .child(tree_view::mini_btn("清除", move || {
                    source.set(String::new())
                })),
        ))
        .child(when(
            move || open.get(),
            move || {
                let items = options.clone();
                view()
                    .flex()
                    .flex_col()
                    .gap(px(3.0))
                    .child(
                        nsh_core::element::input()
                            .placeholder("搜索图片节点")
                            .text_xs()
                            .on_change(move |s: &str| query.set(s.to_owned())),
                    )
                    .child(
                        scroll()
                            .h(px(150.0))
                            .child(view().flex().flex_col().child(dynamic(move || {
                                let q = query.get().to_lowercase();
                                items
                                    .iter()
                                    .filter(|(id, name)| {
                                        id.to_lowercase().contains(&q)
                                            || name.to_lowercase().contains(&q)
                                    })
                                    .map(|(id, name)| {
                                        let id = id.clone();
                                        view()
                                            .px(px(4.0))
                                            .py(px(3.0))
                                            .cursor_pointer()
                                            .on_press(move || {
                                                source.set(id.clone());
                                                open.set(false);
                                            })
                                            .child(text(name.clone()).text_xs())
                                            .into_element()
                                    })
                                    .collect::<Vec<_>>()
                            }))),
                    )
            },
        ))
        .child(row(
            "反向裁剪",
            l2d_pill_button(
                move || SharedString::from(if invert.get() { "开启" } else { "关闭" }),
                move || invert.get(),
                move || invert.update(|v| *v = !*v),
            ),
        ))
        .child(row(
            "仅作遮罩",
            l2d_pill_button(
                move || SharedString::from(if only.get() { "开启" } else { "关闭" }),
                move || only.get(),
                move || only.update(|v| *v = !*v),
            ),
        ))
        .child(tree_view::mini_btn("应用遮罩", move || {
            let id = source.get();
            apply(
                &ctrl,
                ui,
                status,
                LayerTreeEdit::SetMask {
                    node,
                    clip_by: (!id.is_empty()).then_some(id),
                    invert: invert.get(),
                    mask_only: only.get(),
                },
            );
        }))
}

pub(super) fn physics_panel(
    c: &AppController,
    ui: WorkbenchSignals,
    snap: &LayerTreeSnapshot,
    node: NodeId,
    status: Signal<SharedString>,
) -> View {
    let owner = snap.tree.nodes[node]
        .capabilities
        .skeleton
        .as_ref()
        .map_or(PhysicsOwnership::Auto, |s| s.physics_owner);
    let mut options = view().flex().flex_row().flex_wrap().gap(px(3.0));
    for (label, ownership) in [
        ("自动", PhysicsOwnership::Auto),
        ("骨骼", PhysicsOwnership::Skeleton),
        ("变形器", PhysicsOwnership::Deformer),
    ] {
        let c = c.clone();
        options = options.child(l2d_pill_button(
            move || SharedString::from(label),
            move || owner == ownership,
            move || {
                apply(
                    &c,
                    ui,
                    status,
                    LayerTreeEdit::SetPhysicsOwnership { node, ownership },
                );
                ui.bone_revision.update(|r| *r = r.wrapping_add(1));
            },
        ));
    }
    row("物理归属", options)
}
