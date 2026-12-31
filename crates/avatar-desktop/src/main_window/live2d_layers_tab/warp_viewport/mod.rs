//! Viewport-local editing of a selected layer's authored Warp lattice.
mod core;
mod interaction;
mod ui;

pub(crate) use core::WarpEditorSignals;
pub(in crate::main_window) use interaction::DragSession;
pub(in crate::main_window) use ui::overlay;

use super::{LayerFeature, WorkbenchSignals};

pub(in crate::main_window) fn active(ui: WorkbenchSignals) -> bool {
    !ui.is_3d()
        && ui.warp_editor.enabled.get()
        && ui
            .layer_open_features
            .get()
            .contains(&LayerFeature::Deformer)
        && !ui.live2d_loading.get()
        && !ui.live2d_uploading.get()
        && !super::skeleton_overlay_visible(ui)
}
