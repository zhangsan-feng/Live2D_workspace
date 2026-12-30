//! Live2D frame evaluation: source selection, motion, smoothing and physics.
use avatar_core::{
    Live2DMotionPlayer, Live2DParams, Live2DTrackingMode, SceneState,
    live2d::motion::studio_motion_clips,
};
use avatar_physics::Live2DPhysicsEngine;
use avatar_render_pipeline::SharedLive2DRigHandle;

/// Render-thread simulation driver combining cursor tracking, motion playback, and Physics3.
pub struct Live2DRuntimeDriver {
    slot: SharedLive2DRigHandle,
    synced_revision: u64,
    physics: Live2DPhysicsEngine,
    profile: avatar_physics::live2d::rebound::ReboundProfile,
    last_time: Option<f32>,
    rebound: crate::rebound::PoseRebound,
    bone_physics: avatar_physics::bones2d::BonePhysics,
    skeleton_physics: avatar_physics::skeleton2d::SkeletonPhysics,
    skeleton_driver: crate::skeleton2d::SkeletonDriverRuntime,
    filtered_skeleton_params: Live2DParams,
    driven_skeleton_pose: avatar_core::live2d::skeleton2d::SkeletonPose,
    projected_skeleton_pose: avatar_core::live2d::skeleton2d::SkeletonPose,
    motion_player: Live2DMotionPlayer,
    face_turn: avatar_core::live2d::head_turn::FaceTurn,
    yaw_limit: f32,
    smooth_ptr_x: f32,
    smooth_ptr_y: f32,
    smooth_body_x: f32,
    smooth_body_y: f32,
    smooth_eye_x: f32,
    smooth_eye_y: f32,
    smooth_idle_z: f32,
    smooth_idle_x: f32,
    smooth_idle_y: f32,
    smooth_idle_head_z: f32,
    last_motion_idx: usize,
    last_request: u64,
    last_mode: Live2DTrackingMode,
    pose: crate::pose::PoseRuntime,
}

impl Live2DRuntimeDriver {
    pub fn new(slot: SharedLive2DRigHandle) -> Self {
        Self {
            slot,
            synced_revision: 0,
            physics: Live2DPhysicsEngine::new(),
            profile: Default::default(),
            last_time: None,
            rebound: Default::default(),
            bone_physics: Default::default(),
            skeleton_physics: Default::default(),
            skeleton_driver: crate::skeleton2d::SkeletonDriverRuntime::with_pose_filter(),
            filtered_skeleton_params: Live2DParams::default(),
            driven_skeleton_pose: Vec::new(),
            projected_skeleton_pose: Vec::new(),
            motion_player: Live2DMotionPlayer::new(studio_motion_clips()),
            last_request: 0,
            face_turn: Default::default(),
            yaw_limit: 30.0,
            smooth_ptr_x: 0.0,
            smooth_ptr_y: 0.0,
            smooth_body_x: 0.0,
            smooth_body_y: 0.0,
            smooth_eye_x: 0.0,
            smooth_eye_y: 0.0,
            smooth_idle_z: 0.0,
            smooth_idle_x: 0.0,
            smooth_idle_y: 0.0,
            smooth_idle_head_z: 0.0,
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
        self.rebound.reset();
        self.bone_physics = Default::default();
        self.skeleton_physics = Default::default();
        self.skeleton_driver.reset();
        self.pose = Default::default();
        self.smooth_ptr_x = 0.0;
        self.smooth_ptr_y = 0.0;
        self.smooth_body_x = 0.0;
        self.smooth_body_y = 0.0;
        self.smooth_eye_x = 0.0;
        self.smooth_eye_y = 0.0;
        self.smooth_idle_z = 0.0;
        self.smooth_idle_x = 0.0;
        self.smooth_idle_y = 0.0;
        self.smooth_idle_head_z = 0.0;
        if let Some(meta) = &guard.runtime_meta {
            self.physics
                .set_chains(meta.physics.as_deref(), meta.physics_fps);
            self.physics.set_strand_geometry(meta.strand_geometry.clone());
            self.physics.set_hair_tuning(meta.hair_physics);
            self.physics.set_head_range(meta.head_range);
            self.profile = meta.rebound_profile;
            self.motion_player = Live2DMotionPlayer::studio_with_rig(&meta.motions);
            self.yaw_limit = meta.yaw_limit;
            self.face_turn = meta.face_turn.clone();
            self.motion_player.select_clip(0, None);
            self.last_motion_idx = self.motion_player.active_index();
        } else {
            self.physics.set_chains(None, None);
            self.physics.set_strand_geometry(None);
            self.profile = Default::default();
            self.motion_player = Live2DMotionPlayer::new(studio_motion_clips());
            self.yaw_limit = 30.0;
            self.face_turn = Default::default();
            self.motion_player.select_clip(0, None);
            self.last_motion_idx = 0;
        }
    }

    pub fn step(&mut self, dt_secs: f32, scene: &mut SceneState) {
        self.sync_from_slot();

        let dt = dt_secs.clamp(0.0, 0.1);
        let jumped = self
            .last_time
            .is_some_and(|last| last != scene.live2d.elapsed_sec)
            || dt_secs > 0.2;
        if jumped {
            self.physics.reset();
            self.rebound.reset();
        }
        scene.live2d.elapsed_sec += dt;
        self.last_time = Some(scene.live2d.elapsed_sec);
        let t = scene.live2d.elapsed_sec;

        // Sync motion selection & playback speed from UI state.
        let mode = scene.live2d.tracking_mode;
        let mut phys_cfg = scene.live2d.physics.clone();
        phys_cfg.enabled = scene.enable_physics && phys_cfg.enabled;
        let simulate = phys_cfg.enabled && mode != Live2DTrackingMode::Manual;
        let paused = mode == Live2DTrackingMode::Demo && !scene.live2d.motion_playing;
        if dt_secs > 0.2 || !simulate {
            self.rebound.reset();
        }
        let changed_mode = mode != self.last_mode;
        if changed_mode {
            self.physics.reset();
            self.rebound.reset();
            self.pose = Default::default();
            self.last_mode = mode;
        }
        let new_motion = mode == Live2DTrackingMode::Demo
            && (changed_mode
                || scene.live2d.active_motion_index != self.last_motion_idx
                || self.last_request != scene.live2d.motion_request);
        if new_motion {
            self.last_request = scene.live2d.motion_request;
            self.rebound.reset();
            self.physics.reset();
            let idx = scene.live2d.active_motion_index;
            self.motion_player
                .select_clip(idx, Some(&scene.live2d.params));
            self.last_motion_idx = idx;
        }
        self.motion_player.set_speed(scene.live2d.motion_speed);
        self.motion_player.set_playing(scene.live2d.motion_playing);

        let mut next = scene.live2d.manual_params.clone();
        let mut reset_layers = jumped || changed_mode || new_motion;
        let mut pointer_target = None;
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
                let sway_wave = (t * 0.72).sin() * 0.72 + (t * 1.18 + 0.85).sin() * 0.28;
                let idle_turn = (t * 0.46 + 0.4).sin() * 0.65 + (t * 0.89 + 2.1).sin() * 0.35;
                let idle_bob = (t * 1.82).sin() * 0.55 + (t * 0.58 + 1.1).sin() * 0.45;

                let target_x = if let Some(pointer) = pointer {
                    pointer[0].clamp(-1.0, 1.0)
                } else if scene.auto_idle {
                    idle_turn * 0.30
                } else {
                    0.0
                };
                let target_y = if let Some(pointer) = pointer {
                    pointer[1].clamp(-1.0, 1.0)
                } else if scene.auto_idle {
                    (t * 0.41 + 0.6).sin() * 0.16
                } else {
                    0.0
                };
                // 3-tier Live2D follow-through: eyes snap first, head turns next,
                // waist/hips lean smoothly behind with natural weight shift.
                let eye_k = 1.0 - (-dt * 15.5).exp();
                let head_k = 1.0 - (-dt * 6.8).exp();
                let body_k = 1.0 - (-dt * 3.8).exp();
                let shaped_x = (target_x * 0.96).tanh();
                let shaped_y = (target_y * 0.96).tanh();
                self.smooth_ptr_x += (shaped_x - self.smooth_ptr_x) * head_k;
                self.smooth_ptr_y += (shaped_y - self.smooth_ptr_y) * head_k;
                self.smooth_body_x += (shaped_x - self.smooth_body_x) * body_k;
                self.smooth_body_y += (shaped_y - self.smooth_body_y) * body_k;
                self.smooth_eye_x += ((target_x * 1.18).tanh() - self.smooth_eye_x) * eye_k;
                self.smooth_eye_y += ((target_y * 1.18).tanh() - self.smooth_eye_y) * eye_k;

                // Autonomous living body & hip sway (full amplitude while resting,
                // gentler breathing/weight-shift cadence underneath active gaze follow).
                let (raw_idle_z, raw_idle_x, raw_idle_y, raw_idle_hz) = if scene.auto_idle {
                    if pointer.is_some() {
                        (sway_wave * 2.0, idle_turn * 1.8, idle_bob * 1.2, sway_wave * 1.2)
                    } else {
                        (sway_wave * 4.8, idle_turn * 4.5, idle_bob * 2.2, sway_wave * 3.2)
                    }
                } else {
                    (0.0, 0.0, 0.0, 0.0)
                };
                self.smooth_idle_z += (raw_idle_z - self.smooth_idle_z) * body_k;
                self.smooth_idle_x += (raw_idle_x - self.smooth_idle_x) * body_k;
                self.smooth_idle_y += (raw_idle_y - self.smooth_idle_y) * body_k;
                self.smooth_idle_head_z += (raw_idle_hz - self.smooth_idle_head_z) * head_k;

                let cursor_yaw = self.smooth_ptr_x * self.yaw_limit;
                let cursor_pitch = self.smooth_ptr_y * 16.0;
                let cursor_head_roll = self.smooth_ptr_x * 3.6;
                let ax = (next.get("ParamAngleX") + cursor_yaw).clamp(-30.0, 30.0);
                let ay = (next.get("ParamAngleY") - cursor_pitch).clamp(-30.0, 30.0);
                let az = (next.get("ParamAngleZ") + cursor_head_roll + self.smooth_idle_head_z)
                    .clamp(-30.0, 30.0);
                let body_x = (next.get("ParamBodyAngleX")
                    + self.smooth_body_x * 9.5
                    + self.smooth_idle_x)
                    .clamp(-15.0, 15.0);
                let body_y = (next.get("ParamBodyAngleY") - self.smooth_body_y * 5.2
                    + self.smooth_idle_y)
                    .clamp(-10.0, 10.0);
                let body_z = (next.get("ParamBodyAngleZ")
                    + self.smooth_body_x * 4.8
                    + self.smooth_idle_z)
                    .clamp(-12.0, 12.0);
                // Spring targets bypass the cursor low-pass to avoid double lag.
                if simulate {
                    pointer_target = Some((
                        [
                            (next.get("ParamAngleX") + shaped_x * self.yaw_limit).clamp(-30.0, 30.0),
                            (next.get("ParamAngleY") - shaped_y * 16.0).clamp(-30.0, 30.0),
                            (next.get("ParamAngleZ") + shaped_x * 3.6 + self.smooth_idle_head_z)
                                .clamp(-30.0, 30.0),
                        ],
                        [
                            (next.get("ParamBodyAngleX") + shaped_x * 9.5 + self.smooth_idle_x)
                                .clamp(-15.0, 15.0),
                            (next.get("ParamBodyAngleY") - shaped_y * 5.2 + self.smooth_idle_y)
                                .clamp(-10.0, 10.0),
                            (next.get("ParamBodyAngleZ") + shaped_x * 4.8 + self.smooth_idle_z)
                                .clamp(-12.0, 12.0),
                            next.get("ParamBodyPosX"),
                            next.get("ParamBodyPosY"),
                            next.get("ParamBodyPosZ"),
                        ],
                    ));
                }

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
                next.set("ParamBodyAngleX", body_x);
                next.set("ParamBodyAngleY", body_y);
                next.set("ParamBodyAngleZ", body_z);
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
                    let elbow_r =
                        (next.get("ParamElbowR") + 0.08 + (t * 0.68 - 0.35).sin() * 0.055)
                            .clamp(-1.0, 1.0);
                    let elbow_l = (next.get("ParamElbowL") + 0.08 + (t * 0.62 + 1.2).sin() * 0.055)
                        .clamp(-1.0, 1.0);
                    let wrist_r =
                        (next.get("ParamWristR") + (t * 0.85 + 0.5).sin() * 0.09).clamp(-1.0, 1.0);
                    let wrist_l =
                        (next.get("ParamWristL") + (t * 0.81 + 2.1).sin() * 0.09).clamp(-1.0, 1.0);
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
                allow_auto_blink = [true; 2];
            }
            Live2DTrackingMode::Demo => {
                let base = Live2DParams::default();
                let previous = self.motion_player.elapsed_seconds();
                next = self.motion_player.step(if paused { 0. } else { dt }, &base);
                if self.motion_player.elapsed_seconds() < previous {
                    self.rebound.reset();
                    self.physics.on_motion_loop();
                    reset_layers = true;
                }
                scene.live2d.motion_clock = [
                    self.motion_player.elapsed_seconds(),
                    self.motion_player.active_clip().duration,
                ];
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
                allow_auto_blink = self.motion_player.controlled_eyes().map(|owned| !owned);
            }
            Live2DTrackingMode::Pose => {
                let allowed = self.pose.step(
                    &scene.live2d.input,
                    scene.live2d.tracking_settings,
                    dt,
                    &mut next,
                );
                allow_auto_blink = [allowed; 2];
            }
            Live2DTrackingMode::Manual => {
                allow_auto_blink = [false; 2];
            }
        }

        if let Some(gl) = scene.live2d.hand_gesture_l {
            next.set("ParamHandLGesture", gl as f32);
        }
        if let Some(gr) = scene.live2d.hand_gesture_r {
            next.set("ParamHandRGesture", gr as f32);
        }

        // Hair, skeleton and renderer consume a single simulated pose.
        if simulate {
            self.rebound.set_profile(self.profile);
            self.rebound.apply(
                &mut next,
                &phys_cfg,
                if paused { 0. } else { dt },
                pointer_target,
            );
        }
        if self.face_turn.camera_input {
            self.face_turn.camera_to_neck(&mut next);
        }
        next.reset_layers = reset_layers;
        self.physics.set_head_turn(scene.live2d.head9axis_enabled);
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
        let ax = next.get("ParamAngleX");
        let ay = next.get("ParamAngleY");
        let az = next.get("ParamAngleZ");
        let bx = next.get("ParamBodyAngleX");
        let bz = next.get("ParamBodyAngleZ");
        let bpx = next.get("ParamBodyPosX");
        let bpy = next.get("ParamBodyPosY");
        let breath = next.get("ParamBreath");
        let motion = avatar_physics::skeleton2d::SkeletonMotionInput {
            head_angle: (ax * 0.55 + az + bz * 0.45).to_radians(),
            head_shift: [
                ax * 2.2 + bpx * 65.0 + bx * 1.4,
                -ay * 1.8 - bpy * 55.0 - (breath - 0.5) * 8.0,
            ],
            body_angle: (bx * 0.45 + bz).to_radians(),
            body_shift: [bpx * 65.0 + bx * 1.6, -bpy * 55.0 - (breath - 0.5) * 10.0],
            breath,
        };
        let driven = self.skeleton_driver.evaluate(
            &skeleton.skeleton,
            &skeleton.skeleton_authored,
            &next,
            dt,
            &mut self.driven_skeleton_pose,
            &mut self.filtered_skeleton_params,
        );
        let base_pose = if driven {
            if skeleton.skeleton_driven.as_ref() != &self.driven_skeleton_pose {
                std::sync::Arc::make_mut(&mut skeleton.skeleton_driven)
                    .clone_from(&self.driven_skeleton_pose);
            }
            self.driven_skeleton_pose.as_slice()
        } else {
            if !std::sync::Arc::ptr_eq(&skeleton.skeleton_driven, &skeleton.skeleton_authored) {
                skeleton.skeleton_driven = skeleton.skeleton_authored.clone();
            }
            skeleton.skeleton_authored.as_slice()
        };
        let simulated = self.skeleton_physics.step_with_motion(
            &skeleton.skeleton,
            base_pose,
            dt,
            motion,
            phys_cfg.enabled,
        );
        if simulated.is_some() || driven {
            let live = simulated.map_or(base_pose, |pose| pose.as_slice());
            self.projected_skeleton_pose.clear();
            self.projected_skeleton_pose.extend_from_slice(live);
            crate::skeleton2d::project_front_arms(
                &skeleton.skeleton,
                &skeleton.skeleton_authored,
                &self.filtered_skeleton_params,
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
