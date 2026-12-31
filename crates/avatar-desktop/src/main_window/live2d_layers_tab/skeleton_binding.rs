//! Selected graph node's binding, resource tree picker and optional skin/physics sections.
use super::properties::{apply, row};
use super::*;
use avatar_core::live2d::layer_tree::{PhysicsOwnership, SkeletonBindingMode};
use avatar_pipeline::{LayerTreeEdit, LayerTreeSnapshot};

#[derive(Clone, Copy)]
pub(super) struct BindingUi {
    picker: Signal<bool>,
    expanded: Signal<BTreeSet<usize>>,
    weights: Signal<bool>,
    physics: Signal<bool>,
}
impl BindingUi {
    pub(super) fn new() -> Self {
        Self {
            picker: signal(false),
            expanded: signal(BTreeSet::new()),
            weights: signal(false),
            physics: signal(false),
        }
    }
}

fn disclosure(label: &'static str, state: Signal<bool>) -> View {
    view()
        .flex()
        .flex_row()
        .items_center()
        .w_full()
        .gap(px(5.0))
        .px(px(5.0))
        .py(px(5.0))
        .rounded(px(4.0))
        .bg(rgb(L2D_BG_CARD))
        .cursor_pointer()
        .hover(|v| v.bg(rgb(L2D_BG_HOVER)))
        .on_press(move || state.update(|open| *open = !*open))
        .child(text(if state.get() { "▾" } else { "▸" }).text_xs())
        .child(text(label).text_xs().font_weight(FontWeight::MEDIUM))
}

fn bind(
    c: &AppController,
    ui: WorkbenchSignals,
    status: Signal<SharedString>,
    node: NodeId,
    mode: SkeletonBindingMode,
    bones: Vec<usize>,
) {
    apply(
        c,
        ui,
        status,
        LayerTreeEdit::BindSkeleton { node, mode, bones },
    );
    ui.bone_revision.update(|r| *r = r.wrapping_add(1));
}

fn names(snap: &LayerTreeSnapshot, ids: &[usize]) -> String {
    let names: Vec<_> = ids
        .iter()
        .filter_map(|&id| snap.rig.bones.get(id).map(|b| b.name.as_str()))
        .collect();
    if names.is_empty() {
        "未绑定".into()
    } else {
        names.join("、")
    }
}

/// Render the actual shared skeleton hierarchy, not a flattened list of character-specific names.
fn picker(
    c: &AppController,
    ui: WorkbenchSignals,
    snap: &LayerTreeSnapshot,
    node: NodeId,
    state: BindingUi,
    status: Signal<SharedString>,
    assigned: &[usize],
) -> View {
    let bones = &snap.rig.bones;
    let mut list = view().flex().flex_col().w_full().gap(px(2.0));
    if bones.is_empty() {
        return list.child(
            text("尚未创建骨骼，请在骨骼编辑器添加。")
                .text_xs()
                .text_color(rgb(L2D_TEXT_MUTED)),
        );
    }
    let mut children = vec![Vec::new(); bones.len()];
    let mut roots = Vec::new();
    for (id, bone) in bones.iter().enumerate() {
        if let Some(parent) = bone.parent.filter(|&p| p < bones.len() && p != id) {
            children[parent].push(id);
        } else {
            roots.push(id);
        }
    }
    let open = state.expanded.get();
    let mut stack: Vec<_> = roots.into_iter().rev().map(|id| (id, 0usize)).collect();
    let mut visited = BTreeSet::new();
    while let Some((id, depth)) = stack.pop() {
        if !visited.insert(id) {
            continue;
        }
        let expanded = open.contains(&id);
        let has_children = !children[id].is_empty();
        if expanded {
            stack.extend(children[id].iter().rev().map(|&child| (child, depth + 1)));
        }
        let active = assigned.contains(&id);
        let mut next = assigned.to_vec();
        if active {
            next.retain(|&bone| bone != id);
        } else {
            next.push(id);
        }
        let ctrl = c.clone();
        let arrow = view()
            .flex_none()
            .w(px(18.0))
            .items_center()
            .justify_center()
            .cursor_pointer()
            .on_press(move || {
                if has_children {
                    state.expanded.update(|set| {
                        if !set.remove(&id) {
                            set.insert(id);
                        }
                    });
                }
            })
            .child(
                text(if has_children {
                    if expanded { "▾" } else { "▸" }
                } else {
                    "·"
                })
                .text_xs()
                .text_color(rgb(L2D_TEXT_MUTED)),
            );
        list = list.child(
            view()
                .flex()
                .flex_row()
                .items_center()
                .gap(px(4.0))
                .pl(px((depth.min(10) * 11) as f32))
                .w_full()
                .child(arrow)
                .child(
                    view()
                        .flex()
                        .flex_row()
                        .items_center()
                        .flex_1()
                        .min_w(px(0.0))
                        .gap(px(5.0))
                        .px(px(4.0))
                        .py(px(4.0))
                        .rounded(px(3.0))
                        .bg(rgb(if active { L2D_BG_HOVER } else { L2D_BG_CARD }))
                        .cursor_pointer()
                        .hover(|v| v.bg(rgb(L2D_BG_HOVER)))
                        .on_press(move || {
                            bind(
                                &ctrl,
                                ui,
                                status,
                                node,
                                SkeletonBindingMode::Override,
                                next.clone(),
                            )
                        })
                        .child(
                            text(if active { "☑" } else { "☐" })
                                .text_xs()
                                .text_color(rgb(if active {
                                    L2D_ACCENT_TEXT
                                } else {
                                    L2D_TEXT_MUTED
                                })),
                        )
                        .child(
                            text(SharedString::from(bones[id].name.clone()))
                                .text_xs()
                                .flex_1()
                                .truncate(),
                        ),
                ),
        );
    }
    list
}

pub(super) fn panel(
    c: &AppController,
    ui: WorkbenchSignals,
    snap: &LayerTreeSnapshot,
    node: NodeId,
    state: BindingUi,
    status: Signal<SharedString>,
) -> View {
    let Some(n) = snap.tree.node(node) else {
        return view();
    };
    let local = n.capabilities.skeleton.as_ref();
    let mode = local.map_or(SkeletonBindingMode::Inherit, |cap| cap.mode);
    let assigned = local
        .filter(|cap| cap.mode == SkeletonBindingMode::Override)
        .map_or_else(Vec::new, |cap| cap.bones.clone());
    let effective = snap.tree.effective_skeleton_binding(node);
    let effective_names = effective
        .filter(|(_, cap)| cap.mode == SkeletonBindingMode::Override)
        .map_or_else(|| "未绑定".to_owned(), |(_, cap)| names(snap, &cap.bones));
    let source = match effective {
        Some((id, cap)) if id != node => format!(
            "继承自 {}{}",
            snap.tree.node(id).map_or("?", |p| p.name.as_str()),
            if cap.mode == SkeletonBindingMode::None {
                "（已解绑）"
            } else {
                ""
            }
        ),
        Some((_, cap)) if cap.mode == SkeletonBindingMode::None => "本节点已解绑".into(),
        Some(_) => "本节点独立绑定".into(),
        None => "无上级绑定".into(),
    };
    let mut modes = view().flex().flex_row().flex_wrap().gap(px(4.0));
    for (label, next_mode) in [
        (
            if n.parent.is_none() {
                "默认绑定"
            } else {
                "继承父组"
            },
            SkeletonBindingMode::Inherit,
        ),
        ("独立绑定", SkeletonBindingMode::Override),
        ("解绑", SkeletonBindingMode::None),
    ] {
        let ctrl = c.clone();
        let initial = if next_mode == SkeletonBindingMode::Override {
            effective
                .filter(|(_, cap)| cap.mode == SkeletonBindingMode::Override)
                .map_or_else(Vec::new, |(_, cap)| cap.bones.clone())
        } else {
            Vec::new()
        };
        modes = modes.child(l2d_pill_button(
            move || SharedString::from(label),
            move || mode == next_mode,
            move || {
                bind(&ctrl, ui, status, node, next_mode, initial.clone());
                if next_mode == SkeletonBindingMode::Override && initial.is_empty() {
                    state.picker.set(true);
                }
            },
        ));
    }
    let mut card = view()
        .flex()
        .flex_col()
        .w_full()
        .gap(px(5.0))
        .child(row("绑定模式", modes))
        .child(row(
            "生效骨骼",
            text(SharedString::from(effective_names)).text_xs().flex_1(),
        ))
        .child(row(
            "绑定来源",
            text(SharedString::from(source))
                .text_xs()
                .flex_1()
                .text_color(rgb(L2D_TEXT_MUTED)),
        ));
    if n.is_group() {
        let total = snap.tree.subtree_leaves(node).len();
        let inherited = snap.tree.skeleton_inheriting_leaves(node);
        card = card.child(
            text(SharedString::from(format!(
                "下属图层：{inherited}/{total} 跟随本组，其余独立配置保留"
            )))
            .text_xs()
            .text_color(rgb(L2D_TEXT_MUTED)),
        );
    }
    card = card.child(disclosure("选择骨骼节点", state.picker));
    if state.picker.get() {
        card = card.child(picker(c, ui, snap, node, state, status, &assigned));
        if local.is_some_and(|cap| cap.skin.is_some()) {
            card = card.child(
                text("修改本节点骨骼列表会重新生成其自动权重。")
                    .text_xs()
                    .text_color(rgb(L2D_TEXT_MUTED)),
            );
        }
    }
    if let Some(part) = n.part_id() {
        card = card.child(disclosure("蒙皮权重", state.weights));
        if state.weights.get() {
            if mode == SkeletonBindingMode::Inherit {
                card = card.child(
                    text("编辑权重会让此图层成为独立绑定。")
                        .text_xs()
                        .text_color(rgb(L2D_TEXT_MUTED)),
                );
            }
            let _ = ui.skeleton_ui.snapshot.get();
            card = card.child(super::super::live2d_bones::node_weight_panel(
                c.clone(),
                ui,
                part,
            ));
        }
    }
    card = card.child(disclosure("物理配置", state.physics));
    if state.physics.get() {
        let inherited = snap.tree.effective_physics_owner(node);
        let owner = local.map_or(PhysicsOwnership::Auto, |cap| cap.physics_owner);
        if owner == PhysicsOwnership::Auto
            && let Some((source, value)) = inherited
        {
            let name = snap.tree.node(source).map_or("?", |p| p.name.as_str());
            let label = match value {
                PhysicsOwnership::Skeleton => "骨骼",
                PhysicsOwnership::Deformer => "变形器",
                PhysicsOwnership::Auto => "自动",
            };
            card = card.child(
                text(SharedString::from(format!("继承自 {name}：{label}")))
                    .text_xs()
                    .text_color(rgb(L2D_TEXT_MUTED)),
            );
        }
        card = card.child(super::order_mask::physics_panel(c, ui, snap, node, status));
    }
    card
}
