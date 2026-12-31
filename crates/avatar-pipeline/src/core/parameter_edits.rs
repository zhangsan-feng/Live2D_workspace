//! Scene-side integration of the avatar-editor history.
use super::{AppController, edit_history::AuthoringState};
use crate::PipelineTopic;
use avatar_core::Live2DTrackingMode;
use std::sync::atomic::Ordering;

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
        if !value.is_finite() {
            return false;
        }
        let Ok(mut scene) = self.scene.lock() else {
            return false;
        };
        let s = &mut scene.live2d;
        let Some(def) = s.layer_tree.parameter_spec(id) else {
            return false;
        };
        if revision.is_some_and(|r| r != s.model_revision)
            || edit.is_some_and(|e| {
                e.revision != s.model_revision
                    || e.sequence != self.edit_sequence.load(Ordering::Acquire)
            })
        {
            return false;
        }
        let before = AuthoringState::capture(&scene);
        let s = &mut scene.live2d;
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
        let mode_changed = !s.tracking_mode.is_manual_pose();
        if mode_changed {
            s.tracking_mode = Live2DTrackingMode::Manual;
            s.input.reset_tracking();
        }
        let changed = self.record_authoring_edit(before, &scene, edit.map(|e| e.sequence));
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
}
