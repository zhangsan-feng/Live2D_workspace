//! Desktop selection remapping around the shared engine history commands.
use super::*;

pub(in crate::main_window) fn move_history(c: &AppController, ui: WorkbenchSignals, redo: bool) {
    let before = c.layer_tree_snapshot();
    let changed = if redo { c.redo_edit() } else { c.undo_edit() };
    if !changed {
        return;
    }
    let after = c.layer_tree_snapshot();
    if before.tree_revision == after.tree_revision {
        return;
    }
    let remap = |id: NodeId| {
        let key = &before.tree.node(id)?.key;
        after
            .tree
            .nodes
            .iter()
            .find(|n| &n.key == key)
            .map(|n| n.id)
    };
    let mut selected = ui.layer_selected_node.get();
    let selected = loop {
        if let Some(id) = remap(selected) {
            break id;
        }
        if let Some(parent) = before.tree.node(selected).and_then(|n| n.parent) {
            selected = parent;
        } else {
            break after.tree.root;
        }
    };
    ui.layer_selected_node.set(selected);
    let mut expanded: BTreeSet<_> = ui
        .layer_expanded_nodes
        .get()
        .into_iter()
        .filter_map(remap)
        .collect();
    expanded.insert(after.tree.root);
    ui.layer_expanded_nodes.set(expanded);
    ui.layer_multi_selected.set(
        ui.layer_multi_selected
            .get()
            .into_iter()
            .filter_map(remap)
            .collect(),
    );
    ui.layer_drag_node.set(None);
    ui.layer_revision.update(|r| *r = r.wrapping_add(1));
}
