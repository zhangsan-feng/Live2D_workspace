//! Selected-node parameter inspector with draggable sliders.

mod authoring;
mod markers;
mod slider;

use avatar_core::Live2DTrackingMode;
use nsh_core::prelude::*;

use super::{WorkbenchSignals, widgets::*};
use crate::core::AppController;

pub(super) fn params_tab(controller: AppController, ui: WorkbenchSignals) -> impl IntoElement {
    authoring::panel(controller, ui)
}

pub(super) fn enter_manual(controller: &AppController, ui: WorkbenchSignals) {
    if !ui.live2d_mode.get().is_manual_pose() {
        controller.set_live2d_tracking_mode(Live2DTrackingMode::Manual);
        ui.live2d_mode.set(Live2DTrackingMode::Manual);
    }
}
