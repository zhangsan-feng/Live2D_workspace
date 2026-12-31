//! Compact lattice editor for a generic group or artwork warp.
use super::properties::{apply, row};
use super::*;
use avatar_core::live2d::layer_tree::local_warp::LocalWarp;
use avatar_pipeline::{LayerTreeEdit, LayerTreeSnapshot};

pub(super) fn panel(
    c: &AppController,
    ui: WorkbenchSignals,
    snap: &LayerTreeSnapshot,
    node: NodeId,
    status: Signal<SharedString>,
) -> View {
    let Some(warp) = snap.tree.nodes[node].capabilities.local_warp.clone() else {
        let c = c.clone();
        return view().child(tree_view::mini_btn("＋ 新建局部 Warp", move || {
            apply(
                &c,
                ui,
                status,
                LayerTreeEdit::SetLocalWarp {
                    node,
                    warp: Some(LocalWarp::default()),
                },
            )
        }));
    };
    let selected = signal(0usize);
    let enabled = warp.enabled;
    let mut toggled = warp.clone();
    toggled.enabled = !enabled;
    let ctrl = c.clone();
    let reset = c.clone();
    let remove = c.clone();
    let mut panel = view()
        .flex()
        .flex_col()
        .gap(px(4.0))
        .child(row(
            "局部 Warp",
            tree_view::mini_btn(
                if enabled {
                    "开启 · 点击关闭"
                } else {
                    "关闭 · 点击开启"
                },
                move || {
                    apply(
                        &ctrl,
                        ui,
                        status,
                        LayerTreeEdit::SetLocalWarp {
                            node,
                            warp: Some(toggled.clone()),
                        },
                    )
                },
            ),
        ))
        .child(
            view()
                .flex()
                .flex_row()
                .gap(px(4.0))
                .child(tree_view::mini_btn("重置", move || {
                    apply(
                        &reset,
                        ui,
                        status,
                        LayerTreeEdit::SetLocalWarp {
                            node,
                            warp: Some(LocalWarp::default()),
                        },
                    )
                }))
                .child(tree_view::mini_btn("删除", move || {
                    apply(
                        &remove,
                        ui,
                        status,
                        LayerTreeEdit::SetLocalWarp { node, warp: None },
                    )
                })),
        );
    let [cols, rows] = warp.size;
    for j in 0..rows {
        let mut line = view().flex().flex_row().gap(px(4.0));
        for i in 0..cols {
            let idx = j * cols + i;
            line = line.child(l2d_pill_button(
                move || SharedString::from(format!("{}", idx + 1)),
                move || selected.get() == idx,
                move || selected.set(idx),
            ));
        }
        panel = panel.child(line);
    }
    let ctrl = c.clone();
    panel.child(dynamic(move || {
        let i = selected.get().min(warp.offsets.len() - 1);
        let mut form = view().flex().flex_col().gap(px(3.0));
        for (axis, label) in [(0, "X 偏移 px"), (1, "Y 偏移 px")] {
            let c = ctrl.clone();
            let w = warp.clone();
            form = form.child(row(
                label,
                super::properties::editable(
                    format!("warp-{node}-{i}-{axis}-{}", w.offsets[i][axis]),
                    w.offsets[i][axis].to_string(),
                    move |s| {
                        let Ok(v) = s.parse::<f32>() else {
                            status.set("请输入有效偏移".into());
                            return;
                        };
                        let mut next = w.clone();
                        next.offsets[i][axis] = v;
                        apply(
                            &c,
                            ui,
                            status,
                            LayerTreeEdit::SetLocalWarp {
                                node,
                                warp: Some(next),
                            },
                        );
                    },
                ),
            ));
        }
        vec![form.into_element()]
    }))
}
