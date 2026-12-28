//! Live2D frame evaluation: source selection, motion, smoothing and physics.
use avatar_core::{
    Live2DMotionPlayer, Live2DParams, Live2DTrackingMode, SceneState, live2d::builtin_motion_clips,
};
use avatar_physics::Live2DPhysicsEngine;
use avatar_render_pipeline::SharedLive2DRigHandle;

/// Render-thread simulation driver combining cursor tracking, motion playback, and Physics3.
pub struct Live2DRuntimeDriver {
    slot: SharedLive2DRigHandle,
    synced_revision: u64,
    physics: Live2DPhysicsEngine,
    bone_physics: avatar_physics::bones2d::BonePhysics,
    skeleton_physics: avatar_physics::skeleton2d::SkeletonPhysics,
    driven_skeleton_pose: avatar_core::live2d::skeleton2d::SkeletonPose,
    projected_skeleton_pose: avatar_core::live2d::skeleton2d::SkeletonPose,
    motion_player: Live2DMotionPlayer,
    yaw_limit: f32,
    smooth_ptr_x: f32,
    smooth_ptr_y: f32,
    smooth_eye_x: f32,
    smooth_eye_y: f32,
    smooth_idle_roll: f32,
    last_motion_idx: usize,
    last_mode: Live2DTrackingMode,
    pose: crate::pose::PoseRuntime,
}

impl Live2DRuntimeDriver {
    pub fn new(slot: SharedLive2DRigHandle) -> Self {
        Self {
            slot,
            synced_revision: 0,
            physics: Live2DPhysicsEngine::new(),
            bone_physics: Default::default(),
            skeleton_physics: Default::default(),
            driven_skeleton_pose: Vec::new(),
            projected_skeleton_pose: Vec::new(),
            motion_player: Live2DMotionPlayer::new(builtin_motion_clips()),
            yaw_limit: 30.0,
            smooth_ptr_x: 0.0,
            smooth_ptr_y: 0.0,
            smooth_eye_x: 0.0,
            smooth_eye_y: 0.0,
            smooth_idle_roll: 0.0,
            last_motion_idx: 0,
            last_mode: Live2DTrackingMode::Cursor,
            pose: Default::default(),
        }
    }

    fn sync_from_slot(&mut self) {
        let Ok(guard) = self.slot.lock() else { return };
        if guard.revision == self.synced_revision {
            return;
        }
        self.synced_revision = guard.revision;
        self.bone_physics = Default::default();
        self.skeleton_physics = Default::default();
        self.pose = Default::default();
        self.smooth_ptr_x = 0.0;
        self.smooth_ptr_y = 0.0;
        self.smooth_eye_x = 0.0;
        self.smooth_eye_y = 0.0;
        self.smooth_idle_roll = 0.0;
        if let Some(meta) = &guard.runtime_meta {
            self.physics
                .set_chains(meta.physics.as_deref(), meta.physics_fps);
            self.physics.set_hair_tuning(meta.hair_physics);
            self.physics.set_head_range(meta.head_range);
            self.yaw_limit = meta.yaw_limit;
            self.motion_player.set_clips_with_rig(&meta.motions);
            self.last_motion_idx = self.motion_player.active_index();
        } else {
            self.physics.set_chains(None, None);
            self.yaw_limit = 30.0;
            self.motion_player = Live2DMotionPlayer::new(builtin_motion_clips());
            self.last_motion_idx = 0;
        }
    }

    pub fn step(&mut self, dt_secs: f32, scene: &mut SceneState) {
        self.sync_from_slot();

        let dt = dt_secs.clamp(0.0, 0.1);
        scene.live2d.elapsed_sec += dt;
        let t = scene.live2d.elapsed_sec;

        // Sync motion selection & playback speed from UI state.
        let mode = scene.live2d.tracking_mode;
        if mode != self.last_mode {
            self.pose = Default::default();
            if mode == Live2DTrackingMode::Demo {
                let idx = scene.live2d.active_motion_index;
                self.motion_player
                    .select_clip(idx, Some(&scene.live2d.params));
                self.last_motion_idx = idx;
            }
            self.last_mode = mode;
        }
        if scene.live2d.active_motion_index != self.last_motion_idx {
            let idx = scene.live2d.active_motion_index;
            self.motion_player
                .select_clip(idx, Some(&scene.live2d.params));
            self.last_motion_idx = idx;
        }
        self.motion_player.set_speed(scene.live2d.motion_speed);
        self.motion_player.set_playing(scene.live2d.motion_playing);

        let mut next = scene.live2d.manual_params.clone();
        let allow_auto_blink;

        match mode {
            Live2DTrackingMode::Cursor | Live2DTrackingMode::SystemInput => {
                let pointer = if mode == Live2DTrackingMode::SystemInput {
                    scene.live2d.input.system.pointer
                } else {
                    scene
                        .live2d
                        .pointer_active
                        .then_some(scene.live2d.pointer_norm)
                };
                let target_x = if let Some(pointer) = pointer {
                    pointer[0].clamp(-1.0, 1.0)
                } else if scene.auto_idle {
                    (t * 0.52).sin() * 0.24
                } else {
                    0.0
                };
                let target_y = if let Some(pointer) = pointer {
                    pointer[1].clamp(-1.0, 1.0)
                } else if scene.auto_idle {
                    (t * 0.37 + 0.6).sin() * 0.14
                } else {
                    0.0
                };
                // Eyes react first; head follows with a gentler, frame-rate independent response.
                let head_k = 1.0 - (-dt * 6.8).exp();
                let eye_k = 1.0 - (-dt * 15.5).exp();
                self.smooth_ptr_x += ((target_x * 0.96).tanh() - self.smooth_ptr_x) * head_k;
                self.smooth_ptr_y += ((target_y * 0.96).tanh() - self.smooth_ptr_y) * head_k;
                self.smooth_eye_x += ((target_x * 1.18).tanh() - self.smooth_eye_x) * eye_k;
                self.smooth_eye_y += ((target_y * 1.18).tanh() - self.smooth_eye_y) * eye_k;

                // Looking sideways should primarily be yaw, not a roll of the
                // entire head and torso. Only a tiny resting sway remains.
                let idle_sway = if scene.auto_idle && pointer.is_none() {
                    (t * 0.65).sin()
                } else {
                    0.0
                };
                self.smooth_idle_roll += (idle_sway - self.smooth_idle_roll) * head_k;
                let idle_sway = self.smooth_idle_roll;
                let cursor_yaw = self.smooth_ptr_x * self.yaw_limit;
                let cursor_pitch = self.smooth_ptr_y * 16.0;
                let ax = (next.get("ParamAngleX") + cursor_yaw).clamp(-30.0, 30.0);
                let ay = (next.get("ParamAngleY") - cursor_pitch).clamp(-30.0, 30.0);
                let az = (next.get("ParamAngleZ") + idle_sway * 0.65).clamp(-30.0, 30.0);

                // The eye leads the movement; after the head catches up it only
                // supplies the remaining gaze offset instead of doubling the turn.
                // Use the actual automatic head contribution, not manual pose offsets.
                let eye_x = self.smooth_eye_x * 0.96 - (ax - next.get("ParamAngleX")) / 30.0 * 0.80;
                let eye_y = self.smooth_eye_y * 0.88 + (ay - next.get("ParamAngleY")) / 16.0 * 0.60;

                next.set("ParamAngleX", ax);
                next.set("ParamAngleY", ay);
                next.set("ParamAngleZ", az);
                next.set(
                    "ParamEyeBallX",
                    (next.get("ParamEyeBallX") + eye_x).clamp(-1.0, 1.0),
                );
                next.set(
                    "ParamEyeBallY",
                    (next.get("ParamEyeBallY") - eye_y).clamp(-1.0, 1.0),
                );
                next.set(
                    "ParamBodyAngleX",
                    (next.get("ParamBodyAngleX") + self.smooth_ptr_x * 4.0).clamp(-15.0, 15.0),
                );
                next.set(
                    "ParamBodyAngleY",
                    (next.get("ParamBodyAngleY") - self.smooth_ptr_y * 2.0).clamp(-10.0, 10.0),
                );
                next.set(
                    "ParamBodyAngleZ",
                    (next.get("ParamBodyAngleZ") + idle_sway * 0.25).clamp(-12.0, 12.0),
                );
                if scene.auto_idle {
                    let breath_wave = (t * 1.15).sin();
                    let arm_r = (next.get("ParamArmR")
                        + 0.045
                        + (t * 0.68 + 0.3).sin() * 0.045
                        + breath_wave * 0.02)
                        .clamp(-1.0, 1.0);
                    let arm_l = (next.get("ParamArmL")
                        + 0.045
                        + (t * 0.62 + 1.85).sin() * 0.045
                        + breath_wave * 0.02)
                        .clamp(-1.0, 1.0);
                    let elbow_r = (next.get("ParamElbowR")
                        + 0.08
                        + (t * 0.68 - 0.35).sin() * 0.055)
                        .clamp(-1.0, 1.0);
                    let elbow_l = (next.get("ParamElbowL")
                        + 0.08
                        + (t * 0.62 + 1.2).sin() * 0.055)
                        .clamp(-1.0, 1.0);
                    let wrist_r = (next.get("ParamWristR") + (t * 0.85 + 0.5).sin() * 0.09)
                        .clamp(-1.0, 1.0);
                    let wrist_l = (next.get("ParamWristL") + (t * 0.81 + 2.1).sin() * 0.09)
                        .clamp(-1.0, 1.0);
                    next.set("ParamArmR", arm_r);
                    next.set("ParamArmL", arm_l);
                    next.set("ParamElbowR", elbow_r);
                    next.set("ParamElbowL", elbow_l);
                    next.set("ParamWristR", wrist_r);
                    next.set("ParamWristL", wrist_l);
                }
                if mode == Live2DTrackingMode::SystemInput {
                    let input = scene.live2d.input.system;
                    if input.keyboard_active {
                        next.set("ParamArmL", 0.45);
                        next.set("ParamElbowL", 0.55);
                        next.set("ParamWristL", 0.25);
                    }
                    if input.mouse_pressed {
                        next.set("ParamArmR", 0.45);
                        next.set("ParamElbowR", 0.55);
                        next.set("ParamWristR", 0.25);
                    }
                }
                allow_auto_blink = true;
            }
            Live2DTrackingMode::Demo => {
                let base = Live2DParams::default();
                next = self.motion_player.step(dt, &base);
                // Preserve user's explicit vowel if selected.
                if scene.live2d.active_vowel.is_some() {
                    for pid in [
                        "ParamMouthOpenY",
                        "ParamMouthForm",
                        "ParamMouthFunnel",
                        "ParamMouthPucker",
                        "ParamMouthX",
                    ] {
                        next.set(pid, scene.live2d.manual_params.get(pid));
                    }
                }
                allow_auto_blink = !self.motion_player.is_playing();
            }
            Live2DTrackingMode::Pose => {
                allow_auto_blink = self.pose.step(
                    &scene.live2d.input,
                    scene.live2d.tracking_settings,
                    dt,
                    &mut next,
                );
            }
            Live2DTrackingMode::Manual => {
                allow_auto_blink = false;
            }
        }

        if let Some(gl) = scene.live2d.hand_gesture_l {
            next.set("ParamHandLGesture", gl as f32);
        }
        if let Some(gr) = scene.live2d.hand_gesture_r {
            next.set("ParamHandRGesture", gr as f32);
        }

        // Sync global enable_physics toggle with Live2D physics config.
        let mut phys_cfg = scene.live2d.physics.clone();
        phys_cfg.enabled = scene.enable_physics && scene.live2d.physics.enabled;
        self.physics
            .update(dt, &mut next, &phys_cfg, allow_auto_blink);

        self.bone_physics.step(
            &scene.live2d.bones,
            dt,
            (next.get("ParamAngleX") + next.get("ParamBodyAngleX") + next.get("ParamAngleZ"))
                .to_radians(),
            phys_cfg.enabled,
            &mut scene.live2d.bone_pose,
        );
        let skeleton = &mut scene.live2d;
        let head =
            (next.get("ParamAngleX") + next.get("ParamBodyAngleX") + next.get("ParamAngleZ"))
                .to_radians();
        let driven = crate::skeleton2d::evaluate_driven_pose(
            &skeleton.skeleton,
            &skeleton.skeleton_authored,
            &next,
            &mut self.driven_skeleton_pose,
        );
        let base_pose = if driven {
            self.driven_skeleton_pose.as_slice()
        } else {
            skeleton.skeleton_authored.as_slice()
        };
        let simulated = self.skeleton_physics.step(
            &skeleton.skeleton, base_pose, dt, head, phys_cfg.enabled,
        );
        if simulated.is_some() || driven {
            let live = simulated.map_or(base_pose, |pose| pose.as_slice());
            self.projected_skeleton_pose.clear();
            self.projected_skeleton_pose.extend_from_slice(live);
            crate::skeleton2d::project_front_arms(
                &skeleton.skeleton, &skeleton.skeleton_authored, &next,
                &mut self.projected_skeleton_pose,
            );
            if skeleton.skeleton_pose.as_ref() != &self.projected_skeleton_pose {
                std::sync::Arc::make_mut(&mut skeleton.skeleton_pose)
                    .clone_from(&self.projected_skeleton_pose);
            }
        } else {
            skeleton.skeleton_pose = skeleton.skeleton_authored.clone();
        }

        scene.live2d.params = next;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, Mutex};

    #[test]
    fn system_input_and_pose_use_shared_samples() {
        let mut driver = Live2DRuntimeDriver::new(Arc::new(Mutex::new(Default::default())));
        let mut scene = SceneState::default();
        scene.enable_physics = false;
        scene.auto_idle = false;
        scene.live2d.tracking_mode = Live2DTrackingMode::SystemInput;
        scene.live2d.input.system = avatar_core::input::SystemInput {
            pointer: Some([1.0, 0.0]),
            keyboard_active: true,
            mouse_pressed: true,
        };
        driver.step(1.0 / 60.0, &mut scene);
        assert!(scene.live2d.params.get("ParamEyeBallX") > 0.0);
        assert_eq!(scene.live2d.params.get("ParamArmL"), 0.45);
        scene.live2d.tracking_mode = Live2DTrackingMode::Pose;
        scene
            .live2d
            .input
            .set_pose([("ParamAngleZ".to_owned(), 12.0)].into());
        driver.step(1.0 / 60.0, &mut scene);
        assert_eq!(scene.live2d.params.get("ParamAngleZ"), 12.0);
        scene.live2d.input.clear_pose();
        scene.live2d.tracking_settings.hold_pose = false;
        driver.step(1.0 / 60.0, &mut scene);
        assert_eq!(scene.live2d.params.get("ParamAngleZ"), 0.0);
    }

    #[test]
    fn horizontal_gaze_does_not_roll_head_or_torso() {
        let mut driver = Live2DRuntimeDriver::new(Arc::new(Mutex::new(Default::default())));
        let mut scene = SceneState::default();
        scene.enable_physics = false;
        scene.auto_idle = true;
        scene.live2d.pointer_active = true;
        for target in [1.0, -1.0] {
            scene.live2d.pointer_norm = [target, 0.0];
            for _ in 0..120 {
                driver.step(1.0 / 60.0, &mut scene);
            }
            assert!(scene.live2d.params.get("ParamAngleX") * target > 10.0);
            assert!(scene.live2d.params.get("ParamAngleZ").abs() < 0.01);
            assert!(scene.live2d.params.get("ParamBodyAngleZ").abs() < 0.01);
        }
        scene.live2d.manual_params.set("ParamAngleZ", 16.0);
        driver.step(1.0 / 60.0, &mut scene);
        assert_eq!(scene.live2d.params.get("ParamAngleZ"), 16.0);
    }

    #[test]
    fn cursor_tracks_screen_axes_and_settles_after_leaving() {
        let mut driver = Live2DRuntimeDriver::new(Arc::new(Mutex::new(Default::default())));
        let mut scene = SceneState::default();
        scene.auto_idle = false;
        scene.enable_physics = false;
        scene.live2d.pointer_active = true;
        scene.live2d.pointer_norm = [1.0, -1.0];
        driver.step(1.0 / 60.0, &mut scene);
        assert!(scene.live2d.params.get("ParamEyeBallX") > 0.0);
        assert!(scene.live2d.params.get("ParamEyeBallY") > 0.0);
        assert!(scene.live2d.params.get("ParamAngleX") > 0.0);
        assert!(scene.live2d.params.get("ParamAngleY") > 0.0);
        assert!(driver.smooth_eye_x > driver.smooth_ptr_x);
        scene.live2d.pointer_active = false;
        for _ in 0..120 {
            driver.step(1.0 / 60.0, &mut scene);
        }
        assert!(scene.live2d.params.get("ParamEyeBallX").abs() < 0.01);
        assert!(scene.live2d.params.get("ParamAngleY").abs() < 0.01);
    }

    #[test]
    fn steady_cursor_gaze_is_shared_and_does_not_double_head_turn() {
        let mut driver = Live2DRuntimeDriver::new(Arc::new(Mutex::new(Default::default())));
        let mut scene = SceneState::default();
        scene.auto_idle = false;
        scene.enable_physics = false;
        scene.live2d.pointer_active = true;
        for target in [1.0, -1.0] {
            scene.live2d.pointer_norm = [target, target];
            for _ in 0..120 {
                driver.step(1.0 / 60.0, &mut scene);
            }
            let p = &scene.live2d.params;
            assert!(p.get("ParamAngleX") * target > 10.0);
            assert!((0.0..0.4).contains(&(p.get("ParamEyeBallX") * target)));
            assert!((0.0..0.4).contains(&(-p.get("ParamEyeBallY") * target)));
            assert_eq!(p.get("ParamEyeBallDiffX"), 0.0);
            assert_eq!(p.get("ParamEyeBallDiffY"), 0.0);
        }
    }
}
