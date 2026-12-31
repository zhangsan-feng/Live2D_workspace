//! Studio-only grid editing pose bookmarks; no effect on runtime mesh evaluation.
use super::AppController;
use crate::PipelineTopic;
use avatar_core::{
    Live2DInputOwner, Live2DTrackingMode,
    live2d::layer_tree::{
        NodeId,
        local_warp::{LocalWarp, WarpEditPose},
    },
};
use std::sync::atomic::Ordering;

impl AppController {
    pub fn current_local_warp_pose(
        &self,
        revision: u64,
        node: NodeId,
        grid: Option<u32>,
    ) -> Result<WarpEditPose, String> {
        let feedback = self.warp_viewport_frame();
        let scene = self.scene.lock().map_err(|e| e.to_string())?;
        let s = &scene.live2d;
        if s.model_revision != revision {
            return Err("角色已变化".into());
        }
        let n = s.layer_tree.node(node).ok_or("节点不存在")?;
        let default = LocalWarp::default();
        let warp = match grid {
            Some(grid) => {
                &n.capabilities
                    .local_warps
                    .get(grid)
                    .ok_or("网格不存在")?
                    .warp
            }
            None => &default,
        };
        let params =
            if s.tracking_mode.is_manual_pose() || s.input_owner == Live2DInputOwner::DesktopPet {
                &s.manual_params
            } else if let Some(f) = feedback.as_ref().filter(|f| {
                f.model_revision == revision
                    && f.tree_revision == s.layer_tree_revision
                    && f.node == node
                    && Some(f.grid) == grid
            }) {
                &f.parameters
            } else {
                &s.params
            };
        let mut pose = warp.capture_edit_pose(&s.layer_tree, params);
        for (id, value) in [
            ("ParamHandLGesture", s.hand_gesture_l),
            ("ParamHandRGesture", s.hand_gesture_r),
        ] {
            if let Some(v) = pose.get_mut(id) {
                *v = value.unwrap_or(0) as f32;
            }
        }
        Ok(pose)
    }

    /// Restoring a bookmark is a preview/navigation action, not an authored shape edit.
    pub fn restore_local_warp_pose(
        &self,
        revision: u64,
        node: NodeId,
        grid: u32,
    ) -> Result<bool, String> {
        let mut scene = self.scene.lock().map_err(|e| e.to_string())?;
        let s = &mut scene.live2d;
        if s.model_revision != revision {
            return Err("角色已变化".into());
        }
        let entry = s
            .layer_tree
            .node(node)
            .and_then(|n| n.capabilities.local_warps.get(grid))
            .ok_or("网格不存在")?;
        let allowed = entry.warp.edit_pose_ids();
        let values: Vec<_> = entry
            .preview_pose()
            .into_iter()
            .filter_map(|(id, v)| {
                if !allowed.contains(&id) || !v.is_finite() {
                    return None;
                }
                let spec = s.layer_tree.parameter_spec(&id)?;
                Some((id, v.clamp(spec.min, spec.max)))
            })
            .collect();
        if values.is_empty() {
            return Ok(false);
        }
        self.edit_sequence.fetch_add(1, Ordering::AcqRel);
        for (id, mut v) in values {
            match id.as_str() {
                "ParamHandLGesture" => {
                    v = v.round();
                    s.hand_gesture_l = Some(v as usize);
                }
                "ParamHandRGesture" => {
                    v = v.round();
                    s.hand_gesture_r = Some(v as usize);
                }
                _ => {}
            }
            s.manual_params.set(&id, v);
        }
        let changed_mode = !s.tracking_mode.is_manual_pose();
        if changed_mode {
            s.tracking_mode = Live2DTrackingMode::Manual;
            s.input.reset_tracking();
        }
        drop(scene);
        self.publish_events(&[
            PipelineTopic::Parameters,
            PipelineTopic::Tracking,
            PipelineTopic::PoseActivity,
        ]);
        self.wake_gpu();
        Ok(true)
    }
}
