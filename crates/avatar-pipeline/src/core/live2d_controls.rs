//! Live2D operation commands and validation.
use super::{AppController, edit_history::AuthoringState};
use crate::PipelineTopic;
use avatar_core::{
    Live2DPhysicsConfig, Live2DTrackingMode,
    live2d::{EXPRESSION_FX_PRESETS, EXPRESSION_PRESETS, VOWEL_PRESETS},
};

impl AppController {
    pub fn natural_stand_strength(&self) -> f32 {
        self.scene
            .lock()
            .map(|s| s.live2d.natural_stand.strength)
            .unwrap_or(1.0)
    }

    pub fn set_natural_stand_strength(&self, strength: f32) {
        if let Ok(mut scene) = self.scene.lock() {
            scene.live2d.natural_stand.strength =
                avatar_core::live2d::params::NaturalStandMotion::validated_strength(strength);
        }
        self.publish_events(&[PipelineTopic::Tracking]);
        self.wake_gpu();
    }

    pub fn set_live2d_tracking_mode(&self, mode: Live2DTrackingMode) {
        if let Ok(mut guard) = self.scene.lock() {
            if guard.live2d.tracking_mode != mode {
                self.invalidate_parameter_edit();
                guard.live2d.input.reset_tracking();
                guard.live2d.pointer_active = false;
            }
            guard.live2d.tracking_mode = mode;
            if mode == Live2DTrackingMode::Still {
                guard.live2d.node_animation.playing = false;
            }
        }
        self.publish_events(&[
            PipelineTopic::Tracking,
            PipelineTopic::PoseActivity,
            PipelineTopic::Parameters,
        ]);
        self.wake_gpu();
    }

    pub fn select_live2d_motion(&self, index: usize) {
        self.select_motion_for_revision(None, index);
    }

    pub fn live2d_motion_clock(&self) -> Option<[f32; 2]> {
        let scene = self.scene.try_lock().ok()?;
        Some(scene.live2d.motion_clock)
    }

    pub fn select_motion_for_revision(&self, revision: Option<u64>, index: usize) -> bool {
        if let Ok(mut guard) = self.scene.lock() {
            if revision.is_some_and(|r| r != guard.live2d.model_revision) {
                return false;
            }
            if index >= self.live2d_meta().motions.len() {
                return false;
            }
            self.invalidate_parameter_edit();
            guard.live2d.input.reset_tracking();
            guard.live2d.active_motion_index = index;
            guard.live2d.motion_request = guard.live2d.motion_request.wrapping_add(1);
            guard.live2d.motion_clock = [0.; 2];
            guard.live2d.motion_seek = None;
            guard.live2d.motion_loop_override = None;
            guard.live2d.active_vowel = None;
            guard.live2d.hand_gesture_l = None;
            guard.live2d.hand_gesture_r = None;
            guard.live2d.tracking_mode = Live2DTrackingMode::Demo;
            guard.live2d.motion_playing = true;
        }
        self.publish_events(&[
            PipelineTopic::Motion,
            PipelineTopic::Tracking,
            PipelineTopic::PoseActivity,
            PipelineTopic::Parameters,
        ]);
        self.wake_gpu();
        true
    }

    pub fn toggle_live2d_motion_playing(&self) -> bool {
        let res = if let Ok(mut guard) = self.scene.lock() {
            guard.live2d.motion_playing = !guard.live2d.motion_playing;
            guard.live2d.motion_playing
        } else {
            true
        };
        self.publish_events(&[PipelineTopic::Motion]);
        self.wake_gpu();
        res
    }

    pub fn cycle_live2d_motion_speed(&self) -> f32 {
        let res = if let Ok(mut guard) = self.scene.lock() {
            let next = if guard.live2d.motion_speed < 0.75 {
                1.0
            } else if guard.live2d.motion_speed < 1.25 {
                1.5
            } else {
                0.5
            };
            guard.live2d.motion_speed = next;
            next
        } else {
            1.0
        };
        self.publish_events(&[PipelineTopic::Motion]);
        self.wake_gpu();
        res
    }

    pub fn apply_live2d_expression(&self, expr_id: &str) {
        self.apply_expression_for_revision(None, expr_id);
    }

    pub fn apply_expression_for_revision(&self, revision: Option<u64>, expr_id: &str) -> bool {
        let Some(preset) = EXPRESSION_PRESETS.iter().find(|p| p.id == expr_id) else {
            return false;
        };
        if let Ok(mut guard) = self.scene.lock() {
            if revision.is_some_and(|r| r != guard.live2d.model_revision) {
                return false;
            }
            let before = AuthoringState::capture(&guard);
            // Reset facial expression channels to neutral before applying the new preset.
            if let Some(default_preset) = EXPRESSION_PRESETS.first() {
                for &(k, v) in default_preset.params {
                    guard.live2d.manual_params.set(k, v);
                }
            }
            for &(k, v) in preset.params {
                guard.live2d.manual_params.set(k, v);
            }
            // Re-apply active FX toggles on top of the selected expression.
            let active_fx = guard.live2d.active_fx.clone();
            for fx_id in &active_fx {
                if let Some(fx) = EXPRESSION_FX_PRESETS.iter().find(|f| f.id == fx_id) {
                    for &(k, v) in fx.params {
                        guard.live2d.manual_params.set(k, v);
                    }
                }
            }
            guard.live2d.active_expression = expr_id.to_owned();
            guard.live2d.active_vowel = None;
            self.record_authoring_edit(before, &guard, None);
        }
        self.publish_events(&[PipelineTopic::Parameters]);
        self.wake_gpu();
        true
    }

    pub fn toggle_live2d_fx(&self, fx_id: &str) -> bool {
        let active = if let Ok(mut guard) = self.scene.lock() {
            let before = AuthoringState::capture(&guard);
            let now_active =
                if let Some(pos) = guard.live2d.active_fx.iter().position(|id| id == fx_id) {
                    guard.live2d.active_fx.remove(pos);
                    false
                } else {
                    guard.live2d.active_fx.push(fx_id.to_owned());
                    true
                };
            // Re-evaluate active expression + remaining FX so toggling off restores cleanly.
            let expr_id = guard.live2d.active_expression.clone();
            if let Some(default_preset) = EXPRESSION_PRESETS.first() {
                for &(k, v) in default_preset.params {
                    guard.live2d.manual_params.set(k, v);
                }
            }
            if let Some(preset) = EXPRESSION_PRESETS.iter().find(|p| p.id == expr_id) {
                for &(k, v) in preset.params {
                    guard.live2d.manual_params.set(k, v);
                }
            }
            let active_fx = guard.live2d.active_fx.clone();
            for id in &active_fx {
                if let Some(fx) = EXPRESSION_FX_PRESETS.iter().find(|f| f.id == id) {
                    for &(k, v) in fx.params {
                        guard.live2d.manual_params.set(k, v);
                    }
                }
            }
            self.record_authoring_edit(before, &guard, None);
            now_active
        } else {
            false
        };
        self.publish_events(&[PipelineTopic::Parameters]);
        self.wake_gpu();
        active
    }

    pub fn is_live2d_fx_active(&self, fx_id: &str) -> bool {
        self.scene
            .lock()
            .is_ok_and(|g| g.live2d.active_fx.iter().any(|id| id == fx_id))
    }

    pub fn apply_live2d_vowel(&self, vowel_id: &str) {
        let Some(preset) = VOWEL_PRESETS.iter().find(|p| p.id == vowel_id) else {
            return;
        };
        if let Ok(mut guard) = self.scene.lock() {
            let before = AuthoringState::capture(&guard);
            for &(k, v) in preset.params {
                guard.live2d.manual_params.set(k, v);
            }
            guard.live2d.active_vowel = if vowel_id == "REST" {
                None
            } else {
                Some(vowel_id.to_owned())
            };
            self.record_authoring_edit(before, &guard, None);
        }
        self.publish_events(&[PipelineTopic::Parameters]);
        self.wake_gpu();
    }

    pub fn set_live2d_hand_gesture(&self, is_left: bool, gesture: usize) {
        if let Ok(mut guard) = self.scene.lock() {
            let before = AuthoringState::capture(&guard);
            let g = gesture.min(5);
            if is_left {
                guard.live2d.hand_gesture_l = Some(g);
            } else {
                guard.live2d.hand_gesture_r = Some(g);
            }
            self.record_authoring_edit(before, &guard, None);
        }
        self.publish_events(&[PipelineTopic::Parameters]);
        self.wake_gpu();
    }

    pub fn get_live2d_param(&self, id: &str) -> f32 {
        self.read_live2d_param(id, false)
    }

    /// What the editable Studio preview currently shows, independent of the pet's live pose.
    pub fn get_studio_live2d_param(&self, id: &str) -> f32 {
        self.read_live2d_param(id, true)
    }

    fn read_live2d_param(&self, id: &str, studio: bool) -> f32 {
        self.scene
            .lock()
            .map(|g| {
                if id == "ParamHandLGesture" {
                    return g.live2d.hand_gesture_l.unwrap_or(0) as f32;
                }
                if id == "ParamHandRGesture" {
                    return g.live2d.hand_gesture_r.unwrap_or(0) as f32;
                }
                if g.live2d.tracking_mode.is_manual_pose()
                    || (studio && g.live2d.input_owner == avatar_core::Live2DInputOwner::DesktopPet)
                {
                    g.live2d.manual_params.get_optional(id).unwrap_or_else(|| {
                        g.live2d
                            .layer_tree
                            .parameter_spec(id)
                            .map_or_else(|| g.live2d.manual_params.get(id), |p| p.default)
                    })
                } else {
                    g.live2d.params.get_optional(id).unwrap_or_else(|| {
                        g.live2d
                            .layer_tree
                            .parameter_spec(id)
                            .map_or_else(|| g.live2d.params.get(id), |p| p.default)
                    })
                }
            })
            .unwrap_or(0.0)
    }

    pub fn set_live2d_param(&self, id: &str, value: f32) {
        self.set_parameter_for_revision(None, id, value);
    }

    pub fn reset_live2d_param_group(&self, group: &str) {
        if let Ok(mut guard) = self.scene.lock() {
            let before = AuthoringState::capture(&guard);
            if group == "body" {
                guard.live2d.hand_gesture_l = None;
                guard.live2d.hand_gesture_r = None;
            }
            for def in avatar_core::live2d::PARAM_DEFINITIONS
                .iter()
                .filter(|d| d.group == group && !d.read_only_physics)
            {
                guard.live2d.manual_params.set(def.id, def.default_value);
            }
            self.record_authoring_edit(before, &guard, None);
        }
        self.publish_events(&[PipelineTopic::Parameters]);
        self.wake_gpu();
    }

    pub fn reset_live2d_manual_params(&self) {
        if let Ok(mut guard) = self.scene.lock() {
            let before = AuthoringState::capture(&guard);
            guard.live2d.manual_params = avatar_core::Live2DParams::default();
            let tree = guard.live2d.layer_tree.clone();
            tree.initialize_parameters(&mut guard.live2d.manual_params);
            guard.live2d.active_expression = "default".to_owned();
            guard.live2d.active_vowel = None;
            guard.live2d.active_fx.clear();
            guard.live2d.hand_gesture_l = None;
            guard.live2d.hand_gesture_r = None;
            self.record_authoring_edit(before, &guard, None);
        }
        self.publish_events(&[PipelineTopic::Parameters]);
        self.wake_gpu();
    }

    pub fn physics_config(&self) -> Live2DPhysicsConfig {
        self.scene
            .lock()
            .map(|g| g.live2d.physics.clone())
            .unwrap_or_default()
    }

    pub fn update_physics_config(&self, f: impl FnOnce(&mut Live2DPhysicsConfig)) {
        let Ok(mut guard) = self.scene.lock() else {
            return;
        };
        let mut next = guard.live2d.physics.clone();
        f(&mut next);
        let strengths = [next.head_rebound, next.body_rebound, next.limb_rebound];
        if next == guard.live2d.physics || strengths.iter().any(|v| !(0.0..=1.0).contains(v)) {
            return;
        }
        guard.live2d.physics = next;
        drop(guard);
        self.publish_events(&[PipelineTopic::Physics]);
        self.wake_gpu();
    }

    pub fn toggle_live2d_wireframe(&self) -> bool {
        let res = if let Ok(mut guard) = self.scene.lock() {
            guard.live2d.show_wireframe = !guard.live2d.show_wireframe;
            guard.live2d.show_wireframe
        } else {
            false
        };
        self.publish_events(&[PipelineTopic::RenderOptions]);
        self.wake_gpu();
        res
    }

    pub fn toggle_live2d_head9axis(&self) -> bool {
        let res = if let Ok(mut guard) = self.scene.lock() {
            guard.live2d.head9axis_enabled = !guard.live2d.head9axis_enabled;
            guard.live2d.head9axis_enabled
        } else {
            true
        };
        self.publish_events(&[PipelineTopic::RenderOptions]);
        self.wake_gpu();
        res
    }

    pub fn toggle_live2d_bust(&self) -> bool {
        let res = if let Ok(mut guard) = self.scene.lock() {
            guard.live2d.physics.bust_enabled = !guard.live2d.physics.bust_enabled;
            guard.live2d.physics.bust_enabled
        } else {
            true
        };
        self.publish_events(&[PipelineTopic::Physics]);
        self.wake_gpu();
        res
    }

    pub fn toggle_live2d_breath(&self) -> bool {
        let res = if let Ok(mut guard) = self.scene.lock() {
            guard.live2d.physics.breath_enabled = !guard.live2d.physics.breath_enabled;
            guard.live2d.physics.breath_enabled
        } else {
            true
        };
        self.publish_events(&[PipelineTopic::Physics]);
        self.wake_gpu();
        res
    }

    pub fn toggle_live2d_autoblink(&self) -> bool {
        let res = if let Ok(mut guard) = self.scene.lock() {
            guard.live2d.physics.auto_blink = !guard.live2d.physics.auto_blink;
            guard.live2d.physics.auto_blink
        } else {
            true
        };
        self.publish_events(&[PipelineTopic::Physics]);
        self.wake_gpu();
        res
    }
}
