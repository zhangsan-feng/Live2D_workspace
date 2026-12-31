//! Source-UV topology authoring. Source animation indices stay intact.
use super::properties::{apply, row};
use super::*;
use avatar_core::live2d::layer_tree::topology::MeshTopology;
use avatar_pipeline::{LayerTreeEdit, LayerTreeSnapshot, live2d_data::MeshSourcePreview};
use nsh_core::element::ImageSrc;

pub(super) fn panel(
    c: &AppController,
    ui: WorkbenchSignals,
    snap: &LayerTreeSnapshot,
    node: NodeId,
    preview: &MeshSourcePreview,
    status: Signal<SharedString>,
) -> View {
    let Some(mesh) = snap.tree.nodes[node].capabilities.topology.clone() else {
        let c = c.clone();
        let mesh = MeshTopology::from_source(preview.vertices.len(), &preview.triangles);
        return view().child(tree_view::mini_btn("＋ 编辑网格拓扑", move || {
            apply(
                &c,
                ui,
                status,
                LayerTreeEdit::SetTopology {
                    node,
                    topology: Some(mesh.clone()),
                },
            )
        }));
    };
    let vertex = signal(0usize);
    let triangle = signal(0usize);
    let edit_face = signal(false);
    let extent = [
        220.0 * preview.width as f32 / preview.width.max(preview.height).max(1) as f32,
        220.0 * preview.height as f32 / preview.width.max(preview.height).max(1) as f32,
    ];
    let points: Vec<[f32; 2]> = mesh
        .vertices
        .iter()
        .map(|v| {
            let mut p = [0.0; 2];
            for &(i, w) in &v.source {
                if let Some(uv) = preview.vertices.get(i as usize) {
                    for k in 0..2 {
                        p[k] += uv[k] * w;
                    }
                }
            }
            [p[0] * extent[0], p[1] * extent[1]]
        })
        .collect();
    let hits = points.clone();
    let hit_faces = mesh.triangles.clone();
    let faces = mesh.triangles.clone();
    let image_src = ImageSrc::rgba(
        preview.width,
        preview.height,
        preview.rgba8.as_ref().clone(),
    )
    .size(size(px(extent[0]), px(extent[1])));
    let surface = view()
        .relative()
        .w(px(extent[0]))
        .h(px(extent[1]))
        .cursor_pointer()
        .on_press_down(move |e: &PressEvent| {
            let p = [e.position.x.0, e.position.y.0];
            let dist = |a: [f32; 2]| (a[0] - p[0]).hypot(a[1] - p[1]);
            if edit_face.get() {
                if let Some((i, _)) = hit_faces.iter().enumerate().min_by(|(_, a), (_, b)| {
                    let center = |t: &&[u32; 3]| {
                        let [a, b, c] = t.map(|v| hits[v as usize]);
                        [(a[0] + b[0] + c[0]) / 3.0, (a[1] + b[1] + c[1]) / 3.0]
                    };
                    dist(center(a)).total_cmp(&dist(center(b)))
                }) {
                    triangle.set(i);
                }
            } else if let Some((i, _)) = hits
                .iter()
                .enumerate()
                .min_by(|(_, a), (_, b)| dist(**a).total_cmp(&dist(**b)))
            {
                vertex.set(i);
            }
        })
        .child(
            image(image_src)
                .absolute()
                .top(px(0.0))
                .left(px(0.0))
                .w(px(extent[0]))
                .h(px(extent[1]))
                .pointer_events(PointerEvents::None),
        )
        .child(
            canvas(move || {
                let mut p = Painter::new();
                for (i, t) in faces.iter().enumerate() {
                    let [a, b, c] = t.map(|v| points[v as usize]);
                    p = p
                        .begin_path()
                        .move_to(a[0], a[1])
                        .line_to(b[0], b[1])
                        .line_to(c[0], c[1])
                        .close_path()
                        .stroke_color(if edit_face.get() && triangle.get() == i {
                            rgb(0xffa726)
                        } else {
                            rgba(0x46b8f080)
                        })
                        .line_width(0.8)
                        .stroke();
                }
                for (i, v) in points.iter().enumerate() {
                    let active = !edit_face.get() && vertex.get() == i;
                    p = p
                        .begin_path()
                        .arc(
                            v[0],
                            v[1],
                            if active { 4.0 } else { 1.5 },
                            0.0,
                            std::f32::consts::TAU,
                        )
                        .fill_color(if active { rgb(0xffa726) } else { rgb(0x55c7ff) })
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
    let reset = c.clone();
    let split = c.clone();
    let remove = c.clone();
    let remove_face = c.clone();
    let add = c.clone();
    let split_mesh = mesh.clone();
    let rem_mesh = mesh.clone();
    let rem_face_mesh = mesh.clone();
    let add_mesh = mesh.clone();
    let input = signal(String::new());
    let ctrl = c.clone();
    view()
        .flex()
        .flex_col()
        .gap(px(4.0))
        .child(
            text(format!(
                "拓扑 · {} 顶点 / {} 三角面",
                mesh.vertices.len(),
                mesh.triangles.len()
            ))
            .text_xs(),
        )
        .child(
            view()
                .flex()
                .flex_row()
                .gap(px(3.0))
                .child(l2d_pill_button(
                    || "顶点".into(),
                    move || !edit_face.get(),
                    move || edit_face.set(false),
                ))
                .child(l2d_pill_button(
                    || "三角面".into(),
                    move || edit_face.get(),
                    move || edit_face.set(true),
                ))
                .child(tree_view::mini_btn("恢复源网格", move || {
                    apply(
                        &reset,
                        ui,
                        status,
                        LayerTreeEdit::SetTopology {
                            node,
                            topology: None,
                        },
                    )
                })),
        )
        .child(surface)
        .child(when(
            move || edit_face.get(),
            move || {
                let c = split.clone();
                let mesh = split_mesh.clone();
                let remove = remove_face.clone();
                let rm = rem_face_mesh.clone();
                view()
                    .flex()
                    .flex_row()
                    .flex_wrap()
                    .gap(px(3.0))
                    .child(text(move || format!("面 #{}", triangle.get())).text_xs())
                    .child(tree_view::mini_btn("拆分添加顶点", move || {
                        let mut next = mesh.clone();
                        match next.split(triangle.get()) {
                            Ok(_) => apply(
                                &c,
                                ui,
                                status,
                                LayerTreeEdit::SetTopology {
                                    node,
                                    topology: Some(next),
                                },
                            ),
                            Err(e) => status.set(e.into()),
                        }
                    }))
                    .child(tree_view::mini_btn("删除面", move || {
                        let mut next = rm.clone();
                        let i = triangle.get();
                        if i < next.triangles.len() {
                            next.triangles.remove(i);
                            apply(
                                &remove,
                                ui,
                                status,
                                LayerTreeEdit::SetTopology {
                                    node,
                                    topology: Some(next),
                                },
                            );
                        }
                    }))
            },
        ))
        .child(when(
            move || !edit_face.get(),
            move || {
                let c = remove.clone();
                let mesh = rem_mesh.clone();
                view()
                    .flex()
                    .flex_row()
                    .gap(px(3.0))
                    .child(text(move || format!("顶点 #{}", vertex.get())).text_xs())
                    .child(tree_view::mini_btn("删除顶点", move || {
                        let mut next = mesh.clone();
                        match next.remove_vertex(vertex.get()) {
                            Ok(_) => apply(
                                &c,
                                ui,
                                status,
                                LayerTreeEdit::SetTopology {
                                    node,
                                    topology: Some(next),
                                },
                            ),
                            Err(e) => status.set(e.into()),
                        }
                    }))
            },
        ))
        .child(row(
            "新三角面",
            view()
                .flex()
                .flex_row()
                .gap(px(3.0))
                .flex_1()
                .child(
                    nsh_core::element::input()
                        .placeholder("0,1,2")
                        .flex_1()
                        .min_w(px(0.0))
                        .text_xs()
                        .on_change(move |s: &str| input.set(s.to_owned())),
                )
                .child(tree_view::mini_btn("添加", move || {
                    let next_ids: Result<Vec<u32>, _> =
                        input.get().split(',').map(|s| s.trim().parse()).collect();
                    let Ok(ids) = next_ids else {
                        status.set("请输入三个顶点编号".into());
                        return;
                    };
                    let Ok(t): Result<[u32; 3], _> = ids.try_into() else {
                        status.set("请输入三个顶点编号".into());
                        return;
                    };
                    let mut next = add_mesh.clone();
                    next.triangles.push(t);
                    apply(
                        &add,
                        ui,
                        status,
                        LayerTreeEdit::SetTopology {
                            node,
                            topology: Some(next),
                        },
                    );
                })),
        ))
        .child(dynamic(move || {
            let i = vertex.get().min(mesh.vertices.len() - 1);
            let mut fields = view().flex().flex_col().gap(px(2.0));
            for (axis, label) in [(0, "顶点 X 偏移"), (1, "顶点 Y 偏移")] {
                let ctrl = ctrl.clone();
                let mesh = mesh.clone();
                fields = fields.child(row(
                    label,
                    super::properties::editable(
                        format!("topology-{node}-{i}-{axis}"),
                        mesh.vertices[i].offset[axis].to_string(),
                        move |s| {
                            if let Ok(v) = s.parse::<f32>() {
                                let mut next = mesh.clone();
                                next.vertices[i].offset[axis] = v;
                                apply(
                                    &ctrl,
                                    ui,
                                    status,
                                    LayerTreeEdit::SetTopology {
                                        node,
                                        topology: Some(next),
                                    },
                                );
                            }
                        },
                    ),
                ));
            }
            vec![fields.into_element()]
        }))
}
