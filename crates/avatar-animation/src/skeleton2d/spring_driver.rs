//! Second-order spring dynamics for active parameter-driven 2D skeleton bones
//! (arms, legs, torso, pupils), delivering smooth follow-through and elastic overshoot.
use std::f32::consts::PI;
use std::sync::Arc;

use avatar_core::live2d::{params::Live2DParams, skeleton2d::*};

use super::{arm_constraints, arm_ik};

#[derive(Debug, Clone, Copy, Default)]
struct SecondOrderState {
    y: f32,
    yd: f32,
    prev_x: f32,
    initialized: bool,
}

impl SecondOrderState {
    fn step(&mut self, x: f32, dt: f32, freq_hz: f32, damping: f32, response: f32) -> f32 {
        if !self.initialized || dt <= 1e-6 || freq_hz <= 1e-4 {
            self.y = x;
            self.yd = 0.0;
            self.prev_x = x;
            self.initialized = true;
            return x;
        }
        let dt = dt.clamp(1.0 / 240.0, 0.05);
        let f = freq_hz.clamp(0.5, 30.0);
        let z = damping.clamp(0.1, 3.0);
        let r = response.clamp(-2.0, 3.0);

        let w = 2.0 * PI * f;
        let k1 = z / (PI * f);
        let k2 = 1.0 / (w * w);
        let k3 = (r * z) / w;

        let xd = (x - self.prev_x) / dt;
        self.prev_x = x;

        // Stability-clamped semi-implicit integration (never diverges at low FPS).
        let k2_stable = k2.max(dt * dt * 0.5 + dt * k1 * 0.5).max(dt * k1);

        self.y += dt * self.yd;
        let ydd = (x + k3 * xd - self.y - k1 * self.yd) / k2_stable;
        self.yd += dt * ydd;

        if !self.y.is_finite() || !self.yd.is_finite() {
            self.y = x;
            self.yd = 0.0;
        } else {
            self.y = self.y.clamp(-1.5, 1.5);
        }
        self.y
    }
}

/// Stateful per-bone second-order spring evaluator for parameter-driven skeleton poses.
#[derive(Default)]
pub struct SkeletonDriverRuntime {
    pose_filtered: bool,
    rig: Arc<SkeletonRig>,
    states: Vec<SecondOrderState>,
    finger_fans: Vec<SecondOrderState>,
    extra_states: Vec<Vec<SecondOrderState>>,
}

impl SkeletonDriverRuntime {
    pub(crate) fn with_pose_filter() -> Self {
        Self {
            pose_filtered: true,
            ..Self::default()
        }
    }

    pub fn reset(&mut self) {
        self.states.clear();
        self.finger_fans.clear();
        self.extra_states.clear();
    }

    /// Evaluates driven bone transforms with per-bone second-order spring dynamics.
    /// Writes spring-filtered parameter values into `filtered_params` so downstream
    /// sagittal arm projection (`project_front_arms`) shares the same elastic follow-through.
    /// Returns `true` when `out` was populated (at least one bone has a driver).
    pub fn evaluate(
        &mut self, rig: &Arc<SkeletonRig>, authored: &[BoneTransform], params: &Live2DParams,
        dt: f32, out: &mut SkeletonPose, filtered_params: &mut Live2DParams,
    ) -> bool {
        self.evaluate_with_animation(rig,authored,params,&RigAnimationInputs::default(),dt,out,filtered_params)
    }

    pub fn evaluate_with_node_offsets(
        &mut self,
        rig: &Arc<SkeletonRig>,
        authored: &[BoneTransform],
        params: &Live2DParams,
        node_bone_offsets: &[f32],
        dt: f32,
        out: &mut SkeletonPose,
        filtered_params: &mut Live2DParams,
    ) -> bool {
        let mut inputs = RigAnimationInputs::default();
        for (bone, offset) in inputs.bones.iter_mut().zip(node_bone_offsets) { bone.rotation = *offset; }
        self.evaluate_with_animation(rig, authored, params, &inputs, dt, out, filtered_params)
    }

    pub fn evaluate_with_animation(
        &mut self,
        rig: &Arc<SkeletonRig>,
        authored: &[BoneTransform],
        params: &Live2DParams,
        animation: &RigAnimationInputs,
        dt: f32,
        out: &mut SkeletonPose,
        filtered_params: &mut Live2DParams,
    ) -> bool {
        *filtered_params = params.clone();
        let generic = rig.evaluation.generic();
        if (!generic && !rig.has_param_drivers() && !animation.has_bone_channels(rig)) || authored.len() != rig.bones.len() {
            return false;
        }
        let n = rig.bones.len();
        if !Arc::ptr_eq(&self.rig, rig) || self.states.len() != n {
            self.rig = rig.clone();
            self.states = vec![SecondOrderState::default(); n];
            self.finger_fans = vec![SecondOrderState::default(); n];
            self.extra_states = rig
                .bones
                .iter()
                .map(|b| vec![SecondOrderState::default(); b.extra_drivers.len()])
                .collect();
        }

        let mut angles = [0.0f32; MAX_TREE_BONES];
        let mut translations = [[0.0f32; 2]; MAX_TREE_BONES];
        let mut scales = [[1.0f32; 2]; MAX_TREE_BONES];

        for (i, bone) in rig.bones.iter().enumerate() {
            let base = if generic { bone.rotation } else { authored[i].angle - bone.parent.map_or(0.0, |p| authored[p].angle) };
            let channels = animation.bones[i];
            let mut tr = add(bone.translation, channels.translation);
            let mut sc = [bone.scale[0] * channels.scale[0], bone.scale[1] * channels.scale[1]];
            let mut delta = 0.0f32;
            if let Some(driver) = &bone.driver {
                let raw = if generic { rig.evaluation.driver_value(&driver.param, params) } else { driver_value(bone, driver, params) };
                let already_filtered = !generic && self.pose_filtered
                    && crate::rebound::managed(&driver.param)
                    && !is_body_driver_param(&driver.param);
                let val = if !already_filtered && driver.has_spring() && dt > 0.0 {
                    let filtered = self.states[i].step(
                        raw,
                        dt,
                        driver.spring_freq,
                        driver.spring_damping,
                        driver.spring_response,
                    );
                    if !generic && !is_body_driver_param(&driver.param) {
                        filtered_params.set(&driver.param, filtered.clamp(-1.0, 1.0));
                    }
                    filtered
                } else {
                    self.states[i].initialized = false;
                    raw
                };
                let d_tr = driver.eval_translation(val);
                let d_sc = driver.eval_scale(val);
                tr = add(tr, d_tr);
                sc = [sc[0] * d_sc[0], sc[1] * d_sc[1]];
                let fan = if generic { 0.0 } else { finger_spread(rig, bone, params) };
                let fan = if driver.has_spring() {
                    self.finger_fans[i].step(
                        fan,
                        dt,
                        driver.spring_freq,
                        driver.spring_damping,
                        driver.spring_response,
                    )
                } else {
                    fan
                };
                delta += driver.eval(val) + fan;
            }
            for (j, driver) in bone.extra_drivers.iter().enumerate() {
                let raw = if generic { rig.evaluation.driver_value(&driver.param, params) } else { driver_value(bone, driver, params) };
                let state = &mut self.extra_states[i][j];
                let val = if driver.has_spring() && dt > 0.0 {
                    state.step(
                        raw,
                        dt,
                        driver.spring_freq,
                        driver.spring_damping,
                        driver.spring_response,
                    )
                } else {
                    state.initialized = false;
                    raw
                };
                let d_tr = driver.eval_translation(val);
                let d_sc = driver.eval_scale(val);
                tr = add(tr, d_tr);
                sc = [sc[0] * d_sc[0], sc[1] * d_sc[1]];
                delta += driver.eval(val);
            }
            angles[i] = if generic { bone.clamp(base + delta + channels.rotation) } else { arm_constraints::constrain_driver(rig, i, base, delta + channels.rotation) };
            translations[i] = tr;
            scales[i] = sc;
        }

        let angles = &mut angles[..n];
        let translations = &translations[..n];
        let scales = &scales[..n];
        forward_extended(rig, angles, translations, scales, out);
        if generic {
            super::solve_stage(rig, params, animation, ConstraintStage::BeforePhysics, out);
            return true;
        }
        for target in &rig.ik {
            arm_ik::solve_wrist(rig, target, angles, out);
        }
        true
    }
}
