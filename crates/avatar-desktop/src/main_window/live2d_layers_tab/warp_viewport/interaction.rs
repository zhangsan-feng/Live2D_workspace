//! Mouse gestures for a selected control point. A drag is one history transaction.
use super::super::{AppController, WorkbenchSignals};
use super::core::{ControlSelection, Frame};
use avatar_pipeline::core::LocalWarpEdit;
use std::time::{Duration, Instant};

struct Drag {
    edit: LocalWarpEdit,
    selection: ControlSelection,
    start: [f32; 2],
    initial: [f32; 2],
    inverse: [f32; 4],
    last_position: [f32; 2],
    last_update: Option<Instant>,
}

#[derive(Default)]
pub(in crate::main_window) struct DragSession {
    drag: Option<Drag>,
}

impl DragSession {
    pub fn begin(
        &mut self,
        c: &AppController,
        ui: WorkbenchSignals,
        viewport: [f32; 2],
        p: [f32; 2],
    ) -> bool {
        self.drag = None;
        let Some(frame) = Frame::read(c, ui, viewport) else {
            return false;
        };
        let Some(index) = frame.nearest(p) else {
            return false;
        };
        let Some(inverse) = frame.inverse_response(index) else {
            return true;
        };
        let selection = frame.selection(index);
        ui.warp_editor.grid.set(Some((frame.node, frame.grid)));
        ui.warp_editor.selected.set(Some(selection));
        match c.begin_local_warp_edit(
            frame.model_revision,
            frame.tree_revision,
            frame.node,
            frame.grid,
            index,
            ui.warp_editor.base_mode.get(),
        ) {
            Ok(edit) => {
                ui.warp_editor.status.set("".into());
                let initial = edit.initial();
                self.drag = Some(Drag {
                    edit,
                    selection,
                    start: p,
                    initial,
                    inverse,
                    last_position: p,
                    last_update: None,
                });
            }
            Err(err) => ui.warp_editor.status.set(err.into()),
        }
        true
    }

    pub fn dragging(&self) -> bool {
        self.drag.is_some()
    }

    pub fn move_to(&mut self, c: &AppController, ui: WorkbenchSignals, p: [f32; 2]) {
        if let Some(drag) = &mut self.drag {
            drag.last_position = p;
            if drag
                .last_update
                .is_some_and(|t| t.elapsed() < Duration::from_millis(33))
            {
                return;
            }
        }
        self.update(c, ui, p);
    }

    pub fn finish(&mut self, c: &AppController, ui: WorkbenchSignals, p: Option<[f32; 2]>) {
        if let Some(drag) = &self.drag {
            self.update(c, ui, p.unwrap_or(drag.last_position));
        }
        self.drag = None;
    }

    fn update(&mut self, c: &AppController, ui: WorkbenchSignals, p: [f32; 2]) {
        let Some(drag) = &mut self.drag else {
            return;
        };
        if !super::active(ui)
            || ui.layer_selected_node.get() != drag.selection.node
            || ui.warp_editor.grid.get().is_some_and(|(node, grid)| {
                node == drag.selection.node && grid != drag.selection.grid
            })
        {
            self.drag = None;
            return;
        }
        let dx = p[0] - drag.start[0];
        let dy = p[1] - drag.start[1];
        let [a, b, m, d] = drag.inverse;
        let delta = [a * dx + b * dy, m * dx + d * dy];
        let next =
            std::array::from_fn(|axis| (drag.initial[axis] + delta[axis]).clamp(-10000.0, 10000.0));
        match c.update_local_warp_edit(&mut drag.edit, next) {
            Ok(_) => drag.last_update = Some(Instant::now()),
            Err(err) => {
                ui.warp_editor.status.set(err.into());
                self.drag = None;
            }
        }
    }
}
