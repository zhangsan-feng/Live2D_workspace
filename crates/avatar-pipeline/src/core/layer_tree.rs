//! Unified B+-tree layer hierarchy snapshot and editing commands on [`AppController`].
use std::sync::Arc;

use super::{AppController, edit_history::AuthoringState};
use crate::PipelineTopic;
pub use avatar_core::live2d::layer_tree::{LayerTree2D, LayerTreeEdit, apply_layer_tree_edit};
use avatar_core::live2d::skeleton2d::SkeletonRig;

/// Immutable snapshot for UI and agent clients inspecting the unified 2D layer tree.
#[derive(Clone, Default)]
pub struct LayerTreeSnapshot {
    pub model_revision: u64,
    pub tree_revision: u64,
    pub tree: Arc<LayerTree2D>,
    pub rig: Arc<SkeletonRig>,
    pub animation: avatar_core::live2d::layer_tree::NodeAnimationPlayback,
}

impl AppController {
    pub fn layer_tree_snapshot(&self) -> LayerTreeSnapshot {
        let Ok(scene) = self.scene.lock() else {
            return Default::default();
        };
        LayerTreeSnapshot {
            model_revision: scene.live2d.model_revision,
            tree_revision: scene.live2d.layer_tree_revision,
            tree: scene.live2d.layer_tree.clone(),
            rig: scene.live2d.skeleton.clone(),
            animation: scene.live2d.node_animation,
        }
    }

    /// Applies one [`LayerTreeEdit`] to the active character's B+-tree layer hierarchy,
    /// synchronizing group/leaf skeleton bindings into [`SkeletonRig`] and waking the GPU.
    pub fn edit_layer_tree(&self, edit: LayerTreeEdit) -> Result<bool, String> {
        self.edit_layer_tree_batch(vec![edit])
    }

    /// Apply a logical batch atomically and record it as one edit.
    pub fn edit_layer_tree_batch(&self, edits: Vec<LayerTreeEdit>) -> Result<bool, String> {
        if edits.is_empty() {
            return Ok(false);
        }
        let _gate = self.skeleton_edit_gate.lock().map_err(|e| e.to_string())?;
        let (model_rev, before_tree, before_rig) = {
            let scene = self.scene.lock().map_err(|e| e.to_string())?;
            if scene.live2d.layer_tree.is_empty() {
                return Err("No layer tree loaded".into());
            }
            (
                scene.live2d.model_revision,
                scene.live2d.layer_tree.clone(),
                scene.live2d.skeleton.clone(),
            )
        };

        let mut next_tree = (*before_tree).clone();
        let rig_changed_eligible = edits.iter().any(|edit| {
            matches!(
                edit,
                LayerTreeEdit::BindSkeleton { .. }
                    | LayerTreeEdit::SetPhysicsOwnership { .. }
                    | LayerTreeEdit::ReparentNode { .. }
                    | LayerTreeEdit::MoveRelative { .. }
            )
        });
        let mut next_rig = rig_changed_eligible.then(|| (*before_rig).clone());
        let mut changed = false;
        for edit in edits {
            changed |= apply_layer_tree_edit(&mut next_tree, next_rig.as_mut(), edit)?;
        }
        if !changed {
            return Ok(false);
        }

        let next_rig = next_rig.filter(|r| r != before_rig.as_ref()).map(Arc::new);
        let next_pose = next_rig
            .as_ref()
            .map(|r| Arc::new(avatar_animation::skeleton2d::evaluate_ik(r)));
        let rig_changed = next_rig.is_some();
        let next_tree = Arc::new(next_tree);

        let mut scene = self.scene.lock().map_err(|e| e.to_string())?;
        if scene.live2d.model_revision != model_rev
            || !Arc::ptr_eq(&scene.live2d.layer_tree, &before_tree)
            || !Arc::ptr_eq(&scene.live2d.skeleton, &before_rig)
        {
            return Err("Character or layer tree changed".into());
        }
        let before = AuthoringState::capture(&scene);
        for p in &before_tree.parameters {
            if !next_tree.parameters.iter().any(|q| q.id == p.id) {
                scene.live2d.manual_params.remove(&p.id);
                scene.live2d.params.remove(&p.id);
            }
        }
        for p in &next_tree.parameters {
            if !before_tree.parameters.iter().any(|q| q.id == p.id) {
                scene.live2d.manual_params.set(&p.id, p.default);
                scene.live2d.params.set(&p.id, p.default);
            }
        }
        next_tree.initialize_parameters(&mut scene.live2d.manual_params);
        next_tree.initialize_parameters(&mut scene.live2d.params);
        scene.live2d.layer_tree = next_tree;
        let duration = scene.live2d.layer_tree.animation_duration();
        scene.live2d.node_animation.tick(0.0, duration);
        scene.live2d.layer_tree_revision = scene.live2d.layer_tree_revision.wrapping_add(1);
        scene.live2d.layer_revision = scene.live2d.layer_revision.wrapping_add(1);
        if let (Some(rig), Some(pose)) = (next_rig, next_pose) {
            scene.live2d.skeleton = rig;
            scene.live2d.skeleton_revision = scene.live2d.skeleton_revision.wrapping_add(1);
            scene.live2d.skeleton_authored = pose.clone();
            scene.live2d.skeleton_driven = pose.clone();
            scene.live2d.skeleton_pose = pose;
        }
        self.record_authoring_edit(before, &scene, None);
        drop(scene);
        drop(_gate);

        if rig_changed {
            self.publish_events(&[PipelineTopic::Layers, PipelineTopic::Bones2D]);
        } else {
            self.publish_events(&[PipelineTopic::Layers, PipelineTopic::Parameters]);
        }
        self.wake_gpu();
        Ok(true)
    }
}
