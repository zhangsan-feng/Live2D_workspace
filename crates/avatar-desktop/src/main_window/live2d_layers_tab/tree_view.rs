//! Layer-only hierarchy with source previews and selected-node editing.
use std::collections::{BTreeSet, HashMap};

use avatar_core::live2d::layer_tree::{LayerTree2D, NodeId};
use avatar_pipeline::{LayerTreeEdit, LayerTreeSnapshot, live2d_data::Live2DTextureInfo};
use nsh_core::prelude::*;

use super::super::{WorkbenchSignals, widgets::*};
use crate::core::AppController;

pub(super) fn build_tree(
    controller: &AppController,
    ui: WorkbenchSignals,
    snap: &LayerTreeSnapshot,
    selected: Signal<NodeId>,
    expanded: Signal<BTreeSet<NodeId>>,
) -> Vec<AnyElement> {
    if snap.tree.is_empty() {
        return Vec::new();
    }
    let exp = expanded.get();
    let sel = selected.get();
    let mut rows = vec![super::batch::toolbar(controller, ui).into_element()];
    let textures: HashMap<_, _> = controller
        .live2d_textures()
        .into_iter()
        .map(|t| (t.part_id.clone(), t))
        .collect();
    push_subtree(
        controller,
        ui,
        &snap.tree,
        &textures,
        snap.tree.root,
        0,
        sel,
        &exp,
        selected,
        expanded,
        &mut rows,
    );
    rows
}

#[allow(clippy::too_many_arguments)]
fn push_subtree(
    controller: &AppController,
    ui: WorkbenchSignals,
    tree: &LayerTree2D,
    textures: &HashMap<String, Live2DTextureInfo>,
    nid: NodeId,
    depth: usize,
    sel: NodeId,
    exp: &BTreeSet<NodeId>,
    selected: Signal<NodeId>,
    expanded: Signal<BTreeSet<NodeId>>,
    out: &mut Vec<AnyElement>,
) {
    let Some(node) = tree.node(nid) else {
        return;
    };
    if node.archived && !ui.layer_show_archive.get() {
        return;
    }
    let is_open = exp.contains(&nid);
    let is_selected = sel == nid;

    let expandable = !node.children.is_empty();
    let tex = node.part_id().and_then(|id| textures.get(id));
    let title = if node.archived {
        format!("{}（已移除）", node.name)
    } else {
        node.name.clone()
    };
    let indent = (depth.min(6) as f32) * 9.0;
    let vis_now = node.visible;
    let vis_ctrl = controller.clone();
    let drop_ctrl = controller.clone();
    let group = node.is_group();

    let mut row = view()
        .flex()
        .flex_row()
        .w_full()
        .pl(px(8.0 + indent))
        .pr(px(8.0))
        .py(px(3.0))
        .items_center()
        .justify_between()
        .gap(px(4.0))
        .on_mouse_move(move |e: &MouseEvent| {
            if e.pressed_button != Some(MouseButton::Left) {
                ui.layer_drag_node.set(None);
            }
        })
        .on_mouse_up(move |e: &MouseEvent| {
            let Some(source) = ui.layer_drag_node.get() else {
                return;
            };
            ui.layer_drag_node.set(None);
            if source == nid {
                return;
            }
            let edit = if group && e.position.y.0 > 7.0 && e.position.y.0 < 24.0 {
                LayerTreeEdit::ReparentNode {
                    node: source,
                    new_parent: nid,
                }
            } else {
                LayerTreeEdit::MoveRelative {
                    node: source,
                    target: nid,
                    after: e.position.y.0 >= 14.0,
                }
            };
            match drop_ctrl.edit_layer_tree(edit) {
                Ok(_) => {
                    selected.set(source);
                    expanded.update(|s| {
                        s.insert(nid);
                    });
                    ui.layer_revision.update(|r| *r = r.wrapping_add(1));
                    ui.bone_revision.update(|r| *r = r.wrapping_add(1));
                }
                Err(e) => ui.skeleton_ui.status.set(e.into()),
            }
        })
        .rounded(px(7.0))
        .bg(rgb(if is_selected {
            L2D_BG_HOVER
        } else {
            L2D_BG_CARD
        }))
        .border(px(1.0))
        .border_color(rgb(if is_selected {
            L2D_ACCENT_TEXT
        } else {
            L2D_BORDER_SOFT
        }))
        .child(
            view()
                .flex_none()
                .w(px(16.0))
                .cursor_pointer()
                .on_press(move || {
                    if expandable {
                        expanded.update(|set| {
                            if !set.remove(&nid) {
                                set.insert(nid);
                            }
                        });
                    }
                })
                .child(
                    text(if expandable {
                        if is_open { "▾" } else { "▸" }
                    } else {
                        "•"
                    })
                    .text_xs(),
                ),
        )
        .child(
            view()
                .flex()
                .flex_row()
                .flex_1()
                .min_w(px(0.0))
                .items_center()
                .gap(px(5.0))
                .cursor_pointer()
                .on_press(move || {
                    ui.layer_selected_node.set(nid);
                    if expandable {
                        expanded.update(|set| {
                            set.insert(nid);
                        });
                    }
                })
                .child(super::thumbnail::preview(tex, node.is_group()))
                .child(
                    text(SharedString::from(title))
                        .flex_1()
                        .truncate()
                        .text_xs()
                        .text_color(rgb(if vis_now {
                            L2D_TEXT_PRIMARY
                        } else {
                            L2D_TEXT_MUTED
                        })),
                ),
        );
    if nid != tree.root && !node.archived {
        row = row.child(
            view()
                .px(px(3.0))
                .cursor(Cursor::Grab)
                .on_press_down(move |_: &PressEvent| ui.layer_drag_node.set(Some(nid)))
                .child(text("⠿").text_xs().text_color(rgb(L2D_TEXT_MUTED))),
        );
    }
    if ui.layer_multi_mode.get() {
        let checked = ui.layer_multi_selected.get().contains(&nid);
        row = row.child(mini_btn(if checked { "☑" } else { "☐" }, move || {
            ui.layer_multi_selected.update(|set| {
                if !set.remove(&nid) {
                    set.insert(nid);
                }
            })
        }));
    }
    row = row.child(
        view()
            .px(px(6.0))
            .py(px(2.0))
            .rounded(px(5.0))
            .bg(rgb(L2D_BG_CONTROL))
            .cursor_pointer()
            .on_press(move || {
                let _ = vis_ctrl.edit_layer_tree(LayerTreeEdit::ToggleVisible { node: nid });
                ui.layer_revision.update(|n| *n = n.wrapping_add(1));
            })
            .child(
                text(SharedString::from(if vis_now { "显" } else { "隐" }))
                    .text_xs()
                    .text_color(rgb(if vis_now {
                        L2D_ACCENT_TEXT
                    } else {
                        L2D_TEXT_MUTED
                    })),
            ),
    );

    out.push(row.into_element());

    if is_open {
        for &cid in &node.children {
            push_subtree(
                controller,
                ui,
                tree,
                textures,
                cid,
                depth + 1,
                sel,
                exp,
                selected,
                expanded,
                out,
            );
        }
    }
}

pub(super) fn mini_btn(label: impl Into<SharedString>, on_click: impl Fn() + 'static) -> View {
    let label: SharedString = label.into();
    view()
        .px(px(6.0))
        .py(px(2.0))
        .rounded(px(5.0))
        .bg(rgb(L2D_BG_CONTROL))
        .border(px(1.0))
        .border_color(rgb(L2D_BORDER))
        .cursor_pointer()
        .hover(|s| s.bg(rgb(L2D_BG_HOVER)))
        .on_press(move || on_click())
        .child(text(label).text_xs().text_color(rgb(L2D_TEXT_PRIMARY)))
}
