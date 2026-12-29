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
}

#[derive(Clone, Copy)]
pub struct Live2DDockSignals {
    pub right_dock_width: Signal<f32>,
    pub library_height: Signal<f32>,
    library_fraction: Signal<f32>,
    pub library_expanded: Signal<bool>,
    pub active_resize: Signal<Option<Live2DResizeSplitter>>,
}

impl Live2DDockSignals {
    pub fn new() -> Self {
        Self {
            right_dock_width: signal(DEFAULT_RIGHT_DOCK_WIDTH),
            library_height: signal(0.0),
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

    pub fn clamp_to_workspace(self, workspace: [f32; 2]) {
        if workspace[0] > 0.0 {
            let w = clamp_right_dock_width(self.right_dock_width.get(), workspace[0]);
            if (self.right_dock_width.get() - w).abs() >= 0.5 {
                self.right_dock_width.set(w);
            }
        }
        if workspace[1] > 0.0 {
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn live2d_dock_clamping_respects_min_and_workspace_bounds() {
        assert_eq!(clamp_right_dock_width(120.0, 1380.0), MIN_RIGHT_DOCK_WIDTH);
        assert_eq!(clamp_right_dock_width(380.0, 1380.0), 380.0);
        assert!(clamp_right_dock_width(1300.0, 1380.0) <= 1380.0 - MIN_VIEWPORT_WIDTH);

        assert_eq!(clamp_library_height(40.0, 800.0), MIN_LIBRARY_HEIGHT);
        assert_eq!(clamp_library_height(240.0, 800.0), 240.0);
        assert!(clamp_library_height(780.0, 800.0) <= 800.0 - MIN_PROPERTIES_HEIGHT);
    }

    #[test]
    fn default_panels_share_available_height_equally_at_any_window_size() {
        for height in [14.0, 150.0, 320.0, 480.0, 800.0, 1440.0] {
            let available = available_panel_height(height);
            let library = library_height_for_fraction(DEFAULT_LIBRARY_FRACTION, height);
            assert_eq!(library, available - library);
        }
    }

    #[test]
    fn adjusted_split_keeps_its_fraction_when_window_resizes() {
        let original = available_panel_height(800.0);
        let dragged = clamp_library_height(300.0, 800.0);
        let fraction = dragged / original;
        let resized = library_height_for_fraction(fraction, 1200.0);
        assert!((resized / available_panel_height(1200.0) - fraction).abs() < 0.0001);
    }
}
