//! Source-mesh drag authoring for parameter-space keyforms, committing one atomic shape per gesture.
use super::*;
use avatar_core::live2d::layer_tree::{
    AnimationTarget,
    parameter_shapes::{ParameterBinding, ParameterForm, ParameterShapeEdit, ParameterValue},
};
use avatar_pipeline::{LayerTreeEdit, live2d_data::MeshSourcePreview};
use nsh_core::element::ImageSrc;
use std::{collections::BTreeMap, sync::Arc};

#[derive(Clone, Debug, PartialEq)]
struct Drag {
    vertex: u32,
    start: [f32; 2],
    delta: [f32; 2],
    origin: [f32; 2],
    location: Vec<f32>,
    values: Vec<ParameterValue>,
}
fn offsets(values: &[ParameterValue]) -> BTreeMap<u32, [f32; 2]> {
    let mut out = BTreeMap::<u32, [f32; 2]>::new();
    for v in values {
        match v.target {
            AnimationTarget::BindVertexX(i) => out.entry(i).or_default()[0] = v.value,
            AnimationTarget::BindVertexY(i) => out.entry(i).or_default()[1] = v.value,
            _ => {}
        }
    }
    out
}
fn coords(c: &AppController, b: &ParameterBinding) -> Vec<f32> {
    b.axes
        .iter()
        .map(|id| c.get_studio_live2d_param(id))
        .collect()
}
fn display(uv: [f32; 2], offset: [f32; 2], extent: [f32; 2], canvas: [f32; 2]) -> [f32; 2] {
    [
        (uv[0] + offset[0] / canvas[0]) * extent[0],
        (uv[1] + offset[1] / canvas[1]) * extent[1],
    ]
}
pub(super) fn panel(
    c: AppController,
    ui: WorkbenchSignals,
    node: NodeId,
    b: ParameterBinding,
    preview: Arc<MeshSourcePreview>,
    bounds: [f32; 4],
) -> View {
    let extent = [
        220.0 * preview.width as f32 / preview.width.max(preview.height).max(1) as f32,
        220.0 * preview.height as f32 / preview.width.max(preview.height).max(1) as f32,
    ];
    let canvas_size = [bounds[2].max(1.0), bounds[3].max(1.0)];
    let drag = signal(None::<Drag>);
    let status = signal(SharedString::from(""));
    let hit = preview.clone();
    let hit_b = b.clone();
    let hit_ctrl = c.clone();
    let draw = preview.clone();
    let draw_b = b.clone();
    let draw_ctrl = c.clone();
    let commit = c;
    let src = ImageSrc::rgba(
        preview.width,
        preview.height,
        preview.rgba8.as_ref().clone(),
    )
    .size(size(px(extent[0]), px(extent[1])));
    view()
        .flex()
        .flex_col()
        .gap(px(3.0))
        .child(text("拖动网格顶点，松开时保存到当前参数组合；主视口预览实际变形。").text_xs())
        .child(
            view()
                .relative()
                .w(px(extent[0]))
                .h(px(extent[1]))
                .bg(rgb(L2D_BG_CONTROL))
                .cursor_pointer()
                .on_press_down(move |e: &PressEvent| {
                    let location = coords(&hit_ctrl, &hit_b);
                    let values = hit_b.sample(&location);
                    let map = offsets(&values);
                    let start = [e.position.x.0, e.position.y.0];
                    let nearest = hit
                        .vertices
                        .iter()
                        .enumerate()
                        .map(|(i, &uv)| {
                            let pt = display(
                                uv,
                                map.get(&(i as u32)).copied().unwrap_or_default(),
                                extent,
                                canvas_size,
                            );
                            (i as u32, (pt[0] - start[0]).hypot(pt[1] - start[1]))
                        })
                        .min_by(|a, b| a.1.total_cmp(&b.1));
                    if let Some((vertex, d)) = nearest.filter(|(_, d)| *d <= 12.0) {
                        let _ = d;
                        drag.set(Some(Drag {
                            vertex,
                            start,
                            delta: [0.0; 2],
                            origin: map.get(&vertex).copied().unwrap_or_default(),
                            location,
                            values,
                        }));
                    }
                })
                .on_mouse_move(move |e: &MouseEvent| {
                    if e.pressed_button == Some(MouseButton::Left) {
                        drag.update(|d| {
                            if let Some(d) = d {
                                d.delta = [
                                    (e.position.x.0 - d.start[0]) * canvas_size[0] / extent[0],
                                    (e.position.y.0 - d.start[1]) * canvas_size[1] / extent[1],
                                ];
                            }
                        });
                    } else if drag.get().is_some() {
                        drag.set(None);
                    }
                })
                .on_mouse_up(move |e: &MouseEvent| {
                    let Some(mut d) = drag.get() else {
                        return;
                    };
                    drag.set(None);
                    d.delta = [
                        (e.position.x.0 - d.start[0]) * canvas_size[0] / extent[0],
                        (e.position.y.0 - d.start[1]) * canvas_size[1] / extent[1],
                    ];
                    if d.delta.iter().any(|v| !v.is_finite()) || d.delta == [0.0; 2] {
                        return;
                    }
                    for (target, value) in [
                        (
                            AnimationTarget::BindVertexX(d.vertex),
                            d.origin[0] + d.delta[0],
                        ),
                        (
                            AnimationTarget::BindVertexY(d.vertex),
                            d.origin[1] + d.delta[1],
                        ),
                    ] {
                        d.values.retain(|v| v.target != target);
                        d.values.push(ParameterValue {
                            value: target.sanitize(value),
                            target,
                        });
                    }
                    let edit = LayerTreeEdit::Parameter(ParameterShapeEdit::SetForm {
                        node,
                        form: ParameterForm {
                            location: d.location.clone(),
                            values: d.values,
                        },
                    });
                    match commit.edit_layer_tree(edit) {
                        Ok(_) => {
                            let transaction = commit.begin_parameter_edit();
                            for (id, v) in b.axes.iter().zip(d.location) {
                                commit.update_parameter_edit(transaction, id, v);
                            }
                            if !ui.live2d_mode.get().is_manual_pose() {
                                ui.live2d_mode.set(avatar_core::Live2DTrackingMode::Manual);
                            }
                            ui.layer_revision.update(|v| *v = v.wrapping_add(1));
                            ui.live2d_param_rev.update(|v| *v = v.wrapping_add(1));
                        }
                        Err(e) => status.set(e.into()),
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
                        let _ = ui.live2d_param_rev.get();
                        let active = drag.get();
                        let mut map = offsets(
                            &active
                                .as_ref()
                                .map(|d| d.values.clone())
                                .unwrap_or_else(|| draw_b.sample(&coords(&draw_ctrl, &draw_b))),
                        );
                        if let Some(d) = &active {
                            map.insert(
                                d.vertex,
                                [d.origin[0] + d.delta[0], d.origin[1] + d.delta[1]],
                            );
                        }
                        let points: Vec<_> = draw
                            .vertices
                            .iter()
                            .enumerate()
                            .map(|(i, &uv)| {
                                display(
                                    uv,
                                    map.get(&(i as u32)).copied().unwrap_or_default(),
                                    extent,
                                    canvas_size,
                                )
                            })
                            .collect();
                        let mut p = Painter::new();
                        for t in draw.triangles.chunks_exact(3) {
                            if let (Some(a), Some(b), Some(c)) = (
                                points.get(t[0] as usize),
                                points.get(t[1] as usize),
                                points.get(t[2] as usize),
                            ) {
                                p = p
                                    .begin_path()
                                    .move_to(a[0], a[1])
                                    .line_to(b[0], b[1])
                                    .line_to(c[0], c[1])
                                    .close_path()
                                    .stroke_color(rgba(0x46b8f090))
                                    .line_width(0.65)
                                    .stroke();
                            }
                        }
                        for (i, v) in points.iter().enumerate() {
                            let selected = active.as_ref().is_some_and(|d| d.vertex as usize == i);
                            p = p
                                .begin_path()
                                .arc(
                                    v[0],
                                    v[1],
                                    if selected { 4.0 } else { 2.0 },
                                    0.0,
                                    std::f32::consts::TAU,
                                )
                                .fill_color(if selected {
                                    rgb(0xFFA726)
                                } else {
                                    rgb(0x55C7FF)
                                })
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
                ),
        )
        .child(text(move || status.get()).text_xs())
}
