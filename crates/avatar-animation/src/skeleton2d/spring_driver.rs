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
        let k2_stable = k2
            .max(dt * dt * 0.5 + dt * k1 * 0.5)
            .max(dt * k1);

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
}

impl SkeletonDriverRuntime {
    pub(crate) fn with_pose_filter() -> Self {
        Self { pose_filtered: true, ..Self::default() }
    }

    pub fn reset(&mut self) {
        self.states.clear();
        self.finger_fans.clear();
    }

    /// Evaluates driven bone transforms with per-bone second-order spring dynamics.
    /// Writes spring-filtered parameter values into `filtered_params` so downstream
    /// sagittal arm projection (`project_front_arms`) shares the same elastic follow-through.
    /// Returns `true` when `out` was populated (at least one bone has a driver).
    pub fn evaluate(
        &mut self,
        rig: &Arc<SkeletonRig>,
        authored: &[BoneTransform],
        params: &Live2DParams,
        dt: f32,
        out: &mut SkeletonPose,
        filtered_params: &mut Live2DParams,
    ) -> bool {
        *filtered_params = params.clone();
        if !rig.has_param_drivers() || authored.len() != rig.bones.len() {
            return false;
        }
        let n = rig.bones.len();
        if !Arc::ptr_eq(&self.rig, rig) || self.states.len() != n {
            self.rig = rig.clone();
            self.states = vec![SecondOrderState::default(); n];
            self.finger_fans = vec![SecondOrderState::default(); n];
        }

        let mut angles = [0.0f32; MAX_TREE_BONES];
        let mut translations = [[0.0f32; 2]; MAX_TREE_BONES];
        let mut scales = [[1.0f32; 2]; MAX_TREE_BONES];

        for (i, bone) in rig.bones.iter().enumerate() {
            let base = authored[i].angle - bone.parent.map_or(0.0, |p| authored[p].angle);
            let mut tr = bone.translation;
            let mut sc = bone.scale;
            let mut delta = 0.0f32;
            if let Some(driver) = &bone.driver {
                let raw = driver_value(bone, driver, params);
                let already_filtered = self.pose_filtered && crate::rebound::managed(&driver.param);
                let val = if !already_filtered && driver.has_spring() && dt > 0.0 {
                    let filtered = self.states[i].step(
                        raw,
                        dt,
                        driver.spring_freq,
                        driver.spring_damping,
                        driver.spring_response,
                    );
                    if !is_body_driver_param(&driver.param) {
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
                let fan = finger_spread(rig, bone, params);
                let fan = if driver.has_spring() {
                    self.finger_fans[i].step(
                        fan, dt, driver.spring_freq, driver.spring_damping, driver.spring_response,
                    )
                } else {
                    fan
                };
                delta += driver.eval(val) + fan;
            }
            for driver in &bone.extra_drivers {
                let val = driver_value(bone, driver, params);
                let d_tr = driver.eval_translation(val);
                let d_sc = driver.eval_scale(val);
                tr = add(tr, d_tr);
                sc = [sc[0] * d_sc[0], sc[1] * d_sc[1]];
                delta += driver.eval(val);
            }
            angles[i] = arm_constraints::constrain_driver(rig, i, base, delta);
            translations[i] = tr;
            scales[i] = sc;
        }

        let angles = &mut angles[..n];
        let translations = &translations[..n];
        let scales = &scales[..n];
        forward_extended(rig, angles, translations, scales, out);
        for target in &rig.ik {
            arm_ik::solve_wrist(rig, target, angles, out);
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::skeleton2d::evaluate_ik;

    #[test]
    fn underdamped_spring_driver_overshoots_and_settles_smoothly() {
        let mut rig = SkeletonRig::default();
        let mut upper = TreeBone::new("右上臂".into(), None, [100., 100.], [100., 200.]);
        upper.driver = Some(
            BoneParamDriver::new("ParamArmR", 1.0, -0.4).with_spring(4.5, 0.52, 1.0),
        );
        rig.bones.push(upper);
        let rig = Arc::new(rig);
        let authored = evaluate_ik(&rig);

        let mut runtime = SkeletonDriverRuntime::default();
        let mut params = Live2DParams::default();
        let mut filtered = Live2DParams::default();
        let mut pose = Vec::new();

        // Prime at neutral 0.0
        assert!(runtime.evaluate(&rig, &authored, &params, 1.0 / 60.0, &mut pose, &mut filtered));
        assert!(pose[0].angle.abs() < 1e-4);

        // Step input to 0.7 and track peak overshoot + settled value.
        params.set("ParamArmR", 0.7);
        let mut peak = 0.0f32;
        for _ in 0..120 {
            assert!(runtime.evaluate(
                &rig,
                &authored,
                &params,
                1.0 / 60.0,
                &mut pose,
                &mut filtered
            ));
            peak = peak.max(pose[0].angle);
        }
        assert!(
            peak > 0.73,
            "underdamped spring should overshoot target 0.7, got peak={peak}"
        );
        assert!(
            (pose[0].angle - 0.7).abs() < 0.015,
            "spring should settle back near 0.7, got {}",
            pose[0].angle
        );
    }

    #[test]
    fn translation_and_scale_driver_moves_pupil_bone_with_jelly_overshoot() {
        let mut rig = SkeletonRig::default();
        let mut pupil = TreeBone::new("左瞳孔".into(), None, [200., 200.], [200., 220.]);
        pupil.driver = Some(
            BoneParamDriver::translation("ParamEyeBallX", 14.0, 0.0)
                .with_scale(0.06, -0.05)
                .with_spring(6.5, 0.55, 1.2),
        );
        rig.bones.push(pupil);
        let rig = Arc::new(rig);
        let authored = evaluate_ik(&rig);
        let mut runtime = SkeletonDriverRuntime::default();
        let mut params = Live2DParams::default();
        let mut filtered = Live2DParams::default();
        let mut pose = Vec::new();
        runtime.evaluate(&rig, &authored, &params, 1.0 / 60.0, &mut pose, &mut filtered);

        params.set("ParamEyeBallX", 1.0);
        let mut peak_dx = 0.0f32;
        for _ in 0..90 {
            runtime.evaluate(&rig, &authored, &params, 1.0 / 60.0, &mut pose, &mut filtered);
            peak_dx = peak_dx.max(pose[0].head[0] - 200.0);
        }
        assert!(peak_dx > 14.5, "expected pupil gaze overshoot > 14.5px, got {peak_dx}");
        assert!((pose[0].head[0] - 214.0).abs() < 0.4);
        assert!(pose[0].scale[0] > 1.03 && pose[0].scale[1] < 0.97);
    }
}
