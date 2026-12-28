//! Scene-side integration of the avatar-editor history.
use super::AppController;
use crate::PipelineTopic;
use avatar_core::{Live2DParams, Live2DSceneState, Live2DTrackingMode, live2d::param_def};
use std::sync::atomic::Ordering;

#[derive(Clone, PartialEq)]
pub(super) struct ParameterState {
    params: Live2DParams,
    hand_l: Option<usize>,
    hand_r: Option<usize>,
    expression: String,
    vowel: Option<String>,
    effects: Vec<String>,
}
impl ParameterState {
    pub(super) fn capture(s: &Live2DSceneState) -> Self {
        Self {
            params: s.manual_params.clone(),
            hand_l: s.hand_gesture_l,
            hand_r: s.hand_gesture_r,
            expression: s.active_expression.clone(),
            vowel: s.active_vowel.clone(),
            effects: s.active_fx.clone(),
        }
    }
    fn apply(self, s: &mut Live2DSceneState) {
        s.manual_params = self.params;
        s.hand_gesture_l = self.hand_l;
        s.hand_gesture_r = self.hand_r;
        s.active_expression = self.expression;
        s.active_vowel = self.vowel;
        s.active_fx = self.effects;
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ParameterEdit {
    revision: u64,
    sequence: u64,
}
impl AppController {
    pub fn parameter_selection(&self) -> crate::live2d_data::ParameterSelection {
        self.scene
            .lock()
            .map(|scene| {
                let state = &scene.live2d;
                crate::live2d_data::ParameterSelection {
                    expression: state.active_expression.clone(),
                    vowel: state.active_vowel.clone(),
                    hand_l: state.hand_gesture_l,
                    hand_r: state.hand_gesture_r,
                    effects: state.active_fx.clone(),
                }
            })
            .unwrap_or_default()
    }

    pub fn model_revision(&self) -> u64 {
        self.scene
            .lock()
            .map(|s| s.live2d.model_revision)
            .unwrap_or_default()
    }
    pub fn begin_parameter_edit(&self) -> ParameterEdit {
        ParameterEdit {
            revision: self.model_revision(),
            sequence: self
                .edit_sequence
                .fetch_add(1, Ordering::AcqRel)
                .wrapping_add(1),
        }
    }
    pub fn update_parameter_edit(&self, edit: ParameterEdit, id: &str, value: f32) -> bool {
        self.write_parameter(id, value, Some(edit), None)
    }
    pub fn set_parameter_for_revision(&self, revision: Option<u64>, id: &str, value: f32) -> bool {
        self.write_parameter(id, value, None, revision)
    }
    fn write_parameter(
        &self,
        id: &str,
        value: f32,
        edit: Option<ParameterEdit>,
        revision: Option<u64>,
    ) -> bool {
        let Some(def) = param_def(id) else {
            return false;
        };
        if !value.is_finite() || def.read_only_physics {
            return false;
        }
        let Ok(mut scene) = self.scene.lock() else {
            return false;
        };
        let s = &mut scene.live2d;
        if revision.is_some_and(|r| r != s.model_revision)
            || edit.is_some_and(|e| {
                e.revision != s.model_revision
                    || e.sequence != self.edit_sequence.load(Ordering::Acquire)
            })
        {
            return false;
        }
        let before = ParameterState::capture(s);
        let mut value = value.clamp(def.min, def.max);
        match id {
            "ParamHandLGesture" => {
                value = value.round();
                s.hand_gesture_l = Some(value as usize);
            }
            "ParamHandRGesture" => {
                value = value.round();
                s.hand_gesture_r = Some(value as usize);
            }
            _ => {}
        }
        s.manual_params.set(id, value);
        let mode_changed = s.tracking_mode != Live2DTrackingMode::Manual;
        if mode_changed {
            s.tracking_mode = Live2DTrackingMode::Manual;
            s.input.reset_tracking();
        }
        let after = ParameterState::capture(s);
        let changed = before != after;
        self.record_parameter_state(before, after, edit.map(|e| e.sequence));
        drop(scene);
        if changed || mode_changed {
            if mode_changed {
                self.publish_events(&[
                    PipelineTopic::Parameters,
                    PipelineTopic::Tracking,
                    PipelineTopic::PoseActivity,
                ]);
            } else {
                self.publish_events(&[PipelineTopic::Parameters]);
            }
            self.wake_gpu();
        }
        true
    }
    pub(super) fn record_parameter_state(
        &self,
        before: ParameterState,
        after: ParameterState,
        group: Option<u64>,
    ) {
        if group.is_none() {
            self.edit_sequence.fetch_add(1, Ordering::AcqRel);
        }
        if let Ok(mut history) = self.parameter_history.lock() {
            history.record(before, after, group);
        }
    }
    pub(super) fn invalidate_parameter_edit(&self) {
        self.edit_sequence.fetch_add(1, Ordering::AcqRel);
    }

    pub(super) fn clear_parameter_history(&self) {
        self.edit_sequence.fetch_add(1, Ordering::AcqRel);
        if let Ok(mut history) = self.parameter_history.lock() {
            history.clear();
        }
    }
    pub fn undo_parameter_edit(&self) -> bool {
        self.move_parameter_history(false)
    }
    pub fn redo_parameter_edit(&self) -> bool {
        self.move_parameter_history(true)
    }
    fn move_parameter_history(&self, redo: bool) -> bool {
        let Ok(mut scene) = self.scene.lock() else {
            return false;
        };
        let Ok(mut h) = self.parameter_history.lock() else {
            return false;
        };
        let current = ParameterState::capture(&scene.live2d);
        let value = if redo {
            h.redo(&current)
        } else {
            h.undo(&current)
        };
        let Some(value) = value else { return false };
        self.edit_sequence.fetch_add(1, Ordering::AcqRel);
        value.apply(&mut scene.live2d);
        scene.live2d.tracking_mode = Live2DTrackingMode::Manual;
        scene.live2d.input.reset_tracking();
        drop(h);
        drop(scene);
        self.publish_events(&[
            PipelineTopic::Parameters,
            PipelineTopic::Tracking,
            PipelineTopic::PoseActivity,
        ]);
        self.wake_gpu();
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn drag_is_one_edit_and_old_model_edits_are_rejected() {
        let c = AppController::new();
        let ticket = c.begin_parameter_edit();
        assert!(c.update_parameter_edit(ticket, "ParamAngleX", 5.0));
        assert!(c.update_parameter_edit(ticket, "ParamAngleX", 99.0));
        assert_eq!(c.get_live2d_param("ParamAngleX"), 30.0);
        assert!(c.undo_parameter_edit());
        assert_eq!(c.get_live2d_param("ParamAngleX"), 0.0);
        assert!(c.redo_parameter_edit());
        let stale = c.begin_parameter_edit();
        c.unload_live2d_rig();
        assert!(!c.update_parameter_edit(stale, "ParamAngleX", 10.0));
        assert!(!c.undo_parameter_edit());
    }
}
