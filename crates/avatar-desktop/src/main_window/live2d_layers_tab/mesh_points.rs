//! Source-image control point editor using the same setup geometry as the renderer.
use super::super::live2d_inspector::l2d_card;
use super::tree_view::mini_btn;
use super::*;
use avatar_core::live2d::layer_tree::{
    AnimationTarget, NodeAnimation, animation::NodeAnimationEdit,
};
use avatar_pipeline::{LayerTreeEdit, LayerTreeSnapshot};
use nsh_core::element::ImageSrc;

pub(super) fn panel(
    c: &AppController,
    ui: WorkbenchSignals,
    snap: &LayerTreeSnapshot,
    node: NodeId,
    animation: animation::AnimationUi,
) -> View {
    let n = &snap.tree.nodes[node];
    let card = l2d_card("网格 / 源图顶点");
    let Some(mesh) = n.capabilities.mesh.as_ref() else {
        return card.child(text("当前节点没有可编辑网格。").text_xs());
    };
    let Some(tex) = n
        .part_id()
        .and_then(|id| c.live2d_textures().into_iter().find(|t| t.part_id == id))
    else {
        return card.child(text("组节点的网格能力；请选择图片子节点编辑顶点。").text_xs());
    };
    let preview = tex.mesh_preview.clone();
    let extent = [
        220.0 * preview.width as f32 / preview.width.max(preview.height).max(1) as f32,
        220.0 * preview.height as f32 / preview.width.max(preview.height).max(1) as f32,
    ];
    let marks = mesh.marked_vertices.clone();
    let draw = preview.clone();
    let draw_marks = marks.clone();
    let hit = preview.clone();
    let ctrl = c.clone();
    let status = signal(SharedString::from(""));
    let src = ImageSrc::rgba(
        preview.width,
        preview.height,
        preview.rgba8.as_ref().clone(),
    )
    .size(size(px(extent[0]), px(extent[1])));
    let surface = view()
        .relative()
        .w(px(extent[0]))
        .h(px(extent[1]))
        .bg(rgb(L2D_BG_CONTROL))
        .cursor_pointer()
        .on_press_down(move |e: &PressEvent| {
            let p = [e.position.x.0, e.position.y.0];
            let nearest = hit
                .vertices
                .iter()
                .enumerate()
                .filter(|(_, uv)| uv[0].is_finite() && uv[1].is_finite())
                .map(|(i, uv)| {
                    (
                        i,
                        (p[0] - uv[0] * extent[0]).hypot(p[1] - uv[1] * extent[1]),
                    )
                })
                .min_by(|a, b| a.1.total_cmp(&b.1));
            if let Some((i, d)) = nearest
                && d <= 12.0
            {
                match ctrl.edit_layer_tree(LayerTreeEdit::ToggleMeshVertex {
                    node,
                    vertex: i as u32,
                }) {
                    Ok(_) => ui.layer_revision.update(|r| *r = r.wrapping_add(1)),
                    Err(e) => status.set(e.into()),
                }
            }
        })
        .child(
            image(src)
                .absolute()
                .top(px(0.0))
                .left(px(0.0))
                .w(px(extent[0]))
                .h(px(extent[1]))
                .pointer_events(PointerEvents::None),
        )
        .child(
            canvas(move || {
                let point = |i: usize| {
                    draw.vertices
                        .get(i)
                        .map(|v| [v[0] * extent[0], v[1] * extent[1]])
                };
                let mut p = Painter::new();
                for t in draw.triangles.chunks_exact(3) {
                    if let (Some(a), Some(b), Some(c)) = (
                        point(t[0] as usize),
                        point(t[1] as usize),
                        point(t[2] as usize),
                    ) {
                        p = p
                            .begin_path()
                            .move_to(a[0], a[1])
                            .line_to(b[0], b[1])
                            .line_to(c[0], c[1])
                            .close_path()
                            .stroke_color(rgba(0x46b8f080))
                            .line_width(0.65)
                            .stroke();
                    }
                }
                for (i, v) in draw.vertices.iter().enumerate() {
                    let marked = draw_marks.contains(&(i as u32));
                    p = p
                        .begin_path()
                        .arc(
                            v[0] * extent[0],
                            v[1] * extent[1],
                            if marked { 3.8 } else { 1.6 },
                            0.0,
                            std::f32::consts::TAU,
                        )
                        .fill_color(if marked { rgb(0xffa726) } else { rgb(0x55c7ff) })
                        .fill();
                }
                p
            })
            .absolute()
            .top(px(0.0))
            .left(px(0.0))
            .w(px(extent[0]))
            .h(px(extent[1]))
            .pointer_events(PointerEvents::None),
        );
    let mut result = card
        .child(
            text(format!(
                "{} × {} px · {} 顶点 · {} 标记",
                tex.width,
                tex.height,
                preview.vertices.len(),
                marks.len()
            ))
            .text_xs(),
        )
        .child(text("点击蓝色网格顶点添加或取消橙色控制点；选择 X/Y 添加动作帧。").text_xs())
        .child(surface);
    if let (
        Some(binding),
        avatar_core::live2d::layer_tree::LayerNodeKind::ArtLayer { bounds, .. },
    ) = (&n.capabilities.parameter_binding, &n.kind)
    {
        let edit_open = ui.mesh_keyform_mode;
        let ctrl = c.clone();
        let binding = binding.clone();
        let preview = preview.clone();
        let bounds = *bounds;
        result = result
            .child(mini_btn("参数关键形状 · 拖动顶点", move || {
                edit_open.update(|v| *v = !*v)
            }))
            .child(when(
                move || edit_open.get(),
                move || {
                    super::mesh_keyform::panel(
                        ctrl.clone(),
                        ui,
                        node,
                        binding.clone(),
                        preview.clone(),
                        bounds,
                    )
                },
            ));
    }
    result = result.child(super::topology::panel(c, ui, snap, node, &preview, status));
    let has_anim = n.capabilities.animation.is_some();
    for i in marks {
        let Some(uv) = preview.vertices.get(i as usize) else {
            continue;
        };
        let mut row = view()
            .flex()
            .flex_row()
            .flex_wrap()
            .gap(px(4.0))
            .items_center()
            .child(
                text(format!(
                    "#{} ({:.0}, {:.0})",
                    i,
                    uv[0] * tex.width as f32,
                    uv[1] * tex.height as f32
                ))
                .text_xs(),
            );
        for (label, target) in [
            ("X", AnimationTarget::VertexX(i)),
            ("Y", AnimationTarget::VertexY(i)),
        ] {
            let ctrl = c.clone();
            row = row.child(mini_btn(label, move || {
                if !has_anim {
                    if let Err(e) = ctrl.edit_layer_tree(LayerTreeEdit::Animate {
                        node,
                        edit: NodeAnimationEdit::Replace(Some(NodeAnimation::default())),
                    }) {
                        status.set(e.into());
                        return;
                    }
                }
                animation.select_vertex(target.clone());
                ui.layer_open_features.update(|open| {
                    open.insert(super::LayerFeature::Animation);
                });
                ui.timeline_source
                    .set(crate::main_window::live2d_timeline::Source::Nodes);
                ui.layer_revision.update(|r| *r = r.wrapping_add(1));
            }));
        }
        result = result.child(row);
    }
    let save = c.clone();
    let revision = snap.model_revision;
    result
        .child(mini_btn("保存控制点", move || {
            status.set(match save.save_node_animations(revision) {
                Ok(_) => "已保存".into(),
                Err(e) => e.into(),
            });
        }))
        .child(text(move || status.get()).text_xs())
}
