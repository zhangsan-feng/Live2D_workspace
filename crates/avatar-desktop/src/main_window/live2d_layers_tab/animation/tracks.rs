//! Paged typed track selector and value ranges. No role-specific animation logic.
use super::*;
use avatar_core::live2d::{layer_tree::LayerNode, params::PARAM_DEFINITIONS};

pub(super) fn label(t: &AnimationTarget) -> String {
    use AnimationTarget::*;
    match t {
        TranslateX => "位移 X",
        TranslateY => "位移 Y",
        Rotation => "旋转 °",
        ScaleX => "缩放 X",
        ScaleY => "缩放 Y",
        Opacity => "透明度",
        Visible => "可见",
        DrawOrder => "层序 Z",
        WarpStrength => "变形幅度",
        MeshBendX => "网格弯曲 X",
        MeshBendY => "网格弯曲 Y",
        Frame => "子层帧序号",
        VertexX(i) => return format!("顶点 {i} X"),
        VertexY(i) => return format!("顶点 {i} Y"),
        Parameter(id) => {
            return avatar_core::live2d::params::param_def(id)
                .map_or(id.clone(), |d| d.label_zh.to_owned());
        }
        BoneRotation(name) => return format!("{name} · 旋转 °"),
        BoneTranslateX(name) => return format!("{name} · 位移 X"),
        BoneTranslateY(name) => return format!("{name} · 位移 Y"),
        BoneScaleX(name) => return format!("{name} · 轴向缩放"),
        BoneScaleY(name) => return format!("{name} · 横向缩放"),
        ConstraintMix(id) => return format!("{id} · 约束权重"),
        BindVertexX(i) => return format!("绑定顶点 {i} X"),
        BindVertexY(i) => return format!("绑定顶点 {i} Y"),
    }
    .to_owned()
}
pub(super) fn range(
    t: &AnimationTarget,
    n: &LayerNode,
    snap: &LayerTreeSnapshot,
) -> (f32, f32, f32) {
    use AnimationTarget::*;
    let (mut lo, mut hi) = t.bounds();
    if let Parameter(id) = t {
        if let Some(p) = snap.tree.parameter_spec(id) {
            lo = p.min;
            hi = p.max;
        }
    }
    if matches!(t, Frame) {
        hi = n.children.len().saturating_sub(1) as f32;
    }
    let step = match t {
        Rotation | BoneRotation(_) => 5.0,
        ScaleX | ScaleY | Opacity | WarpStrength | BoneScaleX(_) | BoneScaleY(_)
        | ConstraintMix(_) => 0.05,
        Visible | Frame => 1.0,
        DrawOrder => 1.0,
        Parameter(_) => ((hi - lo) / 40.0).max(0.01),
        _ => 5.0,
    };
    (step, lo, hi)
}
/// Do not reuse a mesh vertex or frame target from a different selected node.
pub(super) fn selected_target(state: AnimationUi, n: &LayerNode) -> AnimationTarget {
    use AnimationTarget::*;
    let target = state.target.get();
    let supported = match &target {
        VertexX(i) | VertexY(i) | BindVertexX(i) | BindVertexY(i) => {
            !n.is_group()
                && n.capabilities
                    .mesh
                    .as_ref()
                    .is_some_and(|m| (*i as usize) < m.vertex_count)
        }
        Frame => n.is_group() && !n.children.is_empty(),
        _ => true,
    };
    if supported { target } else { TranslateX }
}

pub(super) fn picker(state: AnimationUi, snap: &LayerTreeSnapshot, node: NodeId) -> View {
    use AnimationTarget::*;
    let n = &snap.tree.nodes[node];
    let category = state.category.get();
    let mut cats = view().flex().flex_row().flex_wrap().gap(px(4.0));
    for (i, name) in ["节点变换", "节点外观", "网格", "共享参数", "共享骨骼"]
        .into_iter()
        .enumerate()
    {
        cats = cats.child(button(name, category == i, move || {
            state.category.set(i);
            state.page.set(0);
        }));
    }
    let targets: Vec<AnimationTarget> = match category {
        0 => vec![TranslateX, TranslateY, Rotation, ScaleX, ScaleY],
        1 => {
            let mut v = vec![Opacity, Visible, DrawOrder, WarpStrength];
            if n.is_group() && !n.children.is_empty() {
                v.push(Frame);
            }
            v
        }
        2 => {
            let mut v = vec![MeshBendX, MeshBendY];
            if !n.is_group()
                && n.capabilities
                    .mesh
                    .as_ref()
                    .is_some_and(|m| m.vertex_count > 0)
            {
                if let Some(mesh) = &n.capabilities.mesh {
                    for &i in &mesh.marked_vertices {
                        v.extend([VertexX(i), VertexY(i)]);
                    }
                }
                v.push(VertexX(0));
                v.push(VertexY(0));
                v.push(BindVertexX(0));
                v.push(BindVertexY(0));
            }
            v
        }
        3 => {
            let mut ids: std::collections::BTreeSet<String> = PARAM_DEFINITIONS
                .iter()
                .filter(|p| !p.read_only_physics)
                .map(|p| p.id.to_owned())
                .collect();
            ids.extend(snap.tree.parameters.iter().map(|p| p.id.clone()));
            ids.extend(snap.rig.evaluation.driver_ranges.keys().cloned());
            ids.extend(snap.rig.evaluation.idle.iter().map(|i| i.parameter.clone()));
            ids.extend(
                snap.rig
                    .bones
                    .iter()
                    .flat_map(|b| b.iter_drivers())
                    .map(|d| d.param.clone()),
            );
            ids.into_iter()
                .filter(|id| {
                    avatar_core::live2d::params::param_def(id)
                        .is_none_or(|d| !d.read_only_physics && d.group != "physics")
                })
                .map(Parameter)
                .collect()
        }
        _ => snap
            .rig
            .bones
            .iter()
            .flat_map(|b| {
                [
                    BoneRotation(b.name.clone()),
                    BoneTranslateX(b.name.clone()),
                    BoneTranslateY(b.name.clone()),
                    BoneScaleX(b.name.clone()),
                    BoneScaleY(b.name.clone()),
                ]
            })
            .chain(
                snap.rig
                    .evaluation
                    .constraints
                    .iter()
                    .filter(|c| {
                        !matches!(
                            &c.operation,
                            avatar_core::live2d::skeleton2d::ConstraintKind::Physics(_)
                        )
                    })
                    .map(|c| ConstraintMix(c.id.clone())),
            )
            .collect(),
    };
    let max_page = targets.len().saturating_sub(1) / 12;
    let page = state.page.get().min(max_page);
    let mut row = view().flex().flex_row().flex_wrap().gap(px(4.0));
    let current = selected_target(state, n);
    for t in targets.into_iter().skip(page * 12).take(12) {
        row = row.child(button(label(&t), current == t, move || {
            state.target.set(t.clone())
        }));
    }
    let mut out = view().flex().flex_col().gap(px(4.0)).child(cats);
    if category == 3 || category == 4 {
        out = out.child(
            text("共享轨道会影响引用该参数或骨骼的其他节点。")
                .text_xs()
                .text_color(rgb(L2D_TEXT_MUTED)),
        );
    }
    out = out.child(row);
    if max_page > 0 {
        out = out.child(
            view()
                .flex()
                .flex_row()
                .gap(px(4.0))
                .child(mini_btn("上一页", move || {
                    state.page.set(page.saturating_sub(1))
                }))
                .child(
                    text(SharedString::from(format!("{}/{}", page + 1, max_page + 1)))
                        .text_xs()
                        .text_color(rgb(L2D_TEXT_MUTED)),
                )
                .child(mini_btn("下一页", move || {
                    state.page.set((page + 1).min(max_page))
                })),
        );
    }
    if let VertexX(i) | VertexY(i) | BindVertexX(i) | BindVertexY(i) = current {
        let make: fn(u32) -> AnimationTarget = match current {
            VertexX(_) => VertexX,
            VertexY(_) => VertexY,
            BindVertexX(_) => BindVertexX,
            _ => BindVertexY,
        };
        let max = n
            .capabilities
            .mesh
            .as_ref()
            .map_or(0, |m| m.vertex_count.saturating_sub(1)) as u32;
        out = out.child(
            view()
                .flex()
                .flex_row()
                .gap(px(4.0))
                .child(mini_btn("顶点−", move || {
                    state.target.set(make(i.saturating_sub(1)))
                }))
                .child(
                    text(SharedString::from(format!("顶点 {i}/{max}")))
                        .text_xs()
                        .text_color(rgb(L2D_TEXT_MUTED)),
                )
                .child(mini_btn("顶点+", move || {
                    state.target.set(make((i + 1).min(max)))
                })),
        );
    }
    out
}
