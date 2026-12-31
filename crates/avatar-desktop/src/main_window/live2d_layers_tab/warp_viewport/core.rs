//! Model-space lattice projection and shared control-selection state.
use super::super::{AppController, NodeId, WorkbenchSignals};
use avatar_core::live2d::layer_tree::{DeformerBindingMode, local_warp::LocalWarp};
use avatar_pipeline::core::WarpViewportFrame;
use nsh_core::prelude::*;
use std::sync::Arc;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct ControlSelection {
    pub model_revision: u64,
    pub node: NodeId,
    pub grid: u32,
    pub index: usize,
}

#[derive(Clone, Copy)]
pub(crate) struct WarpEditorSignals {
    pub enabled: Signal<bool>,
    pub grid: Signal<Option<(NodeId, u32)>>,
    pub base_mode: Signal<bool>,
    pub posed: Signal<Option<Arc<WarpViewportFrame>>>,
    pub selected: Signal<Option<ControlSelection>>,
    pub status: Signal<SharedString>,
}

impl WarpEditorSignals {
    pub fn new() -> Self {
        Self {
            enabled: signal(false),
            grid: signal(None),
            base_mode: signal(false),
            posed: signal(None),
            selected: signal(None),
            status: signal("".into()),
        }
    }

    pub fn reset(self) {
        self.enabled.set(false);
        self.grid.set(None);
        self.base_mode.set(false);
        self.posed.set(None);
        self.selected.set(None);
        self.status.set("".into());
    }
}

#[derive(Clone, Copy)]
pub(super) struct Projection {
    pub scale: f32,
    origin: [f32; 2],
}

impl Projection {
    fn new(canvas: [f32; 2], viewport: [f32; 2], zoom: f32, pan: [f32; 2]) -> Option<Self> {
        if !canvas
            .iter()
            .chain(&viewport)
            .all(|v| v.is_finite() && *v > 0.0)
            || !zoom.is_finite()
            || zoom <= 0.0
            || !pan.iter().all(|v| v.is_finite())
        {
            return None;
        }
        let scale = (viewport[0] / canvas[0]).min(viewport[1] / canvas[1]) * zoom;
        Some(Self {
            scale,
            origin: [
                (viewport[0] - canvas[0] * scale + pan[0] * viewport[0]) * 0.5,
                (viewport[1] - canvas[1] * scale - pan[1] * viewport[1]) * 0.5,
            ],
        })
    }

    fn screen(self, p: [f32; 2]) -> [f32; 2] {
        [
            self.origin[0] + p[0] * self.scale,
            self.origin[1] + p[1] * self.scale,
        ]
    }
}

pub(super) struct Frame {
    pub model_revision: u64,
    pub tree_revision: u64,
    pub node: NodeId,
    pub grid: u32,
    pub warp: LocalWarp,
    pub projection: Projection,
    posed: Arc<WarpViewportFrame>,
}

impl Frame {
    pub fn read(c: &AppController, ui: WorkbenchSignals, viewport: [f32; 2]) -> Option<Self> {
        if !super::active(ui) {
            return None;
        }
        let _ = ui.layer_revision.get();
        let snap = c.layer_tree_snapshot();
        let posed = ui.warp_editor.posed.get()?;
        if snap.model_revision != posed.model_revision || snap.tree_revision != posed.tree_revision
        {
            return None;
        }
        let node = ui.layer_selected_node.get();
        let n = snap.tree.node(node)?;
        if n.archived
            || n.capabilities
                .deformer
                .as_ref()
                .is_some_and(|d| d.mode == DeformerBindingMode::Disabled || !d.head25d_enabled)
        {
            return None;
        }
        let selected = n.capabilities.local_warps.selected(
            ui.warp_editor
                .grid
                .get()
                .filter(|(id, _)| *id == node)
                .map(|(_, grid)| grid),
        )?;
        let grid = selected.id;
        let warp = selected.warp.clone();
        if !warp.enabled
            || !warp.valid()
            || posed.node != node
            || posed.grid != grid
            || posed.controls.len() != warp.offsets.len()
        {
            return None;
        }
        Some(Self {
            model_revision: snap.model_revision,
            tree_revision: snap.tree_revision,
            node,
            grid,
            warp,
            projection: Projection::new(posed.canvas, viewport, posed.zoom, posed.pan)?,
            posed,
        })
    }

    pub fn screen_point(&self, i: usize) -> [f32; 2] {
        self.projection.screen(self.posed.controls[i].position)
    }

    /// Approximate on-screen cell spacing; control visuals and hit tests
    /// shrink with dense lattices or a zoomed-out view.
    pub fn cell_spacing(&self) -> f32 {
        let [cols, rows] = self.warp.size;
        let distance = |a, b| {
            let a = self.screen_point(a);
            let b = self.screen_point(b);
            (a[0] - b[0]).hypot(a[1] - b[1])
        };
        let mut total = 0.0;
        let mut count = 0;
        for j in 0..rows {
            for i in 0..cols {
                let index = j * cols + i;
                if i + 1 < cols {
                    total += distance(index, index + 1);
                    count += 1;
                }
                if j + 1 < rows {
                    total += distance(index, index + cols);
                    count += 1;
                }
            }
        }
        total / count.max(1) as f32
    }

    /// Inverse of the rendered control's offset response, including current zoom.
    pub fn inverse_response(&self, index: usize) -> Option<[f32; 4]> {
        let [a, b, c, d] = self.posed.controls[index].response;
        let det = a * d - b * c;
        if !det.is_finite() || det.abs() < 1e-6 {
            return None;
        }
        Some([d, -b, -c, a].map(|v| v / (det * self.projection.scale)))
    }

    pub fn nearest(&self, p: [f32; 2]) -> Option<usize> {
        let hit_radius = (self.cell_spacing() * 0.48).clamp(3.0, 8.0);
        (0..self.warp.offsets.len())
            .map(|i| {
                let q = self.screen_point(i);
                (i, (q[0] - p[0]).hypot(q[1] - p[1]))
            })
            .filter(|(_, distance)| *distance <= hit_radius)
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(i, _)| i)
    }

    pub fn selection(&self, index: usize) -> ControlSelection {
        ControlSelection {
            model_revision: self.model_revision,
            node: self.node,
            grid: self.grid,
            index,
        }
    }
}
