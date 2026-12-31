//! Right outliner for layer artwork.
//! The selected layer's editable capabilities live in a separate adjacent dock.

mod animation;
mod batch;
mod editor_panel;
mod editor_sections;
mod features;
mod history;
mod inspector;
mod skeleton_binding;
pub(super) use history::move_history;
mod deformer_stack;
mod local_warp;
mod warp_keyforms_ui;
pub(super) mod warp_viewport;
mod mesh_keyform;
mod mesh_points;
mod order_mask;
mod properties;
mod thumbnail;
mod topology;
mod tree_view;
mod warp_properties;
pub(super) use editor_panel::editor_panel;
pub(crate) use features::LayerFeature;
pub(crate) use editor_sections::EditorSections;
pub(super) use editor_sections::skeleton_overlay_visible;

use avatar_core::live2d::layer_tree::NodeId;
use nsh_core::prelude::*;
use std::collections::BTreeSet;

use super::{WorkbenchSignals, live2d_inspector::l2d_pill_button, widgets::*};
use crate::core::AppController;

pub(super) fn editor_visible(ui: WorkbenchSignals) -> bool {
    // The parameter inspector is a permanent part of the 2D workspace.
    !ui.is_3d()
}

pub fn layers_tab(controller: AppController, ui: WorkbenchSignals) -> impl IntoElement {
    view()
        .flex()
        .flex_col()
        .flex_1()
        .min_w(px(0.0))
        .min_h(px(0.0))
        .overflow_hidden()
        .p(px(6.0))
        .child(
            scroll().flex_1().min_h(px(0.0)).w_full().child(
                view()
                    .flex()
                    .flex_col()
                    .w_full()
                    .gap(px(2.0))
                    .child(dynamic(move || {
                        let _ = ui.live2d_revision.get();
                        let _ = ui.layer_revision.get();
                        let snap = controller.layer_tree_snapshot();
                        if snap.tree.is_empty() {
                            return vec![
                                text("未加载角色")
                                    .text_xs()
                                    .text_color(rgb(L2D_TEXT_MUTED))
                                    .into_element(),
                            ];
                        }
                        tree_view::build_tree(
                            &controller,
                            ui,
                            &snap,
                            ui.layer_selected_node,
                            ui.layer_expanded_nodes,
                        )
                    })),
            ),
        )
}
