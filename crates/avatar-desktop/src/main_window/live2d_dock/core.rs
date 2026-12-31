//! Reactive sizing and splitter state for the 2D right dock layout.
//! Mirrors `workspace_3d/core.rs` resize semantics so 2D and 3D docks behave consistently.

use nsh_core::prelude::*;

pub const L2D_DOCK_GAP: f32 = 4.0;
pub const L2D_SPLITTER_THICKNESS: f32 = 6.0;
pub const COLLAPSED_RIGHT_DOCK_WIDTH: f32 = 30.0;
const DEFAULT_DOCK_FRACTION: f32 = 0.5;
const DEFAULT_EDITOR_FRACTION: f32 = 0.5;
const DEFAULT_LIBRARY_FRACTION: f32 = 0.5;

const MIN_PANEL_WIDTH: f32 = 240.0;
const MIN_VIEWPORT_WIDTH: f32 = 300.0;
const MIN_LIBRARY_HEIGHT: f32 = 116.0;
const MIN_PROPERTIES_HEIGHT: f32 = 200.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Live2DResizeSplitter {
    DockGroup,
    RightDock,
    Library,
    Timeline,
}

#[derive(Clone, Copy)]
pub struct Live2DDockSignals {
    dock_fraction: Signal<f32>,
    editor_fraction: Signal<f32>,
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
            dock_fraction: signal(DEFAULT_DOCK_FRACTION),
            editor_fraction: signal(DEFAULT_EDITOR_FRACTION),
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

    pub fn apply_resize(self, pos: [f32; 2], workspace: [f32; 2], right_visible: bool) {
        let Some(splitter) = self.active_resize.get() else {
            return;
        };
        if !pos[0].is_finite() || !pos[1].is_finite() || workspace[0] <= 0.0 || workspace[1] <= 0.0
        {
            return;
        }
        let half = L2D_SPLITTER_THICKNESS * 0.5;
        match splitter {
            Live2DResizeSplitter::DockGroup => {
                let usable = available_workspace_width(workspace[0]);
                if usable <= 0.0 {
                    return;
                }
                if right_visible {
                    // The left splitter resizes the entire pair, preserving the inner ratio.
                    let raw = workspace[0] - L2D_DOCK_GAP - pos[0] - half - L2D_SPLITTER_THICKNESS;
                    let total = clamp_dock_group(raw, usable);
                    self.dock_fraction.set(total / usable);
                } else {
                    // With the inspector collapsed, resize the editor while retaining the saved inspector width.
                    let raw_editor = workspace[0]
                        - L2D_DOCK_GAP * 2.0
                        - COLLAPSED_RIGHT_DOCK_WIDTH
                        - half
                        - pos[0];
                    let (_, right) = self.panel_widths();
                    let total = clamp_dock_group(raw_editor + right, usable);
                    let left = clamp_editor_width(total - right, total, usable);
                    self.dock_fraction.set(total / usable);
                    self.editor_fraction.set(left / total);
                }
            }
            Live2DResizeSplitter::RightDock => {
                if !right_visible {
                    return;
                }
                let usable = available_workspace_width(workspace[0]);
                if usable <= 0.0 {
                    return;
                }
                let total = clamp_dock_group(usable * self.dock_fraction.get(), usable);
                let raw_right = workspace[0] - L2D_DOCK_GAP - half - pos[0];
                let editor = clamp_editor_width(total - raw_right, total, usable);
                self.editor_fraction.set(editor / total);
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

    /// Both panels share the dock's proportional width (50% by default).
    fn panel_widths(self) -> (f32, f32) {
        let workspace = self.workspace_width.get();
        let usable = available_workspace_width(if workspace > 0.0 { workspace } else { 1152.0 });
        let total = clamp_dock_group(usable * self.dock_fraction.get(), usable);
        let editor = clamp_editor_width(total * self.editor_fraction.get(), total, usable);
        (editor, total - editor)
    }

    pub fn layer_editor_width(self) -> f32 {
        self.panel_widths().0
    }
    pub fn right_dock_width(self) -> f32 {
        self.panel_widths().1
    }

    pub fn clamp_to_workspace(self, workspace: [f32; 2]) {
        if workspace[0] > 0.0 && self.workspace_width.get() != workspace[0] {
            self.workspace_width.set(workspace[0]);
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

fn available_workspace_width(workspace: f32) -> f32 {
    (workspace - L2D_DOCK_GAP * 2.0 - L2D_SPLITTER_THICKNESS * 2.0).max(0.0)
}

fn min_panel_width(usable: f32) -> f32 {
    MIN_PANEL_WIDTH.min(usable * 0.25)
}

fn clamp_dock_group(raw: f32, usable: f32) -> f32 {
    let min = min_panel_width(usable) * 2.0;
    let max = usable - MIN_VIEWPORT_WIDTH.min(usable * 0.5);
    raw.clamp(min, max.max(min))
}

fn clamp_editor_width(raw: f32, total: f32, usable: f32) -> f32 {
    let min = min_panel_width(usable);
    raw.clamp(min, (total - min).max(min))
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
