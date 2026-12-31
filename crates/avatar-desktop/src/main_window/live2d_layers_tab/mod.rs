//! Right outliner for layer artwork, shared skeleton and motion library.
//! The selected layer's editable capabilities live in a separate adjacent dock.

mod animation;
mod batch;
mod editor_panel;
mod features;
mod history;
mod inspector;
mod skeleton_binding;
pub(super) use history::move_history;
mod deformer_stack;
mod local_warp;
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

use avatar_core::live2d::layer_tree::NodeId;
use nsh_core::prelude::*;
use std::collections::BTreeSet;

use super::{WorkbenchSignals, live2d_inspector::l2d_pill_button, widgets::*};
use crate::core::AppController;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum LayerSubTab {
    #[default]
    Tree,
    Bones,
    Motion,
}

pub(super) fn editor_visible(ui: WorkbenchSignals) -> bool {
    // The parameter inspector is a permanent part of the 2D workspace.
    !ui.is_3d()
}

pub fn layers_tab(controller: AppController, ui: WorkbenchSignals) -> impl IntoElement {
    let tree_ctrl = controller.clone();
    let bone_ctrl = controller.clone();
    let motion_ctrl = controller;
    let tabs = view()
        .flex()
        .flex_row()
        .flex_none()
        .w_full()
        .gap(px(4.0))
        .children(
            [
                (LayerSubTab::Tree, "图层"),
                (LayerSubTab::Bones, "骨骼"),
                (LayerSubTab::Motion, "动作"),
            ]
            .into_iter()
            .map(move |(tab, label)| {
                l2d_pill_button(
                    move || SharedString::from(label),
                    move || ui.layer_tab.get() == tab,
                    move || ui.layer_tab.set(tab),
                )
                .flex_1()
                .min_w(px(0.0))
            }),
        );
    view()
        .flex()
        .flex_col()
        .flex_1()
        .min_w(px(0.0))
        .min_h(px(0.0))
        .overflow_hidden()
        .p(px(6.0))
        .gap(px(6.0))
        .child(tabs)
        .child(
            scroll().flex_1().min_h(px(0.0)).w_full().child(
                view()
                    .flex()
                    .flex_col()
                    .w_full()
                    .gap(px(4.0))
                    .child(when(
                        move || ui.layer_tab.get() == LayerSubTab::Tree,
                        move || {
                            let c = tree_ctrl.clone();
                            view()
                                .flex()
                                .flex_col()
                                .w_full()
                                .gap(px(2.0))
                                .child(dynamic(move || {
                                    let _ = ui.live2d_revision.get();
                                    let _ = ui.layer_revision.get();
                                    let snap = c.layer_tree_snapshot();
                                    if snap.tree.is_empty() {
                                        return vec![
                                            text("未加载角色")
                                                .text_xs()
                                                .text_color(rgb(L2D_TEXT_MUTED))
                                                .into_element(),
                                        ];
                                    }
                                    tree_view::build_tree(
                                        &c,
                                        ui,
                                        &snap,
                                        ui.layer_selected_node,
                                        ui.layer_expanded_nodes,
                                    )
                                }))
                        },
                    ))
                    .child(when(
                        move || ui.layer_tab.get() == LayerSubTab::Bones,
                        move || super::live2d_bones::tab(bone_ctrl.clone(), ui),
                    ))
                    .child(when(
                        move || ui.layer_tab.get() == LayerSubTab::Motion,
                        move || super::live2d_inspector_tabs::motion_tab(motion_ctrl.clone(), ui),
                    )),
            ),
        )
}
