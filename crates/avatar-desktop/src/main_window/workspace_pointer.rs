//! Workspace-wide cursor target. The stage owns navigation; the parent owns gaze.

use std::{cell::Cell, rc::Rc};

use nsh_core::prelude::*;

use crate::core::AppController;

#[derive(Clone, Default)]
pub(super) struct WorkspacePointer {
    workspace: Rc<Cell<Bounds<Points>>>,
    pub(super) stage: Rc<Cell<Bounds<Points>>>,
}

impl WorkspacePointer {
    pub(super) fn set_workspace(&self, bounds: Bounds<Points>) {
        self.workspace.set(bounds);
    }

    pub(super) fn workspace_size(&self) -> [f32; 2] {
        let size = self.workspace.get().size;
        [size.width.0, size.height.0]
    }

    pub(super) fn follow(&self, controller: &AppController, event: &MouseEvent) {
        let pos = [event.position.x.0, event.position.y.0];
        let workspace = self.workspace.get();
        let stage = self.stage.get();
        let origin = [stage.origin.x.0, stage.origin.y.0];
        let size = [stage.size.width.0, stage.size.height.0];

        // Camera panning is a viewport-only operation. Panel sliders and buttons
        // still provide a gaze target, even with a mouse button held down.
        if matches!(
            event.pressed_button,
            Some(MouseButton::Left | MouseButton::Middle)
        ) && inside_stage(pos, origin, size)
        {
            controller.clear_pointer_2d();
            return;
        }

        if let Some([x, y]) = normalize_workspace(
            pos,
            [workspace.size.width.0, workspace.size.height.0],
            origin,
            size,
        ) {
            controller.set_pointer_2d(x, y);
        } else {
            controller.clear_pointer_2d();
        }
    }
}

fn inside_stage(pos: [f32; 2], origin: [f32; 2], size: [f32; 2]) -> bool {
    (0..2).all(|i| size[i] > 0.0 && pos[i] >= origin[i] && pos[i] <= origin[i] + size[i])
}

/// Neutral is the actual stage center, not the center of the full window.
/// Each side is normalized to its own distance from that center to the outer
/// workspace edge, preserving continuous movement even over unequal sidebars.
fn normalize_workspace(
    pos: [f32; 2],
    workspace: [f32; 2],
    stage_origin: [f32; 2],
    stage_size: [f32; 2],
) -> Option<[f32; 2]> {
    if !pos.iter().chain(stage_origin.iter()).all(|v| v.is_finite())
        || !workspace
            .iter()
            .chain(stage_size.iter())
            .all(|v| v.is_finite() && *v > 0.0)
    {
        return None;
    }
    let center = [
        stage_origin[0] + stage_size[0] * 0.5,
        stage_origin[1] + stage_size[1] * 0.5,
    ];
    let mut result = [0.0; 2];
    for i in 0..2 {
        if center[i] <= 0.0 || center[i] >= workspace[i] {
            return None;
        }
        let delta = pos[i] - center[i];
        let extent = if delta < 0.0 {
            center[i]
        } else {
            workspace[i] - center[i]
        };
        result[i] = (delta / extent).clamp(-1.0, 1.0);
    }
    Some(result)
}
