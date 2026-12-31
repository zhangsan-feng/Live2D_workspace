//! Preview authored source keyforms without inventing model-specific parameter names or poses.
use super::*;
use avatar_core::live2d::layer_tree::warp_info::WarpInfo;
pub(super) fn panel(
    c: &AppController,
    ui: WorkbenchSignals,
    snap: &LayerTreeSnapshot,
    node: NodeId,
) -> View {
    let resources: Vec<_> = snap
        .tree
        .effective_warp_chain(node)
        .iter()
        .filter_map(|id| snap.tree.warp_info.get(id).cloned())
        .filter(|r| !r.stored_locations.is_empty() && !r.axes.is_empty())
        .collect();
    if resources.is_empty() {
        return view();
    }
    let c = c.clone();
    view()
        .flex()
        .flex_col()
        .gap(px(3.0))
        .child(dynamic(move || {
            let id = ui.warp_selection.get();
            let r = resources
                .iter()
                .find(|w| w.id == id)
                .unwrap_or(&resources[0]);
            vec![resource(&c, ui, r).into_element()]
        }))
}
fn resource(c: &AppController, ui: WorkbenchSignals, r: &WarpInfo) -> View {
    let root = view()
        .flex()
        .flex_col()
        .gap(px(3.0))
        .child(header("模型已存储的关键形状"))
        .child(
            text(format!("{} · {}", r.id, r.axes.join(" / ")))
                .text_xs()
                .truncate(),
        );
    let mut stops = vec![];
    for i in 0..r.axes.len() {
        let mut values: Vec<_> = r
            .stored_locations
            .iter()
            .filter_map(|v| v.get(i).copied())
            .collect();
        values.sort_by(f32::total_cmp);
        values.dedup();
        stops.push(values);
    }
    if stops.len() == 1 && stops[0].len() <= 10 {
        return root.child(view().flex().flex_row().gap(px(3.0)).children(
            stops[0].iter().copied().map(|value| {
                let c = c.clone();
                let axes = r.axes.clone();
                let read = c.clone();
                let axis = axes[0].clone();
                view()
                    .flex_1()
                    .min_w(px(0.0))
                    .h(px(22.0))
                    .items_center()
                    .justify_center()
                    .cursor_pointer()
                    .bg(move || {
                        let _ = ui.live2d_param_rev.get();
                        rgb(
                            if (read.get_studio_live2d_param(&axis) - value).abs() < 0.001 {
                                L2D_ACCENT_SOFT
                            } else {
                                L2D_BG_CONTROL
                            },
                        )
                    })
                    .border(px(1.0))
                    .border_color(rgb(L2D_BORDER_SOFT))
                    .rounded(px(3.0))
                    .child(text(format!("● {value:.1}")).text_xs())
                    .on_press(move || jump(&c, ui, &axes, &[value]))
            }),
        ));
    }
    if stops.len() == 2 && stops[0].len() <= 10 && stops[1].len() <= 12 {
        let mut grid = view().flex().flex_col().gap(px(1.0));
        for &y in &stops[1] {
            let mut row = view()
                .flex()
                .flex_row()
                .gap(px(1.0))
                .child(text(format!("{y:.1}")).w(px(40.0)).text_xs());
            for &x in &stops[0] {
                let location = vec![x, y];
                let exists = r.stored_locations.contains(&location);
                let ctrl = c.clone();
                let axes = r.axes.clone();
                let read = c.clone();
                let read_axes = axes.clone();
                row = row.child(
                    view()
                        .flex_1()
                        .h(px(19.0))
                        .rounded(px(3.0))
                        .cursor_pointer()
                        .bg(move || {
                            let _ = ui.live2d_param_rev.get();
                            rgb(
                                if read_axes.iter().zip([x, y]).all(|(id, v)| {
                                    (read.get_studio_live2d_param(id) - v).abs() < 0.001
                                }) {
                                    L2D_ACCENT_SOFT
                                } else {
                                    L2D_BG_CONTROL
                                },
                            )
                        })
                        .border(px(1.0))
                        .border_color(rgb(if exists { L2D_ACCENT } else { L2D_BORDER_SOFT }))
                        .on_press(move || jump(&ctrl, ui, &axes, &location))
                        .items_center()
                        .justify_center()
                        .child(
                            text(if exists { "●" } else { "○" })
                                .text_xs()
                                .text_color(rgb(if exists { 0x238A5C } else { L2D_TEXT_MUTED })),
                        ),
                );
            }
            grid = grid.child(row);
        }
        return root.child(grid);
    }
    let ctrl = c.clone();
    let axes = r.axes.clone();
    let locations = r.stored_locations.clone();
    root.child(
        scroll()
            .h(px((locations.len() as f32 * 22.0).min(108.0)))
            .w_full()
            .child(
                view()
                    .flex()
                    .flex_col()
                    .children(locations.into_iter().map(move |location| {
                        let ctrl = ctrl.clone();
                        let axes = axes.clone();
                        let label = location
                            .iter()
                            .map(|v| format!("{v:.2}"))
                            .collect::<Vec<_>>()
                            .join(" / ");
                        view()
                            .w_full()
                            .h(px(22.0))
                            .px(px(4.0))
                            .cursor_pointer()
                            .hover(|s| s.bg(rgb(L2D_BG_HOVER)))
                            .child(text(format!("● {label}")).text_xs())
                            .on_press(move || jump(&ctrl, ui, &axes, &location))
                    })),
            ),
    )
}
fn jump(c: &AppController, ui: WorkbenchSignals, axes: &[String], values: &[f32]) {
    let edit = c.begin_parameter_edit();
    for (id, v) in axes.iter().zip(values) {
        c.update_parameter_edit(edit, id, *v);
    }
    if !ui.live2d_mode.get().is_manual_pose() {
        ui.live2d_mode.set(avatar_core::Live2DTrackingMode::Manual);
    }
    ui.live2d_param_rev.update(|v| *v = v.wrapping_add(1));
}
