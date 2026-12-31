//! Explicit batch selection; group inheritance prevents duplicate subtree edits.
use super::*;
use avatar_pipeline::LayerTreeEdit;
pub(super) fn toolbar(c: &AppController, ui: WorkbenchSignals) -> View {
    let mut out = view()
        .flex()
        .flex_col()
        .gap(px(3.0))
        .child(tree_view::mini_btn(
            if ui.layer_multi_mode.get() {
                "结束多选"
            } else {
                "多选"
            },
            move || {
                ui.layer_multi_mode.update(|v| *v = !*v);
                ui.layer_multi_selected.set(BTreeSet::new());
            },
        ));
    out = out.child(tree_view::mini_btn(
        if ui.layer_show_archive.get() {
            "隐藏已移除节点"
        } else {
            "显示已移除节点"
        },
        move || ui.layer_show_archive.update(|v| *v = !*v),
    ));
    if !ui.layer_multi_mode.get() {
        return out;
    }
    let status = signal(SharedString::from(""));
    let mut actions = view().flex().flex_row().flex_wrap().gap(px(3.0));
    for (label, kind) in [
        ("显示", 0),
        ("隐藏", 1),
        ("前移", 2),
        ("后移", 3),
        ("移到所选组", 4),
    ] {
        let ctrl = c.clone();
        actions = actions.child(tree_view::mini_btn(label, move || {
            let snap = ctrl.layer_tree_snapshot();
            let selection = ui.layer_multi_selected.get();
            let roots: Vec<_> = selection
                .iter()
                .copied()
                .filter(|&id| {
                    snap.tree.node(id).is_some()
                        && !selection
                            .iter()
                            .any(|&p| p != id && snap.tree.is_ancestor(p, id))
                })
                .collect();
            let target = ui.layer_selected_node.get();
            if kind == 4
                && (!snap.tree.node(target).is_some_and(|n| n.is_group())
                    || roots
                        .iter()
                        .any(|&id| snap.tree.is_ancestor(id, target) || id == snap.tree.root))
            {
                status.set("请选择不在移动范围内的目标组".into());
                return;
            }
            let edits = roots
                .into_iter()
                .map(|node| match kind {
                    0 | 1 => LayerTreeEdit::SetVisible {
                        node,
                        visible: kind == 0,
                    },
                    2 | 3 => LayerTreeEdit::ShiftDrawOrder {
                        node,
                        delta: if kind == 2 { 20.0 } else { -20.0 },
                    },
                    _ => LayerTreeEdit::ReparentNode {
                        node,
                        new_parent: target,
                    },
                })
                .collect();
            if let Err(e) = ctrl.edit_layer_tree_batch(edits) {
                status.set(e.into());
            }
            ui.layer_revision.update(|r| *r = r.wrapping_add(1));
            ui.bone_revision.update(|r| *r = r.wrapping_add(1));
        }));
    }
    out = out
        .child(text(move || format!("已选 {} 项", ui.layer_multi_selected.get().len())).text_xs())
        .child(actions);
    out.child(text(move || status.get()).text_xs())
}
