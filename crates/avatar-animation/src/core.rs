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
    last_node_time: Option<f32>,
    rebound: crate::rebound::PoseRebound,
    bone_physics: avatar_physics::bones2d::BonePhysics,
    skeleton_physics: avatar_physics::skeleton2d::SkeletonPhysics,
    zipzi_physics: avatar_physics::skeleton2d::ZipziPhysicsRuntime,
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
    last_pointer_pos: Option<[f32; 2]>,
    pointer_idle_secs: f32,
    last_motion_idx: usize,
    last_request: u64,
    last_mode: Live2DTrackingMode,
    natural_stand_elapsed: f32,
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
            last_node_time: None,
            rebound: Default::default(),
            bone_physics: Default::default(),
            skeleton_physics: Default::default(),
            zipzi_physics: Default::default(),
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
            last_pointer_pos: None,
            pointer_idle_secs: 0.0,
            last_motion_idx: 0,
            last_mode: Live2DTrackingMode::default(),
            natural_stand_elapsed: 0.0,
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
        self.zipzi_physics.reset();
        self.skeleton_driver.reset();
        self.last_node_time = None;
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
        self.last_pointer_pos = None;
        self.pointer_idle_secs = 0.0;
        self.natural_stand_elapsed = 0.0;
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

        let mode = scene.live2d.tracking_mode;
        let still = mode == Live2DTrackingMode::Still;
        let auto_idle = mode.natural_idle(scene.auto_idle);
        let dt = if still { 0.0 } else { dt_secs.clamp(0.0, 0.1) };
        let jumped = self
            .last_time
            .is_some_and(|last| last != scene.live2d.elapsed_sec)
            || dt_secs > 0.2;
        if jumped {
            self.physics.reset();
            self.rebound.reset();
        }
        scene.live2d.elapsed_sec += dt;
        let duration = scene.live2d.layer_tree.animation_duration();
        let generic = scene.live2d.skeleton.evaluation.generic();
        let seeked = self.last_node_time.is_some_and(|t| (t-scene.live2d.node_animation.time).abs()>1e-4);
        if still {
            scene.live2d.node_animation.playing = false;
        }
        scene.live2d.node_animation.tick(dt, duration);
        let looped = self.last_node_time.is_some_and(|t| scene.live2d.node_animation.time+1e-4<t);
        self.last_node_time = Some(scene.live2d.node_animation.time);
        if generic && (seeked || looped || jumped) {
            self.skeleton_physics = Default::default();
            self.zipzi_physics.reset();
            self.skeleton_driver.reset();
        }
        self.last_time = Some(scene.live2d.elapsed_sec);
        let t = scene.live2d.elapsed_sec;

        // Sync motion selection & playback speed from UI state.
        let mut phys_cfg = scene.live2d.physics.clone();
        phys_cfg.enabled = !still && scene.enable_physics && phys_cfg.enabled;
        if still {
            phys_cfg.breath_enabled = false;
            phys_cfg.auto_blink = false;
            phys_cfg.led_pulse = false;
        }
        let simulate = phys_cfg.enabled && (!mode.is_manual_pose() || auto_idle);
        let paused = mode == Live2DTrackingMode::Demo && !scene.live2d.motion_playing;
        if dt_secs > 0.2 || !simulate {
            self.rebound.reset();
        }
        let changed_mode = mode != self.last_mode;
        if changed_mode {
            self.natural_stand_elapsed = 0.0;
            self.physics.reset();
            self.rebound.reset();
            self.pose = Default::default();
            self.last_pointer_pos = None;
            self.pointer_idle_secs = 0.0;
            if matches!(mode, Live2DTrackingMode::NaturalStand | Live2DTrackingMode::Still)
                || self.last_mode == Live2DTrackingMode::Still
            {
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
            }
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
        let clip_seek = if mode == Live2DTrackingMode::Demo { scene.live2d.motion_seek.take() } else { None };
        if let Some(time) = clip_seek {
            self.motion_player.seek(time);
            self.physics.reset();
            self.rebound.reset();
            self.skeleton_physics = Default::default();
            self.zipzi_physics.reset();
            self.skeleton_driver.reset();
        }
        self.motion_player.set_loop_override(scene.live2d.motion_loop_override);
        self.motion_player.set_speed(scene.live2d.motion_speed);
        self.motion_player.set_playing(scene.live2d.motion_playing);

        let mut next = scene.live2d.manual_params.clone();
        scene.live2d.layer_tree.initialize_parameters(&mut next);
        let mut reset_layers = jumped || changed_mode || new_motion || clip_seek.is_some();
        let mut pointer_target = None;
        let mut natural_node_offsets = None;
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

                // Spine Track-0 (autonomous idle) vs Track-1 (cursor look-at) mixing:
                // when the cursor stops moving inside the window, smoothly yield back to
                // organic idle breathing & sway instead of freezing the character.
                let pointer_moved = match (pointer, self.last_pointer_pos) {
                    (Some(cur), Some(prev)) => {
                        (cur[0] - prev[0]).abs() + (cur[1] - prev[1]).abs() > 0.0025
                    }
                    (Some(_), None) => true,
                    _ => false,
                };
                self.last_pointer_pos = pointer;
                if pointer.is_none() {
                    self.pointer_idle_secs = 4.0;
                } else if pointer_moved {
                    self.pointer_idle_secs = 0.0;
                } else {
                    self.pointer_idle_secs = (self.pointer_idle_secs + dt).min(6.0);
                }
                let cursor_weight = if pointer.is_some() {
                    (1.0 - ((self.pointer_idle_secs - 1.4) / 2.2).clamp(0.0, 1.0))
                        .max(if auto_idle { 0.25 } else { 1.0 })
                } else {
                    0.0
                };
                let idle_weight = if auto_idle {
                    1.0 - cursor_weight * 0.55
                } else {
                    0.0
                };

                let generic_owns_idle =
                    generic && !scene.live2d.skeleton.evaluation.idle.is_empty();
                let legacy_idle = auto_idle && !generic_owns_idle;
                let idle_tx = if legacy_idle { idle_turn * 0.34 } else { 0.0 };
                let idle_ty = if legacy_idle {
                    (t * 0.41 + 0.6).sin() * 0.18
                } else {
                    0.0
                };
                let target_x = if let Some(pointer) = pointer {
                    pointer[0].clamp(-1.0, 1.0) * cursor_weight + idle_tx * (1.0 - cursor_weight)
                } else {
                    idle_tx
                };
                let target_y = if let Some(pointer) = pointer {
                    pointer[1].clamp(-1.0, 1.0) * cursor_weight + idle_ty * (1.0 - cursor_weight)
                } else {
                    idle_ty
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

                // Autonomous living body & hip sway (Spine Track-0 idle cadence, always
                // alive underneath cursor follow and blooming to full range at rest).
                let (raw_idle_z, raw_idle_x, raw_idle_y, raw_idle_hz) = if legacy_idle {
                    (
                        sway_wave * 7.8 * idle_weight,
                        idle_turn * 7.2 * idle_weight,
                        idle_bob * 3.8 * idle_weight,
                        sway_wave * 5.2 * idle_weight,
                    )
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
                if auto_idle && generic_owns_idle {
                    scene
                        .live2d
                        .skeleton
                        .evaluation
                        .apply_idle_scaled(t, idle_weight, &mut next);
                } else if auto_idle {
                    // Keep idle arm/elbow sway strictly in the negative planar FK band
                    // so arms sway smoothly without crossing sagittal forward-lift or
                    // sprite-swap thresholds (`front_arm` / `arm_pose`).
                    let breath_wave = (t * 1.45).sin();
                    let arm_r = (next.get("ParamArmR")
                        - 0.08
                        + (t * 0.72 + 0.3).sin() * 0.055
                        + breath_wave * 0.020)
                        .clamp(-1.0, 1.0);
                    let arm_l = (next.get("ParamArmL")
                        - 0.08
                        + (t * 0.66 + 1.85).sin() * 0.055
                        + breath_wave * 0.020)
                        .clamp(-1.0, 1.0);
                    let elbow_r =
                        (next.get("ParamElbowR") - 0.06 + (t * 0.72 - 0.45).sin() * 0.045)
                            .clamp(-1.0, 1.0);
                    let elbow_l = (next.get("ParamElbowL") - 0.06 + (t * 0.66 + 1.1).sin() * 0.045)
                        .clamp(-1.0, 1.0);
                    let wrist_r =
                        (next.get("ParamWristR") + (t * 0.88 + 0.5).sin() * 0.12).clamp(-1.0, 1.0);
                    let wrist_l =
                        (next.get("ParamWristL") + (t * 0.84 + 2.1).sin() * 0.12).clamp(-1.0, 1.0);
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
                let mut base = Live2DParams::default();
                scene.live2d.layer_tree.initialize_parameters(&mut base);
                let previous = self.motion_player.elapsed_seconds();
                next = self.motion_player.step(if paused { 0. } else { dt }, &base);
                if self.motion_player.elapsed_seconds() < previous {
                    self.rebound.reset();
                    self.physics.on_motion_loop();
                    reset_layers = true;
                }
                scene.live2d.motion_playing = self.motion_player.is_playing();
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
            Live2DTrackingMode::Still => {
                allow_auto_blink = [false; 2];
            }
            Live2DTrackingMode::NaturalStand => {
                // Authored node parameters are the base pose, not a replacement for idle.
                if duration > 0.0 {
                    natural_node_offsets = Some(scene.live2d.layer_tree.animation_inputs(
                        scene.live2d.node_animation.time, &mut next, &scene.live2d.skeleton,
                    ));
                }
                self.natural_stand_elapsed += dt;
                if scene.live2d.skeleton.evaluation.generic() {
                    let idle = &scene.live2d.natural_stand;
                    let fade=(self.natural_stand_elapsed/0.6).clamp(0.0,1.0);
                    scene.live2d.skeleton.evaluation.apply_idle_scaled(self.natural_stand_elapsed*idle.speed.clamp(0.25,3.0),idle.strength*fade*fade*(3.0-2.0*fade), &mut next);
                } else {
                    scene.live2d.natural_stand.apply(self.natural_stand_elapsed, &mut next);
                }
                allow_auto_blink = [true; 2];
            }
            Live2DTrackingMode::Manual => {
                if auto_idle && scene.live2d.skeleton.evaluation.generic() {
                    scene.live2d.skeleton.evaluation.apply_idle(t, &mut next);
                    allow_auto_blink = [scene.live2d.skeleton.evaluation.auto_blink.enabled; 2];
                } else if auto_idle {
                    // Pure Spine 2D autonomous idle mode (no cursor tracking):
                    // organic breathing cadence, S-curve hip/waist sway, gentle head micro-motion,
                    // and phase-staggered arm/elbow/wrist sway layered atop manual base params.
                    let sway_wave = (t * 0.72).sin() * 0.72 + (t * 1.18 + 0.85).sin() * 0.28;
                    let idle_turn = (t * 0.46 + 0.4).sin() * 0.65 + (t * 0.89 + 2.1).sin() * 0.35;
                    let idle_bob = (t * 1.82).sin() * 0.55 + (t * 0.58 + 1.1).sin() * 0.45;
                    let head_k = 1.0 - (-dt * 6.8).exp();
                    let body_k = 1.0 - (-dt * 3.8).exp();
                    self.smooth_idle_z += (sway_wave * 7.8 - self.smooth_idle_z) * body_k;
                    self.smooth_idle_x += (idle_turn * 7.2 - self.smooth_idle_x) * body_k;
                    self.smooth_idle_y += (idle_bob * 3.8 - self.smooth_idle_y) * body_k;
                    self.smooth_idle_head_z += (sway_wave * 5.2 - self.smooth_idle_head_z) * head_k;
                    self.smooth_ptr_x += (idle_turn * 0.34 - self.smooth_ptr_x) * head_k;
                    self.smooth_ptr_y +=
                        ((t * 0.41 + 0.6).sin() * 0.18 - self.smooth_ptr_y) * head_k;

                    let ax = (next.get("ParamAngleX") + self.smooth_ptr_x * self.yaw_limit)
                        .clamp(-30.0, 30.0);
                    let ay =
                        (next.get("ParamAngleY") - self.smooth_ptr_y * 16.0).clamp(-30.0, 30.0);
                    let az = (next.get("ParamAngleZ") + self.smooth_idle_head_z).clamp(-30.0, 30.0);
                    let bx = (next.get("ParamBodyAngleX") + self.smooth_idle_x).clamp(-15.0, 15.0);
                    let by = (next.get("ParamBodyAngleY") + self.smooth_idle_y).clamp(-10.0, 10.0);
                    let bz = (next.get("ParamBodyAngleZ") + self.smooth_idle_z).clamp(-12.0, 12.0);
                    next.set("ParamAngleX", ax);
                    next.set("ParamAngleY", ay);
                    next.set("ParamAngleZ", az);
                    next.set("ParamBodyAngleX", bx);
                    next.set("ParamBodyAngleY", by);
                    next.set("ParamBodyAngleZ", bz);

                    // Keep idle arm/elbow sway strictly in the negative planar FK band
                    // so arms sway smoothly without crossing sagittal forward-lift or
                    // sprite-swap thresholds (`front_arm` / `arm_pose`).
                    let breath_wave = (t * 1.45).sin();
                    let arm_r = (next.get("ParamArmR")
                        - 0.08
                        + (t * 0.72 + 0.3).sin() * 0.055
                        + breath_wave * 0.020)
                        .clamp(-1.0, 1.0);
                    let arm_l = (next.get("ParamArmL")
                        - 0.08
                        + (t * 0.66 + 1.85).sin() * 0.055
                        + breath_wave * 0.020)
                        .clamp(-1.0, 1.0);
                    let elbow_r =
                        (next.get("ParamElbowR") - 0.06 + (t * 0.72 - 0.45).sin() * 0.045)
                            .clamp(-1.0, 1.0);
                    let elbow_l = (next.get("ParamElbowL") - 0.06 + (t * 0.66 + 1.1).sin() * 0.045)
                        .clamp(-1.0, 1.0);
                    let wrist_r =
                        (next.get("ParamWristR") + (t * 0.88 + 0.5).sin() * 0.12).clamp(-1.0, 1.0);
                    let wrist_l =
                        (next.get("ParamWristL") + (t * 0.84 + 2.1).sin() * 0.12).clamp(-1.0, 1.0);
                    next.set("ParamArmR", arm_r);
                    next.set("ParamArmL", arm_l);
                    next.set("ParamElbowR", elbow_r);
                    next.set("ParamElbowL", elbow_l);
                    next.set("ParamWristR", wrist_r);
                    next.set("ParamWristL", wrist_l);
                    allow_auto_blink = [true; 2];
                } else {
                    allow_auto_blink = [false; 2];
                }
            }
        }

        if let Some(gl) = scene.live2d.hand_gesture_l {
            next.set("ParamHandLGesture", gl as f32);
        }
        if let Some(gr) = scene.live2d.hand_gesture_r {
            next.set("ParamHandRGesture", gr as f32);
        }

        // Hair, skeleton and renderer consume a single simulated pose.
        let hybrid_25d = generic && scene.live2d.skeleton.evaluation.volumetric_25d;
        if simulate && (!generic || hybrid_25d) {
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
        // Node parameter tracks overlay the already mixed tracking/motion input;
        // secondary physics and parameter-driven FK consume the same final values.
        let node_bone_offsets = if let Some(offsets) = natural_node_offsets {
            offsets
        } else if duration > 0.0 {
            scene.live2d.layer_tree.animation_inputs(scene.live2d.node_animation.time,&mut next,&scene.live2d.skeleton)
        } else { Default::default() };
        next.reset_layers = reset_layers;
        if !generic || hybrid_25d || scene.live2d.skeleton.evaluation.parameter_physics {
            self.physics.set_head_turn(scene.live2d.head9axis_enabled);
            self.physics.update(dt, &mut next, &phys_cfg, allow_auto_blink);
        } else if phys_cfg.auto_blink && scene.live2d.skeleton.evaluation.auto_blink.enabled {
            let blink_cfg = &scene.live2d.skeleton.evaluation.auto_blink;
            let factors = blink_cfg.sample_factors(t);
            if allow_auto_blink[0] && factors[0] < 1.0 {
                let v = next.get(&blink_cfg.left_param);
                next.set(&blink_cfg.left_param, v * factors[0]);
            }
            if allow_auto_blink[1] && factors[1] < 1.0 {
                let v = next.get(&blink_cfg.right_param);
                next.set(&blink_cfg.right_param, v * factors[1]);
            }
        }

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
        let driven = self.skeleton_driver.evaluate_with_animation(
            &skeleton.skeleton,
            &skeleton.skeleton_authored,
            &next,
            &node_bone_offsets,
            if phys_cfg.enabled && !paused && !(generic && seeked) { dt } else { 0.0 },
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
        let sim_dt = if generic && (seeked || paused) { 0.0 } else { dt };
        let simulated = self.skeleton_physics.step_with_motion(
            &skeleton.skeleton,
            base_pose,
            sim_dt,
            motion,
            phys_cfg.enabled,
        );
        if simulated.is_some() || driven {
            let live = simulated.map_or(base_pose, |pose| pose.as_slice());
            self.projected_skeleton_pose.clear();
            self.projected_skeleton_pose.extend_from_slice(live);
            if skeleton.skeleton.evaluation.generic() {
                if !phys_cfg.enabled {
                    self.zipzi_physics.reset();
                } else {
                    self.zipzi_physics.advance_clock(sim_dt);
                }
                let run_phys = phys_cfg.enabled && !paused && !seeked;
                crate::skeleton2d::solve_stage_with_physics(
                    &skeleton.skeleton,
                    &next,
                    &node_bone_offsets,
                    avatar_core::live2d::skeleton2d::ConstraintStage::Physics,
                    &mut self.projected_skeleton_pose,
                    Some(&mut self.zipzi_physics),
                    run_phys,
                );
                crate::skeleton2d::solve_stage_with_physics(
                    &skeleton.skeleton,
                    &next,
                    &node_bone_offsets,
                    avatar_core::live2d::skeleton2d::ConstraintStage::AfterPhysics,
                    &mut self.projected_skeleton_pose,
                    Some(&mut self.zipzi_physics),
                    run_phys,
                );
            } else { crate::skeleton2d::project_front_arms(
                &skeleton.skeleton,
                &skeleton.skeleton_authored,
                &self.filtered_skeleton_params,
                &mut self.projected_skeleton_pose,
            ); }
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
