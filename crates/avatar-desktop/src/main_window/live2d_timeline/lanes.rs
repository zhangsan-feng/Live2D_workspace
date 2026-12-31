//! Dedicated scrollable keyframe lanes, revealed when the 2D timeline is expanded.
use super::*;
use avatar_core::live2d::layer_tree::AnimationTarget;
use nsh_core::geometry::relative;

fn label(t: &AnimationTarget) -> String {
    use AnimationTarget::*;
    match t {
        TranslateX => "位移 X".into(),
        TranslateY => "位移 Y".into(),
        Rotation => "旋转".into(),
        ScaleX => "缩放 X".into(),
        ScaleY => "缩放 Y".into(),
        Opacity => "透明度".into(),
        VertexX(i) => format!("顶点 {i} X"),
        VertexY(i) => format!("顶点 {i} Y"),
        BindVertexX(i) => format!("绑定顶点 {i} X"),
        BindVertexY(i) => format!("绑定顶点 {i} Y"),
        Parameter(id) => id.clone(),
        _ => format!("{t:?}"),
    }
}
pub(super) fn panel(c: AppController, ui: WorkbenchSignals) -> impl IntoElement {
    scroll()
        .flex_1()
        .min_h(px(0.0))
        .w_full()
        .child(
            view()
                .flex()
                .flex_col()
                .gap(px(2.0))
                .child(dynamic(move || {
                    let _ = ui.layer_revision.get();
                    let _ = ui.live2d_revision.get();
                    if ui.timeline_source.get() == Source::Clip {
                        return vec![lane(&c, ui, "模型动作".into(), vec![]).into_element()];
                    }
                    let snap = c.layer_tree_snapshot();
                    let Some(a) = snap
                        .tree
                        .node(ui.layer_selected_node.get())
                        .and_then(|n| n.capabilities.animation.as_ref())
                    else {
                        return vec![
                            text("选择有动作帧的图层以查看轨道")
                                .text_xs()
                                .text_color(rgb(L2D_TEXT_MUTED))
                                .into_element(),
                        ];
                    };
                    a.tracks
                        .iter()
                        .map(|t| {
                            lane(
                                &c,
                                ui,
                                label(&t.target),
                                t.keys.iter().map(|k| k.t).collect(),
                            )
                            .into_element()
                        })
                        .collect()
                })),
        )
}
fn lane(c: &AppController, ui: WorkbenchSignals, name: String, keys: Vec<f32>) -> View {
    let width = signal(0.0f32);
    let jump = c.clone();
    let markers = c.clone();
    view()
        .flex()
        .flex_row()
        .items_center()
        .gap(px(4.0))
        .h(px(22.0))
        .w_full()
        .child(text(name).w(px(90.0)).truncate().text_xs())
        .child(
            view()
                .relative()
                .flex_1()
                .h_full()
                .rounded(px(3.0))
                .bg(rgb(L2D_BG_CONTROL))
                .on_layout(move |b: &Bounds<Points>| {
                    if width.get() != b.size.width.0 {
                        width.set(b.size.width.0);
                    }
                })
                .on_press_down(move |e: &PressEvent| {
                    if width.get() > 0.0 {
                        transport::seek(
                            &jump,
                            ui,
                            (e.position.x.0 / width.get()).clamp(0.0, 1.0) * clock(ui).duration,
                        );
                    }
                })
                .child(
                    view()
                        .absolute()
                        .left(px(0.0))
                        .top(px(0.0))
                        .bottom(px(0.0))
                        .w(move || {
                            relative(
                                (clock(ui).time / clock(ui).duration.max(0.001)).clamp(0.0, 1.0),
                            )
                        })
                        .bg(rgb(L2D_ACCENT_SOFT))
                        .pointer_events(PointerEvents::None),
                )
                .children(keys.into_iter().map(move |t| {
                    let c = markers.clone();
                    view()
                        .absolute()
                        .top(px(6.0))
                        .left(move || {
                            px((t / clock(ui).duration.max(0.001)).clamp(0.0, 1.0)
                                * (width.get() - 9.0).max(0.0))
                        })
                        .w(px(9.0))
                        .h(px(9.0))
                        .rounded(px(2.0))
                        .bg(rgb(0xD79B38))
                        .cursor_pointer()
                        .on_press(move || transport::seek(&c, ui, t))
                })),
        )
}
