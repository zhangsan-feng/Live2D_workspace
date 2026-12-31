//! Tick ruler and drag-to-seek surface with selected node's actual keyed time markers.
use super::*;
use nsh_core::geometry::relative;

pub(super) fn ruler(controller: AppController, ui: WorkbenchSignals) -> View {
    let width = signal(0.0f32);
    let dragging = signal(false);
    let last = signal(None::<std::time::Instant>);
    let press = controller.clone();
    let drag = controller.clone();
    let release = controller.clone();
    let marker_ctrl = controller;
    let apply = move |c: &AppController, x: f32| {
        if width.get() > 0.0 {
            let t = (x / width.get()).clamp(0.0, 1.0) * clock(ui).duration;
            transport::seek(c, ui, (t * 30.0).round() / 30.0);
        }
    };
    let fraction = move || {
        let c = clock(ui);
        (c.time / c.duration.max(0.001)).clamp(0.0, 1.0)
    };
    view()
        .flex()
        .flex_col()
        .gap(px(2.0))
        .w_full()
        .child(
            view()
                .flex()
                .flex_row()
                .justify_between()
                .w_full()
                .children((0..=8).map(move |i| {
                    text(move || {
                        SharedString::from(format!("{:.1}", clock(ui).duration * i as f32 / 8.0))
                    })
                    .text_xs()
                    .text_color(rgb(L2D_TEXT_MUTED))
                })),
        )
        .child(
            view()
                .relative()
                .w_full()
                .h(px(23.0))
                .bg(rgb(L2D_BG_CONTROL))
                .rounded(px(4.0))
                .cursor_pointer()
                .on_layout(move |b: &Bounds<Points>| {
                    if width.get() != b.size.width.0 {
                        width.set(b.size.width.0);
                    }
                })
                .on_press_down(move |e: &PressEvent| {
                    dragging.set(true);
                    last.set(Some(std::time::Instant::now()));
                    apply(&press, e.position.x.0);
                })
                .on_mouse_move(move |e: &MouseEvent| {
                    if dragging.get() && e.pressed_button == Some(MouseButton::Left) {
                        if last
                            .get()
                            .is_none_or(|at| at.elapsed() >= std::time::Duration::from_millis(16))
                        {
                            apply(&drag, e.position.x.0);
                            last.set(Some(std::time::Instant::now()));
                        }
                    } else if dragging.get() {
                        dragging.set(false);
                    }
                })
                .on_mouse_up(move |e: &MouseEvent| {
                    if dragging.get() {
                        apply(&release, e.position.x.0);
                    }
                    dragging.set(false);
                })
                .child(
                    view()
                        .absolute()
                        .left(px(0.0))
                        .right(px(0.0))
                        .bottom(px(0.0))
                        .h(px(4.0))
                        .pointer_events(PointerEvents::None)
                        .child(
                            view()
                                .h_full()
                                .w(move || relative(fraction()))
                                .bg(rgb(L2D_ACCENT)),
                        ),
                )
                .child(dynamic(move || {
                    let _ = ui.layer_revision.get();
                    let _ = ui.live2d_revision.get();
                    if ui.timeline_source.get() != Source::Nodes {
                        return Vec::<AnyElement>::new();
                    }
                    let duration = ui.node_duration.get();
                    if duration <= 0.0 {
                        return vec![];
                    }
                    let snap = marker_ctrl.layer_tree_snapshot();
                    let Some(a) = snap
                        .tree
                        .node(ui.layer_selected_node.get())
                        .and_then(|n| n.capabilities.animation.as_ref())
                    else {
                        return vec![];
                    };
                    let mut keys: Vec<_> = a
                        .tracks
                        .iter()
                        .flat_map(|t| t.keys.iter().map(|k| k.t))
                        .collect();
                    keys.sort_by(f32::total_cmp);
                    keys.dedup_by(|a, b| (*a - *b).abs() < 0.001);
                    keys.into_iter()
                        .map(|t| {
                            view()
                                .absolute()
                                .left(move || {
                                    px((t / duration).clamp(0.0, 1.0)
                                        * (width.get() - 5.0).max(0.0))
                                })
                                .top(px(9.0))
                                .w(px(5.0))
                                .h(px(5.0))
                                .rounded(px(2.0))
                                .bg(rgb(0xD79B38))
                                .pointer_events(PointerEvents::None)
                                .into_element()
                        })
                        .collect()
                }))
                .child(
                    view()
                        .absolute()
                        .left(move || px(fraction() * (width.get() - 2.0).max(0.0)))
                        .top(px(0.0))
                        .bottom(px(0.0))
                        .w(px(2.0))
                        .bg(rgb(L2D_ACCENT))
                        .pointer_events(PointerEvents::None),
                ),
        )
}
