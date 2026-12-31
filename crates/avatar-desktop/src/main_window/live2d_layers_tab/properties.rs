//! Compact field-based inspector for authored layer properties.
//! Only fields with runtime-backed editing commands are exposed as editable.
use super::*;

use avatar_pipeline::{LayerTreeEdit, LayerTreeSnapshot};
use nsh_core::element::input;

pub(super) fn row(label: &'static str, field: impl IntoElement) -> View {
    view()
        .flex()
        .flex_row()
        .items_center()
        .gap(px(6.0))
        .w_full()
        .min_h(px(22.0))
        .child(
            text(label)
                .w(px(78.0))
                .text_xs()
                .text_color(rgb(L2D_TEXT_SECONDARY)),
        )
        .child(
            view()
                .flex()
                .flex_row()
                .flex_1()
                .min_w(px(0.0))
                .items_center()
                .gap(px(3.0))
                .child(field),
        )
}
pub(super) fn value(value: String) -> View {
    view()
        .flex_1()
        .min_w(px(0.0))
        .h(px(21.0))
        .px(px(5.0))
        .items_center()
        .bg(rgb(L2D_BG_CONTROL))
        .rounded(px(3.0))
        .border(px(1.0))
        .border_color(rgb(L2D_BORDER_SOFT))
        .child(
            text(SharedString::from(value))
                .text_xs()
                .truncate()
                .text_color(rgb(L2D_TEXT_PRIMARY)),
        )
}
pub(super) fn editable(key: String, initial: String, commit: impl Fn(&str) + 'static) -> impl IntoElement {
    input()
        .key(key)
        .default_value(initial)
        .flex_1()
        .min_w(px(0.0))
        .h(px(22.0))
        .px(px(5.0))
        .rounded(px(3.0))
        .border(px(1.0))
        .border_color(rgb(L2D_BORDER))
        .bg(rgb(L2D_BG_CONTROL))
        .text_xs()
        .text_color(rgb(L2D_TEXT_PRIMARY))
        .select_text_on_focus(true)
        .on_submit(commit)
}
pub(super) fn apply(
    c: &AppController,
    ui: WorkbenchSignals,
    status: Signal<SharedString>,
    edit: LayerTreeEdit,
) {
    match c.edit_layer_tree(edit) {
        Ok(_) => {
            status.set("".into());
            ui.layer_revision.update(|v| *v = v.wrapping_add(1));
        }
        Err(e) => status.set(e.into()),
    }
}

pub(super) fn panel(
    c: &AppController,
    ui: WorkbenchSignals,
    snap: &LayerTreeSnapshot,
    node: NodeId,
    status: Signal<SharedString>,
) -> View {
    let n = &snap.tree.nodes[node];
    let rename = c.clone();
    let opacity = c.clone();
    let visible = c.clone();
    let is_visible = n.visible;
    let form = view()
        .flex()
        .flex_col()
        .w_full()
        .gap(px(1.0))
        .child(row(
            "名称",
            editable(
                format!("name-{node}-{}", n.name),
                n.name.clone(),
                move |name| {
                    apply(
                        &rename,
                        ui,
                        status,
                        LayerTreeEdit::RenameNode {
                            node,
                            name: name.to_owned(),
                        },
                    );
                },
            ),
        ))
        .child(row("Runtime ID", value(n.key.clone())))
        .child(parent_field(c, ui, snap, node, status))
        .child(row(
            "不透明度 %",
            editable(
                format!("opacity-{node}-{}", n.opacity),
                format!("{:.0}", n.opacity * 100.0),
                move |s| {
                    if let Ok(v) = s.trim().trim_end_matches('%').parse::<f32>() {
                        apply(
                            &opacity,
                            ui,
                            status,
                            LayerTreeEdit::SetOpacity {
                                node,
                                opacity: v / 100.0,
                            },
                        );
                    } else {
                        status.set("请输入 0–100 的数值".into());
                    }
                },
            ),
        ))
        .child(color_field(c, ui, node, status, n.color, false))
        .child(color_field(c, ui, node, status, n.color, true))
        .child(row(
            "启用",
            tree_view::mini_btn(
                if is_visible {
                    "☑ 可见"
                } else {
                    "☐ 隐藏"
                },
                move || {
                    apply(&visible, ui, status, LayerTreeEdit::ToggleVisible { node });
                },
            ),
        ));
    form
}

fn parent_field(
    c: &AppController,
    ui: WorkbenchSignals,
    snap: &LayerTreeSnapshot,
    node: NodeId,
    status: Signal<SharedString>,
) -> View {
    let Some(parent) = snap.tree.nodes[node].parent else {
        return row("所属部件", value("根节点".into()));
    };
    let open = signal(false);
    let current = snap
        .tree
        .node(parent)
        .map(|n| n.name.clone())
        .unwrap_or_default();
    let choices: Vec<_> = snap
        .tree
        .nodes
        .iter()
        .filter(|n| n.is_group() && !snap.tree.is_ancestor(node, n.id))
        .map(|n| (n.id, n.name.clone()))
        .collect();
    let ctrl = c.clone();
    view()
        .flex()
        .flex_col()
        .gap(px(3.0))
        .child(row(
            "所属部件",
            view()
                .flex()
                .flex_row()
                .items_center()
                .flex_1()
                .min_w(px(0.0))
                .cursor_pointer()
                .on_press(move || open.update(|v| *v = !*v))
                .child(value(current))
                .child(text("▾").text_xs()),
        ))
        .child(when(
            move || open.get(),
            move || {
                let ctrl = ctrl.clone();
                scroll().h(px(130.0)).w_full().child(
                    view().flex().flex_col().gap(px(2.0)).children(
                        choices.clone().into_iter().map(move |(id, name)| {
                            let ctrl = ctrl.clone();
                            view()
                                .w_full()
                                .px(px(6.0))
                                .py(px(3.0))
                                .cursor_pointer()
                                .rounded(px(3.0))
                                .hover(|s| s.bg(rgb(L2D_BG_HOVER)))
                                .on_press(move || {
                                    apply(
                                        &ctrl,
                                        ui,
                                        status,
                                        LayerTreeEdit::ReparentNode {
                                            node,
                                            new_parent: id,
                                        },
                                    );
                                    ui.layer_expanded_nodes.update(|v| {
                                        v.insert(id);
                                    });
                                    open.set(false);
                                })
                                .child(text(name).text_xs())
                        }),
                    ),
                )
            },
        ))
}

fn color_field(
    c: &AppController,
    ui: WorkbenchSignals,
    node: NodeId,
    status: Signal<SharedString>,
    color: avatar_core::live2d::layer_tree::appearance::LayerColor,
    screen: bool,
) -> View {
    let channels = if screen { color.screen } else { color.multiply };
    let packed = channels.into_iter().fold(0u32, |out, v| {
        (out << 8) | ((v.clamp(0.0, 1.0) * 255.0).round() as u32)
    });
    let ctrl = c.clone();
    let reset = c.clone();
    row(
        if screen { "滤色" } else { "正片叠底色" },
        view()
            .flex()
            .flex_row()
            .items_center()
            .flex_1()
            .gap(px(3.0))
            .child(
                view()
                    .w(px(17.0))
                    .h(px(17.0))
                    .rounded(px(3.0))
                    .border(px(1.0))
                    .border_color(rgb(L2D_BORDER))
                    .bg(rgb(packed)),
            )
            .child(editable(
                format!("color-{node}-{screen}-{packed}"),
                format!("#{packed:06X}"),
                move |s| {
                    let raw = s.trim().trim_start_matches('#');
                    if raw.len() != 6 {
                        status.set("请输入六位 RGB 十六进制颜色".into());
                        return;
                    }
                    let Ok(hex) = u32::from_str_radix(raw, 16) else {
                        status.set("无效颜色".into());
                        return;
                    };
                    let v = [
                        ((hex >> 16) & 255) as f32 / 255.0,
                        ((hex >> 8) & 255) as f32 / 255.0,
                        (hex & 255) as f32 / 255.0,
                    ];
                    let snap = ctrl.layer_tree_snapshot();
                    let Some(n) = snap.tree.node(node) else {
                        return;
                    };
                    let mut next = n.color;
                    if screen {
                        next.screen = v;
                    } else {
                        next.multiply = v;
                    }
                    apply(
                        &ctrl,
                        ui,
                        status,
                        LayerTreeEdit::SetColor { node, color: next },
                    );
                },
            ))
            .child(tree_view::mini_btn("↺", move || {
                let snap = reset.layer_tree_snapshot();
                let Some(n) = snap.tree.node(node) else {
                    return;
                };
                let mut next = n.color;
                if screen {
                    next.screen = [0.0; 3];
                } else {
                    next.multiply = [1.0; 3];
                }
                apply(
                    &reset,
                    ui,
                    status,
                    LayerTreeEdit::SetColor { node, color: next },
                );
            })),
    )
}
