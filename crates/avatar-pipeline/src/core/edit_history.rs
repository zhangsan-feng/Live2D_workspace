//! Unified authored 2D scene history. Runtime evaluation and playback are not snapshots.
use super::AppController;
use crate::PipelineTopic;
use avatar_core::live2d::{bones::BoneRig, layer_tree::LayerTree2D, skeleton2d::SkeletonRig};
use avatar_core::{Live2DParams, Live2DTrackingMode, SceneState};
use std::sync::{Arc, atomic::Ordering};

#[derive(Clone)]
pub(super) struct AuthoringState {
    model_revision: u64,
    tree: Arc<LayerTree2D>,
    rig: Arc<SkeletonRig>,
    legacy: Arc<BoneRig>,
    params: Live2DParams,
    hand_l: Option<usize>,
    hand_r: Option<usize>,
    expression: String,
    vowel: Option<String>,
    effects: Vec<String>,
    hidden_layers: Vec<String>,
}

impl PartialEq for AuthoringState {
    fn eq(&self, other: &Self) -> bool {
        self.model_revision == other.model_revision
            && Arc::ptr_eq(&self.tree, &other.tree)
            && Arc::ptr_eq(&self.rig, &other.rig)
            && Arc::ptr_eq(&self.legacy, &other.legacy)
            && self.params == other.params
            && self.hand_l == other.hand_l
            && self.hand_r == other.hand_r
            && self.expression == other.expression
            && self.vowel == other.vowel
            && self.effects == other.effects
            && self.hidden_layers == other.hidden_layers
    }
}

impl AuthoringState {
    pub(super) fn capture(scene: &SceneState) -> Self {
        let s = &scene.live2d;
        Self {
            model_revision: s.model_revision,
            tree: s.layer_tree.clone(),
            rig: s.skeleton.clone(),
            legacy: s.bones.clone(),
            params: s.manual_params.clone(),
            hand_l: s.hand_gesture_l,
            hand_r: s.hand_gesture_r,
            expression: s.active_expression.clone(),
            vowel: s.active_vowel.clone(),
            effects: s.active_fx.clone(),
            hidden_layers: scene.hidden_layers.clone(),
        }
    }

    /// Restore only domains changed by this edit; never rewind the live clock or input.
    fn apply_transition(from: &Self, to: Self, scene: &mut SceneState) -> Vec<PipelineTopic> {
        let s = &mut scene.live2d;
        let mut topics = Vec::new();
        let tree_changed = !Arc::ptr_eq(&from.tree, &to.tree);
        if tree_changed {
            s.layer_tree = to.tree;
            s.layer_tree_revision = s.layer_tree_revision.wrapping_add(1);
            let duration = s.layer_tree.animation_duration();
            s.node_animation.tick(0.0, duration);
        }
        let visibility_changed = from.hidden_layers != to.hidden_layers;
        if visibility_changed {
            scene.hidden_layers = to.hidden_layers;
        }
        if tree_changed || visibility_changed {
            s.layer_revision = s.layer_revision.wrapping_add(1);
            topics.push(PipelineTopic::Layers);
        }
        let rig_changed = !Arc::ptr_eq(&from.rig, &to.rig);
        if rig_changed {
            let pose = Arc::new(avatar_animation::skeleton2d::evaluate_ik(&to.rig));
            s.skeleton = to.rig;
            s.skeleton_revision = s.skeleton_revision.wrapping_add(1);
            s.skeleton_authored = pose.clone();
            s.skeleton_driven = pose.clone();
            s.skeleton_pose = pose;
        }
        let legacy_changed = !Arc::ptr_eq(&from.legacy, &to.legacy);
        if legacy_changed {
            s.bones = to.legacy;
            s.bone_pose.clear();
            s.legacy_bone_revision = s.legacy_bone_revision.wrapping_add(1);
        }
        if rig_changed || legacy_changed {
            topics.push(PipelineTopic::Bones2D);
        }
        let params_changed = from.params != to.params;
        if params_changed {
            // Only restore authored parameter changes, not unrelated evaluated physics channels.
            for (id, _) in from.params.iter() {
                if to.params.get_optional(id).is_none() {
                    s.manual_params.remove(id);
                    s.params.remove(id);
                }
            }
            for (id, value) in to.params.iter() {
                if from.params.get_optional(id) != Some(value) {
                    s.manual_params.set_unclamped(id, value);
                    s.params.set_unclamped(id, value);
                }
            }
        }
        let selection_changed = from.hand_l != to.hand_l
            || from.hand_r != to.hand_r
            || from.expression != to.expression
            || from.vowel != to.vowel
            || from.effects != to.effects;
        if from.hand_l != to.hand_l {
            s.hand_gesture_l = to.hand_l;
        }
        if from.hand_r != to.hand_r {
            s.hand_gesture_r = to.hand_r;
        }
        if from.expression != to.expression {
            s.active_expression = to.expression;
        }
        if from.vowel != to.vowel {
            s.active_vowel = to.vowel;
        }
        if from.effects != to.effects {
            s.active_fx = to.effects;
        }
        if tree_changed || params_changed || selection_changed {
            topics.push(PipelineTopic::Parameters);
        }
        if !tree_changed && (params_changed || selection_changed) {
            if !s.tracking_mode.is_manual_pose() {
                s.tracking_mode = Live2DTrackingMode::Manual;
            }
            s.input.reset_tracking();
            topics.extend([PipelineTopic::Tracking, PipelineTopic::PoseActivity]);
        }
        topics
    }
}

impl AppController {
    /// Called at commit time while the same scene lock protects the mutation and history order.
    pub(super) fn record_authoring_edit(
        &self,
        before: AuthoringState,
        scene: &SceneState,
        group: Option<u64>,
    ) -> bool {
        let after = AuthoringState::capture(scene);
        if before == after {
            return false;
        }
        if group.is_none() {
            self.invalidate_parameter_edit();
        }
        if let Ok(mut history) = self.edit_history.lock() {
            history.record(before, after, group);
        }
        true
    }

    pub(super) fn invalidate_parameter_edit(&self) {
        self.edit_sequence.fetch_add(1, Ordering::AcqRel);
    }

    pub(super) fn clear_edit_history(&self) {
        self.invalidate_parameter_edit();
        if let Ok(mut history) = self.edit_history.lock() {
            history.clear();
        }
    }

    pub fn undo_edit(&self) -> bool {
        self.move_edit_history(false)
    }
    pub fn redo_edit(&self) -> bool {
        self.move_edit_history(true)
    }

    // Keep existing parameter API callers on the same chronological history.
    pub fn undo_parameter_edit(&self) -> bool {
        self.undo_edit()
    }
    pub fn redo_parameter_edit(&self) -> bool {
        self.redo_edit()
    }

    fn move_edit_history(&self, redo: bool) -> bool {
        let Ok(gate) = self.skeleton_edit_gate.lock() else {
            return false;
        };
        let Ok(mut scene) = self.scene.lock() else {
            return false;
        };
        let Ok(mut history) = self.edit_history.lock() else {
            return false;
        };
        let transition = if redo {
            history.redo_transition()
        } else {
            history.undo_transition()
        };
        let Some((from, to)) = transition else {
            return false;
        };
        if to.model_revision != scene.live2d.model_revision {
            history.clear();
            return false;
        }
        self.invalidate_parameter_edit();
        let topics = AuthoringState::apply_transition(&from, to, &mut scene);
        drop(history);
        drop(scene);
        drop(gate);
        self.publish_events(&topics);
        self.wake_gpu();
        true
    }
}
