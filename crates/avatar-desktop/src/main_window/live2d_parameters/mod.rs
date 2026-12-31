//! Selected-node parameter inspector with draggable sliders.

mod authoring;
mod slider;

use avatar_core::Live2DTrackingMode;
use nsh_core::prelude::*;

use super::{WorkbenchSignals, widgets::*};
use crate::core::AppController;

pub(super) fn params_tab(controller: AppController, ui: WorkbenchSignals) -> impl IntoElement {
    let reset = controller.clone();
    view()
        .flex()
        .flex_col()
        .w_full()
        .gap(px(3.0))
        .child(view().flex().flex_row().gap(px(4.0)).child(action_button(
            "重置关联参数",
            move || {
                let snap = reset.layer_tree_snapshot();
                let ids = snap.tree.related_parameters(ui.layer_selected_node.get());
                if ids.is_empty() {
                    return;
                }
                enter_manual(&reset, ui);
                let edit = reset.begin_parameter_edit();
                for id in ids {
                    if let Some(p) = snap.tree.parameter_spec(&id) {
                        reset.update_parameter_edit(edit, &id, p.default);
                    }
                }
                ui.live2d_param_rev.update(|v| *v = v.wrapping_add(1));
            },
        )))
        .child(authoring::panel(controller, ui))
}

pub(super) fn enter_manual(controller: &AppController, ui: WorkbenchSignals) {
    if !ui.live2d_mode.get().is_manual_pose() {
        controller.set_live2d_tracking_mode(Live2DTrackingMode::Manual);
        ui.live2d_mode.set(Live2DTrackingMode::Manual);
    }
}
