//! Revision-checked local Warp drag transactions, coalesced in the authored scene history.
use super::{AppController, edit_history::AuthoringState};
use crate::PipelineTopic;
use avatar_core::live2d::layer_tree::{
    LayerTreeEdit, NodeId, apply_layer_tree_edit, local_warp::WarpEditPose,
    warp_keyforms::WarpKeyforms,
};
use std::sync::{Arc, atomic::Ordering};

pub struct LocalWarpEdit {
    model_revision: u64,
    tree_revision: u64,
    sequence: u64,
    node: NodeId,
    grid: u32,
    control: usize,
    initial: [f32; 2],
    pose: WarpEditPose,
    key: Option<KeyEdit>,
}

struct KeyEdit {
    prepared: Option<WarpKeyforms>,
    index: usize,
}

impl LocalWarpEdit {
    pub fn initial(&self) -> [f32; 2] {
        self.initial
    }
}

impl AppController {
    pub fn begin_local_warp_edit(
        &self,
        model_revision: u64,
        tree_revision: u64,
        node: NodeId,
        grid: u32,
        control: usize,
        base: bool,
    ) -> Result<LocalWarpEdit, String> {
        let posed = self.warp_viewport_frame();
        let scene = self.scene.lock().map_err(|e| e.to_string())?;
        let state = &scene.live2d;
        if state.model_revision != model_revision || state.layer_tree_revision != tree_revision {
            return Err("角色或图层已变化，请重新选择".into());
        }
        let warp = state
            .layer_tree
            .node(node)
            .and_then(|n| n.capabilities.local_warps.get(grid).map(|g| &g.warp))
            .filter(|w| w.enabled && w.valid() && control < w.offsets.len())
            .ok_or("局部变形网格不可用")?;
        let feedback = posed.as_ref().filter(|f| {
            f.model_revision == model_revision
                && f.tree_revision == tree_revision
                && f.node == node
                && f.grid == grid
        });
        let params = if state.tracking_mode.is_manual_pose()
            || state.input_owner == avatar_core::Live2DInputOwner::DesktopPet
        {
            &state.manual_params
        } else if let Some(f) = feedback {
            &f.parameters
        } else {
            &state.params
        };
        let has_keys = !base && warp.keyforms.is_some();
        if has_keys && !state.tracking_mode.is_manual_pose() && feedback.is_none() {
            return Err("请等待当前人物姿态刷新".into());
        }
        let mut pose = warp.capture_edit_pose(&state.layer_tree, params);
        let (initial, key) = if !has_keys {
            (warp.offsets[control], None)
        } else {
            let mut keys = warp.keyforms.clone().ok_or("请先选择网格参数")?;
            let location = keys.coordinate(&state.layer_tree, params);
            for (axis, &value) in keys.axes.iter().zip(&location) {
                pose.insert(axis.parameter.clone(), value);
            }
            let index = keys.ensure_key(&location, warp.offsets.len())?;
            let initial = keys.forms[index][control];
            (
                initial,
                Some(KeyEdit {
                    prepared: Some(keys),
                    index,
                }),
            )
        };
        Ok(LocalWarpEdit {
            model_revision,
            tree_revision,
            sequence: self
                .edit_sequence
                .fetch_add(1, Ordering::AcqRel)
                .wrapping_add(1),
            node,
            grid,
            control,
            initial,
            pose,
            key,
        })
    }

    pub fn update_local_warp_edit(
        &self,
        edit: &mut LocalWarpEdit,
        offset: [f32; 2],
    ) -> Result<bool, String> {
        if !offset.iter().all(|v| v.is_finite() && v.abs() <= 10000.0) {
            return Err("无效的网格控制点偏移".into());
        }
        let gate = self.skeleton_edit_gate.lock().map_err(|e| e.to_string())?;
        let mut scene = self.scene.lock().map_err(|e| e.to_string())?;
        let state = &scene.live2d;
        if state.model_revision != edit.model_revision
            || state.layer_tree_revision != edit.tree_revision
            || self.edit_sequence.load(Ordering::Acquire) != edit.sequence
        {
            return Err("图层或编辑状态已变化，拖动已结束".into());
        }
        let mut warp = state
            .layer_tree
            .node(edit.node)
            .and_then(|n| {
                n.capabilities
                    .local_warps
                    .get(edit.grid)
                    .map(|g| g.warp.clone())
            })
            .filter(|w| w.enabled && w.valid() && edit.control < w.offsets.len())
            .ok_or("局部变形网格不可用")?;
        if let Some(key) = &mut edit.key {
            let keys = key
                .prepared
                .as_ref()
                .or(warp.keyforms.as_ref())
                .ok_or("网格参数形状已变化")?;
            if keys.forms[key.index][edit.control] == offset {
                return Ok(false);
            }
            if let Some(prepared) = key.prepared.take() {
                warp.keyforms = Some(prepared);
            }
            warp.keyforms.as_mut().unwrap().forms[key.index][edit.control] = offset;
        } else {
            if warp.offsets[edit.control] == offset {
                return Ok(false);
            }
            warp.offsets[edit.control] = offset;
        }
        let before = AuthoringState::capture(&scene);
        let state = &mut scene.live2d;
        let mut froze_pose = false;
        if !state.tracking_mode.is_manual_pose() {
            for (id, &value) in &edit.pose {
                state.manual_params.set(id, value);
            }
            state.tracking_mode = avatar_core::Live2DTrackingMode::Manual;
            state.input.reset_tracking();
            froze_pose = true;
        }
        apply_layer_tree_edit(
            Arc::make_mut(&mut state.layer_tree),
            None,
            LayerTreeEdit::SetLocalWarp {
                node: edit.node,
                grid: edit.grid,
                warp: Some(warp),
            },
        )?;
        apply_layer_tree_edit(
            Arc::make_mut(&mut state.layer_tree),
            None,
            LayerTreeEdit::SetLocalWarpPose {
                node: edit.node,
                grid: edit.grid,
                pose: edit.pose.clone(),
            },
        )?;
        state.layer_tree_revision = state.layer_tree_revision.wrapping_add(1);
        state.layer_revision = state.layer_revision.wrapping_add(1);
        edit.tree_revision = state.layer_tree_revision;
        self.record_authoring_edit(before, &scene, Some(edit.sequence));
        drop(scene);
        drop(gate);
        if froze_pose {
            self.publish_events(&[
                PipelineTopic::Layers,
                PipelineTopic::Tracking,
                PipelineTopic::Parameters,
                PipelineTopic::PoseActivity,
            ]);
        } else {
            self.publish_events(&[PipelineTopic::Layers]);
        }
        self.wake_gpu();
        Ok(true)
    }
}

impl AppController {
    /// Request only the currently edited lattice; waking a static viewport when needed.
    pub fn request_warp_viewport(&self, node: Option<(NodeId, u32)>) {
        let changed = if let Ok(mut f) = self.warp_viewport.lock() {
            if f.request == node {
                false
            } else {
                f.request = node;
                f.frame = None;
                true
            }
        } else {
            false
        };
        if changed && node.is_some() {
            self.gpu_metrics.wake();
        }
    }

    pub fn warp_viewport_frame(&self) -> Option<Arc<super::WarpViewportFrame>> {
        self.warp_viewport.lock().ok()?.frame.clone()
    }
}
