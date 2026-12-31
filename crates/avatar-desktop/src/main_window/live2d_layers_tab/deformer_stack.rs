//! Node-local deformer mode, strength and ordered resource stack.
use super::properties::{apply, row};
use super::*;
use avatar_core::live2d::layer_tree::DeformerBindingMode;
use avatar_pipeline::{LayerTreeEdit, LayerTreeSnapshot};

pub(super) fn panel(
    c: &AppController,
    ui: WorkbenchSignals,
    snap: &LayerTreeSnapshot,
    node: NodeId,
    status: Signal<SharedString>,
) -> View {
    let Some(n) = snap.tree.node(node) else {
        return view();
    };
    let cap = n.capabilities.deformer.clone().unwrap_or_default();
    let mode = cap.mode;
    let enabled = cap.head25d_enabled;
    let strength = cap.warp_strength;
    let mut modes = view().flex().flex_row().flex_wrap().gap(px(3.0));
    for (label, next) in [
        ("叠加父级", DeformerBindingMode::Compose),
        ("覆盖父级", DeformerBindingMode::Override),
        ("禁用", DeformerBindingMode::Disabled),
    ] {
        let ctrl = c.clone();
        modes = modes.child(l2d_pill_button(
            move || SharedString::from(label),
            move || mode == next,
            move || {
                apply(
                    &ctrl,
                    ui,
                    status,
                    LayerTreeEdit::SetDeformerCapability {
                        node,
                        mode: next,
                        head25d_enabled: enabled,
                        warp_strength: strength,
                    },
                );
            },
        ));
    }
    let toggle = c.clone();
    let edit = c.clone();
    let result = view()
        .flex()
        .flex_col()
        .w_full()
        .gap(px(5.0))
        .child(row("本节点模式", modes))
        .child(row(
            "2.5D",
            l2d_pill_button(
                move || SharedString::from(if enabled { "已启用" } else { "已关闭" }),
                move || enabled,
                move || {
                    apply(
                        &toggle,
                        ui,
                        status,
                        LayerTreeEdit::SetDeformerCapability {
                            node,
                            mode,
                            head25d_enabled: !enabled,
                            warp_strength: strength,
                        },
                    );
                },
            ),
        ))
        .child(row(
            "变形强度",
            super::properties::editable(
                format!("warp-strength-{node}-{strength}"),
                format!("{strength:.2}"),
                move |s| {
                    let Ok(v) = s.trim().parse::<f32>() else {
                        status.set("请输入 0–2 的数值".into());
                        return;
                    };
                    if !v.is_finite() || !(0.0..=2.0).contains(&v) {
                        status.set("请输入 0–2 的数值".into());
                        return;
                    }
                    apply(
                        &edit,
                        ui,
                        status,
                        LayerTreeEdit::SetDeformerCapability {
                            node,
                            mode,
                            head25d_enabled: enabled,
                            warp_strength: v,
                        },
                    );
                },
            ),
        ))
        .child(super::local_warp::panel(c, ui, snap, node, status));
    result
}

pub(super) fn shared_panel(
    c: &AppController,
    ui: WorkbenchSignals,
    snap: &LayerTreeSnapshot,
    node: NodeId,
    status: Signal<SharedString>,
) -> View {
    let Some(n) = snap.tree.node(node) else {
        return view();
    };
    let cap = n.capabilities.deformer.clone().unwrap_or_default();
    let mut result = view()
        .flex()
        .flex_col()
        .w_full()
        .gap(px(5.0))
        .child(super::warp_properties::panel(c, ui, snap, node, status));
    let order = &cap.deformer_ids;
    if !order.is_empty() {
        result = result.child(
            text("本节点绑定顺序")
                .text_xs()
                .font_weight(FontWeight::MEDIUM),
        );
        for (i, id) in order.iter().enumerate() {
            let mut line = view()
                .flex()
                .flex_row()
                .items_center()
                .gap(px(3.0))
                .child(text(id.clone()).flex_1().truncate().text_xs());
            for (label, other) in [
                ("上移", i.checked_sub(1)),
                ("下移", (i + 1 < order.len()).then_some(i + 1)),
            ] {
                if let Some(other) = other {
                    let mut next = order.clone();
                    next.swap(i, other);
                    let ctrl = c.clone();
                    line = line.child(tree_view::mini_btn(label, move || {
                        apply(
                            &ctrl,
                            ui,
                            status,
                            LayerTreeEdit::SetDeformerStack {
                                node,
                                ids: next.clone(),
                            },
                        )
                    }));
                }
            }
            let mut next = order.clone();
            next.remove(i);
            let ctrl = c.clone();
            result = result.child(line.child(tree_view::mini_btn("移除", move || {
                apply(
                    &ctrl,
                    ui,
                    status,
                    LayerTreeEdit::SetDeformerStack {
                        node,
                        ids: next.clone(),
                    },
                )
            })));
        }
    }
    result
}
