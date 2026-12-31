//! Studio-only bridge for posed Warp controls; no feedback from pet or OBS.
use avatar_core::live2d::{deformer::PosedWarpControl, layer_tree::NodeId};
use std::sync::{Arc, Mutex};

#[derive(Debug, Clone, PartialEq)]
pub struct WarpViewportFrame {
    pub model_revision: u64,
    pub tree_revision: u64,
    pub node: NodeId,
    pub grid: u32,
    pub canvas: [f32; 2],
    pub zoom: f32,
    pub pan: [f32; 2],
    pub controls: Vec<PosedWarpControl>,
    pub parameters: avatar_core::Live2DParams,
}

#[derive(Default)]
pub struct WarpViewportFeedback {
    pub request: Option<(NodeId, u32)>,
    pub frame: Option<Arc<WarpViewportFrame>>,
}
pub type SharedWarpViewport = Arc<Mutex<WarpViewportFeedback>>;

/// The current render frame and its revisions, used only by the Studio editor.
pub(crate) struct PoseSource<'a> {
    pub deformer: &'a avatar_core::Live2DDeformState,
    pub tree: &'a avatar_core::live2d::layer_tree::LayerTree2D,
    pub frame: &'a avatar_core::Live2DFrameOutput,
    pub parameters: Option<&'a avatar_core::Live2DParams>,
    pub model_revision: u64,
    pub tree_revision: u64,
    pub zoom: f32,
    pub pan: [f32; 2],
    pub deform_dirty: bool,
}

pub(crate) fn publish_pose(feedback: &SharedWarpViewport, src: PoseSource<'_>) {
    let Some((node, grid)) = feedback.lock().ok().and_then(|f| f.request) else {
        return;
    };
    let old = feedback.lock().ok().and_then(|f| f.frame.clone());
    let changed = src.deform_dirty
        || old.as_ref().is_none_or(|f| {
            f.node != node
                || f.grid != grid
                || f.model_revision != src.model_revision
                || f.tree_revision != src.tree_revision
        });
    if !changed
        && old
            .as_ref()
            .is_some_and(|f| f.zoom == src.zoom && f.pan == src.pan)
    {
        return;
    }
    let controls = if changed {
        src.deformer
            .posed_warp_controls(src.tree, node, grid, src.frame, src.parameters)
    } else {
        old.as_ref().map(|f| f.controls.clone())
    };
    let next = controls.map(|controls| {
        Arc::new(WarpViewportFrame {
            model_revision: src.model_revision,
            tree_revision: src.tree_revision,
            node,
            grid,
            canvas: [src.frame.canvas_width, src.frame.canvas_height],
            zoom: src.zoom,
            pan: src.pan,
            controls,
            parameters: src.parameters.cloned().unwrap_or_default(),
        })
    });
    if let Ok(mut f) = feedback.lock() {
        if f.request == Some((node, grid)) {
            f.frame = next;
        }
    }
}
