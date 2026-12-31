//! Reactive sizing and splitter state for the 2D right dock layout.
//! Mirrors `workspace_3d/core.rs` resize semantics so 2D and 3D docks behave consistently.

use nsh_core::prelude::*;

pub const L2D_DOCK_GAP: f32 = 4.0;
pub const L2D_SPLITTER_THICKNESS: f32 = 6.0;
pub const DEFAULT_RIGHT_DOCK_WIDTH: f32 = 344.0;
const DEFAULT_LIBRARY_FRACTION: f32 = 0.5;

const MIN_RIGHT_DOCK_WIDTH: f32 = 260.0;
const MIN_VIEWPORT_WIDTH: f32 = 360.0;
const MIN_LIBRARY_HEIGHT: f32 = 116.0;
const MIN_PROPERTIES_HEIGHT: f32 = 200.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Live2DResizeSplitter {
    RightDock,
    Library,
    Timeline,
}

#[derive(Clone, Copy)]
pub struct Live2DDockSignals {
    pub right_dock_width: Signal<f32>,
    workspace_width: Signal<f32>,
    pub library_height: Signal<f32>,
    pub timeline_height: Signal<f32>,
    library_fraction: Signal<f32>,
    pub library_expanded: Signal<bool>,
    pub active_resize: Signal<Option<Live2DResizeSplitter>>,
}

impl Live2DDockSignals {
    pub fn new() -> Self {
        Self {
            right_dock_width: signal(DEFAULT_RIGHT_DOCK_WIDTH),
            workspace_width: signal(0.0),
            library_height: signal(0.0),
            timeline_height: signal(165.0),
            library_fraction: signal(DEFAULT_LIBRARY_FRACTION),
            library_expanded: signal(true),
            active_resize: signal(None),
        }
    }

    pub fn start_resize(self, splitter: Live2DResizeSplitter) {
        self.active_resize.set(Some(splitter));
    }

    pub fn end_resize(self) {
        if self.active_resize.get().is_some() {
            self.active_resize.set(None);
        }
    }

    pub fn apply_resize(self, pos: [f32; 2], workspace: [f32; 2]) {
        let Some(splitter) = self.active_resize.get() else {
            return;
        };
        if !pos[0].is_finite() || !pos[1].is_finite() || workspace[0] <= 0.0 || workspace[1] <= 0.0
        {
            return;
        }
        let half = L2D_SPLITTER_THICKNESS * 0.5;
        match splitter {
            Live2DResizeSplitter::RightDock => {
                let raw = (workspace[0] - L2D_DOCK_GAP - half) - pos[0];
                let clamped = clamp_right_dock_width(raw, workspace[0]);
                if (self.right_dock_width.get() - clamped).abs() >= 0.5 {
                    self.right_dock_width.set(clamped);
                }
            }
            Live2DResizeSplitter::Timeline => {
                let raw = workspace[1] - pos[1] - half - L2D_DOCK_GAP;
                let h = clamp_timeline_height(raw, workspace[1]);
                if (self.timeline_height.get() - h).abs() >= 0.5 {
                    self.timeline_height.set(h);
                }
            }
            Live2DResizeSplitter::Library => {
                let raw = pos[1] - (L2D_DOCK_GAP + half);
                let clamped = clamp_library_height(raw, workspace[1]);
                let available = available_panel_height(workspace[1]);
                if available > 0.0 {
                    self.library_fraction.set(clamped / available);
                }
                if (self.library_height.get() - clamped).abs() >= 0.5 {
                    self.library_height.set(clamped);
                }
            }
        }
    }

    /// Left-of-outliner inspector: prefer 310 px, shrink on narrow workspaces.
    pub fn layer_editor_width(self) -> f32 {
        let workspace = self.workspace_width.get();
        if workspace <= 0.0 {
            return 310.0;
        }
        (workspace - self.right_dock_width.get() - MIN_VIEWPORT_WIDTH - 16.0).clamp(260.0, 310.0)
    }

    pub fn clamp_to_workspace(self, workspace: [f32; 2]) {
        if workspace[0] > 0.0 && self.workspace_width.get() != workspace[0] {
            self.workspace_width.set(workspace[0]);
        }
        if workspace[0] > 0.0 {
            let w = clamp_right_dock_width(self.right_dock_width.get(), workspace[0]);
            if (self.right_dock_width.get() - w).abs() >= 0.5 {
                self.right_dock_width.set(w);
            }
        }
        if workspace[1] > 0.0 {
            let timeline = clamp_timeline_height(self.timeline_height.get(), workspace[1]);
            if (timeline - self.timeline_height.get()).abs() >= 0.5 {
                self.timeline_height.set(timeline);
            }
            let h = library_height_for_fraction(self.library_fraction.get(), workspace[1]);
            if (self.library_height.get() - h).abs() >= 0.5 {
                self.library_height.set(h);
            }
        }
    }
}

pub fn clamp_right_dock_width(raw: f32, workspace_w: f32) -> f32 {
    let max_w = (workspace_w - L2D_DOCK_GAP * 2.0 - L2D_SPLITTER_THICKNESS - MIN_VIEWPORT_WIDTH)
        .max(MIN_RIGHT_DOCK_WIDTH);
    raw.clamp(MIN_RIGHT_DOCK_WIDTH, max_w)
}

pub fn clamp_library_height(raw: f32, workspace_h: f32) -> f32 {
    let available = available_panel_height(workspace_h);
    let min_h = MIN_LIBRARY_HEIGHT.min(available * 0.5);
    let max_h = available - MIN_PROPERTIES_HEIGHT.min(available * 0.5);
    raw.clamp(min_h, max_h)
}

fn available_panel_height(workspace_h: f32) -> f32 {
    (workspace_h - L2D_DOCK_GAP * 2.0 - L2D_SPLITTER_THICKNESS).max(0.0)
}

fn library_height_for_fraction(fraction: f32, workspace_h: f32) -> f32 {
    clamp_library_height(available_panel_height(workspace_h) * fraction, workspace_h)
}

pub fn clamp_timeline_height(raw: f32, height: f32) -> f32 {
    let max = (height - 180.0).max(80.0);
    raw.clamp(110.0f32.min(max), max)
}
