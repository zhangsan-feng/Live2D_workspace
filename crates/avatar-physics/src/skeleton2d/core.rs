//! Fixed-step 2D local-inertia chain springs, axial squash/stretch, 2D jelly bounce,
//! and collision projection for the shared 2D skeleton tree.
use avatar_core::live2d::skeleton2d::*;
use std::sync::Arc;

use super::collision::project_collisions;

const STEP: f32 = 1.0 / 120.0;

/// Per-frame 2D motion signals extracted from Live2D kinematics so each dynamic bone
/// reacts to its own anatomical anchor's linear and angular accelerations.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct SkeletonMotionInput {
    /// Head roll/yaw angular signal in radians.
    pub head_angle: f32,
    /// Head 2D translational shift in canvas pixels.
    pub head_shift: Point,
    /// Body/torso roll/yaw angular signal in radians.
    pub body_angle: f32,
    /// Body/torso 2D translational shift in canvas pixels.
    pub body_shift: Point,
    /// Normalized breathing phase (`0..=1`).
    pub breath: f32,
}

#[derive(Default)]
pub struct SkeletonPhysics {
    rig: Arc<SkeletonRig>,
    topo_order: Vec<usize>,
    effective_anchors: Vec<BoneAnchor>,
    offsets: Vec<f32>,
    velocities: Vec<f32>,
    prev_ang_accel: Vec<f32>,
    stretch_offsets: Vec<f32>,
    stretch_velocities: Vec<f32>,
    jelly_offsets: Vec<Point>,
    jelly_velocities: Vec<Point>,
    angles: Vec<f32>,
    translations: Vec<Point>,
    scales: Vec<Point>,
    pose: SkeletonPose,
    accumulator: f32,
    // Per-anchor & per-bone finite-difference velocity/acceleration tracking
    initialized: bool,
    last_motion: SkeletonMotionInput,
    head_ang_vel: f32,
    body_ang_vel: f32,
    last_heads: Vec<Point>,
    head_vels: Vec<Point>,
    arm_wake_bones: Vec<usize>,
    last_wake_pts: Vec<Point>,
}

impl SkeletonPhysics {
    /// Backwards-compatible scalar entry point; delegates to `step_with_motion`.
    pub fn step(
        &mut self,
        rig: &Arc<SkeletonRig>,
        authored: &[BoneTransform],
        dt: f32,
        head: f32,
        enabled: bool,
    ) -> Option<&SkeletonPose> {
        let motion = SkeletonMotionInput {
            head_angle: head,
            body_angle: head,
            ..Default::default()
        };
        self.step_with_motion(rig, authored, dt, motion, enabled)
    }

    /// Advances all dynamic bones using local 2D joint accelerations, parent-to-child
    /// chain wave coupling, axial squash/stretch springs, and optional 2D jelly springs.
    /// Returns `None` for disabled or static trees.
    pub fn step_with_motion(
        &mut self,
        rig: &Arc<SkeletonRig>,
        authored: &[BoneTransform],
        dt: f32,
        motion: SkeletonMotionInput,
        enabled: bool,
    ) -> Option<&SkeletonPose> {
        if !enabled || !rig.bones.iter().any(|b| b.dynamic) || authored.len() != rig.bones.len() {
            self.reset_state();
            return None;
        }
        let n = rig.bones.len();
        if !Arc::ptr_eq(&self.rig, rig) || self.offsets.len() != n {
            let compatible = self.rig.bones.len() == n
                && self.rig.bones.iter().zip(&rig.bones).all(|(a, b)| {
                    a.parent == b.parent
                        && a.head == b.head
                        && a.tail == b.tail
                        && a.dynamic == b.dynamic
                });
            if !compatible || self.offsets.len() != n {
                self.offsets = vec![0.0; n];
                self.velocities = vec![0.0; n];
                self.prev_ang_accel = vec![0.0; n];
                self.stretch_offsets = vec![0.0; n];
                self.stretch_velocities = vec![0.0; n];
                self.jelly_offsets = vec![[0.0, 0.0]; n];
                self.jelly_velocities = vec![[0.0, 0.0]; n];
                self.accumulator = 0.0;
                self.initialized = false;
            }
            self.rig = rig.clone();
            self.topo_order = compute_topo_order(rig);
            self.effective_anchors = (0..n).map(|i| rig.effective_anchor(i)).collect();
            self.arm_wake_bones = rig
                .bones
                .iter()
                .enumerate()
                .filter_map(|(i, b)| {
                    b.driver
                        .as_ref()
                        .is_some_and(|d| {
                            matches!(
                                d.param.as_str(),
                                "ParamElbowL" | "ParamElbowR" | "ParamWristL" | "ParamWristR"
                            )
                        })
                        .then_some(i)
                })
                .collect();
            self.last_wake_pts.resize(self.arm_wake_bones.len(), [0.0, 0.0]);
            self.angles.resize(n, 0.0);
            self.translations.resize(n, [0.0, 0.0]);
            self.scales.resize(n, [1.0, 1.0]);
            self.last_heads.resize(n, [0.0, 0.0]);
            self.head_vels.resize(n, [0.0, 0.0]);
        }

        let dt = dt.clamp(0.0, 0.1);
        let safe_dt = dt.max(STEP);

        // Compute anchor angular accelerations, per-bone 2D head accelerations,
        // and arm-sweep local wake fields (inspired by remlab's `stepAir` wake).
        let mut head_ang_accel = 0.0f32;
        let mut body_ang_accel = 0.0f32;
        let mut head_accels = [[0.0f32; 2]; MAX_TREE_BONES];
        let mut wakes: [([f32; 2], [f32; 2]); 8] = [([0.0, 0.0], [0.0, 0.0]); 8];
        let wake_count = self.arm_wake_bones.len().min(wakes.len());

        if !self.initialized {
            self.last_motion = motion;
            self.head_ang_vel = 0.0;
            self.body_ang_vel = 0.0;
            for i in 0..n {
                self.last_heads[i] = self.world_head_for(i, authored, motion);
                self.head_vels[i] = [0.0, 0.0];
            }
            for (slot, &bi) in self.arm_wake_bones.iter().take(wake_count).enumerate() {
                let p = authored[bi];
                self.last_wake_pts[slot] = add(mul(p.head, 0.25), mul(p.tail, 0.75));
            }
            self.initialized = true;
        } else {
            let h_vel = (motion.head_angle - self.last_motion.head_angle) / safe_dt;
            let b_vel = (motion.body_angle - self.last_motion.body_angle) / safe_dt;
            head_ang_accel = ((h_vel - self.head_ang_vel) / safe_dt).clamp(-200.0, 200.0);
            body_ang_accel = ((b_vel - self.body_ang_vel) / safe_dt).clamp(-200.0, 200.0);
            self.head_ang_vel = h_vel;
            self.body_ang_vel = b_vel;
            self.last_motion = motion;

            for i in 0..n {
                let cur = self.world_head_for(i, authored, motion);
                let vel = [
                    (cur[0] - self.last_heads[i][0]) / safe_dt,
                    (cur[1] - self.last_heads[i][1]) / safe_dt,
                ];
                let ax = ((vel[0] - self.head_vels[i][0]) / safe_dt).clamp(-18000.0, 18000.0);
                let ay = ((vel[1] - self.head_vels[i][1]) / safe_dt).clamp(-18000.0, 18000.0);
                head_accels[i] = [ax, ay];
                self.last_heads[i] = cur;
                self.head_vels[i] = vel;
            }
            for (slot, &bi) in self.arm_wake_bones.iter().take(wake_count).enumerate() {
                let p = authored[bi];
                let cur = add(mul(p.head, 0.25), mul(p.tail, 0.75));
                let prev = self.last_wake_pts[slot];
                let vx = ((cur[0] - prev[0]) / (safe_dt * 620.0)).tanh();
                let vy = ((cur[1] - prev[1]) / (safe_dt * 720.0)).tanh();
                wakes[slot] = (cur, [vx, vy]);
                self.last_wake_pts[slot] = cur;
            }
        }

        let base_angle =
            |i: usize| authored[i].angle - rig.bones[i].parent.map_or(0.0, |p| authored[p].angle);
        let base_translation = |i: usize| -> Point {
            let bone = &rig.bones[i];
            let authored_head = authored[i].head;
            let expected_head = bone
                .parent
                .map_or(bone.head, |p| authored[p].transform(bone.head));
            sub(authored_head, expected_head)
        };

        self.accumulator = (self.accumulator + dt).min(STEP * 12.0);
        while self.accumulator >= STEP {
            self.accumulator -= STEP;
            for &i in &self.topo_order {
                let b = &rig.bones[i];
                let base = base_angle(i);
                if !b.dynamic {
                    self.angles[i] = b.clamp(base);
                    self.prev_ang_accel[i] = 0.0;
                    continue;
                }

                let (anchor_angle, anchor_ang_accel) = match self.effective_anchors[i] {
                    BoneAnchor::Head | BoneAnchor::Neck => (motion.head_angle, head_ang_accel),
                    BoneAnchor::Body | BoneAnchor::None => (motion.body_angle, body_ang_accel),
                };

                let rest = sub(b.tail, b.head);
                let bone_len = length(rest).max(1.0);
                let eff_len = bone_len.max(24.0);
                let parent_dyn_angle = b.parent.map_or(0.0, |p| self.offsets[p]);
                let world_angle = authored[i].angle + parent_dyn_angle + self.offsets[i] + anchor_angle;
                let axis = rotate([rest[0] / bone_len, rest[1] / bone_len], world_angle);
                let tangent = [-axis[1], axis[0]];

                // 1. Real 2D tangential inertial torque from this joint's actual 2D acceleration.
                let a2 = head_accels[i];
                let linear_torque = (-dot(a2, tangent) / eff_len).clamp(-160.0, 160.0);

                // 2. Anchor angular acceleration torque.
                let angular_torque = -anchor_ang_accel * 0.7;

                // 3. Parent-to-child chain wave coupling (whip / S-curve lag).
                let (chain_torque, target_offset) = match b.parent {
                    Some(p) if rig.bones[p].dynamic => {
                        let c = b.spring.coupling;
                        let p_vel = self.velocities[p];
                        let p_acc = self.prev_ang_accel[p];
                        let whip = (p_vel * 1.45 - p_acc * 0.08) * c;
                        let follow = self.offsets[p] * (0.28 * c);
                        (whip, follow)
                    }
                    _ => (0.0, 0.0),
                };

                // 4. Gravity restoring torque (in Y-down coordinates, +angle tilts +X toward +Y).
                let gravity_torque = if b.spring.gravity > 1e-4 {
                    axis[0] * b.spring.gravity * 0.35
                } else {
                    0.0
                };

                // 4b. Local airflow wake from nearby sweeping arms (remlab `stepAir` wake).
                let mut wake_torque = 0.0f32;
                if wake_count > 0 {
                    let mid = add(mul(authored[i].head, 0.5), mul(authored[i].tail, 0.5));
                    for &(w_pos, w_vel) in &wakes[..wake_count] {
                        if w_vel[0].abs() + w_vel[1].abs() < 1e-4 {
                            continue;
                        }
                        let dx = (mid[0] - w_pos[0]) / 280.0;
                        let dy = (mid[1] - w_pos[1]) / 360.0;
                        let falloff = (-(dx * dx + dy * dy)).exp();
                        if falloff > 0.02 {
                            wake_torque += dot(w_vel, tangent) * falloff * 14.0;
                        }
                    }
                }

                let inertia = b.spring.inertia;
                let total_drive =
                    (angular_torque + linear_torque) * inertia + chain_torque + wake_torque;
                let ang_accel = b.spring.stiffness * (target_offset - self.offsets[i])
                    + total_drive
                    + gravity_torque;

                let exp_damp = (-b.spring.damping * STEP).exp();
                let next_vel = (self.velocities[i] + ang_accel * STEP) * exp_damp;
                let next_off = (self.offsets[i] + next_vel * STEP).clamp(-1.35, 1.35);
                let candidate = base + next_off;
                let limit = b.clamp(candidate);
                self.offsets[i] = limit - base;
                if (candidate - limit).abs() > 1e-6 {
                    self.velocities[i] = -next_vel * 0.15;
                } else {
                    self.velocities[i] = next_vel;
                }
                self.prev_ang_accel[i] = ang_accel;
                self.angles[i] = limit;

                // 5. Axial squash & stretch spring (vertical/axial bounce + centrifugal pull).
                if b.spring.stretch > 1e-4 {
                    let axial_drive = (-dot(a2, axis) / (eff_len * 3.5)).clamp(-40.0, 40.0) * inertia;
                    let centrifugal = (self.velocities[i] * self.velocities[i] * 0.035).min(6.0);
                    let s_accel = -b.spring.stretch_stiffness * self.stretch_offsets[i]
                        + axial_drive
                        + centrifugal;
                    let s_damp = (-b.spring.stretch_damping * STEP).exp();
                    self.stretch_velocities[i] =
                        (self.stretch_velocities[i] + s_accel * STEP) * s_damp;
                    self.stretch_offsets[i] = (self.stretch_offsets[i]
                        + self.stretch_velocities[i] * STEP)
                        .clamp(-b.spring.stretch, b.spring.stretch);
                } else {
                    self.stretch_offsets[i] = 0.0;
                    self.stretch_velocities[i] = 0.0;
                }

                // 6. Optional 2D translational jelly spring (pupils/highlights/soft-body bounce).
                if b.spring.jelly_radius > 1e-4 {
                    let r = b.spring.jelly_radius;
                    let k = b.spring.stretch_stiffness;
                    let damp = (-b.spring.stretch_damping * STEP).exp();
                    let drive_x = (-a2[0] * 0.008 * inertia).clamp(-k * r, k * r);
                    let drive_y = (-a2[1] * 0.008 * inertia).clamp(-k * r, k * r);
                    let jx_a = -k * self.jelly_offsets[i][0] + drive_x;
                    let jy_a = -k * self.jelly_offsets[i][1] + drive_y;
                    self.jelly_velocities[i][0] = (self.jelly_velocities[i][0] + jx_a * STEP) * damp;
                    self.jelly_velocities[i][1] = (self.jelly_velocities[i][1] + jy_a * STEP) * damp;
                    let nx = self.jelly_offsets[i][0] + self.jelly_velocities[i][0] * STEP;
                    let ny = self.jelly_offsets[i][1] + self.jelly_velocities[i][1] * STEP;
                    let d = nx.hypot(ny);
                    if d > r {
                        let s = r / d;
                        self.jelly_offsets[i] = [nx * s, ny * s];
                        self.jelly_velocities[i][0] *= 0.3;
                        self.jelly_velocities[i][1] *= 0.3;
                    } else {
                        self.jelly_offsets[i] = [nx, ny];
                    }
                } else {
                    self.jelly_offsets[i] = [0.0, 0.0];
                    self.jelly_velocities[i] = [0.0, 0.0];
                }
            }
        }

        // Assemble final pose once per render step.
        for (i, b) in rig.bones.iter().enumerate() {
            self.angles[i] = b.clamp(base_angle(i) + self.offsets[i]);
            let base_tr = base_translation(i);
            self.translations[i] = [
                base_tr[0] + self.jelly_offsets[i][0],
                base_tr[1] + self.jelly_offsets[i][1],
            ];
            let base_sc = authored[i].scale;
            if b.dynamic && (self.stretch_offsets[i].abs() > 1e-6 || b.spring.jelly_radius > 1e-4) {
                let jelly_sq = if b.spring.jelly_radius > 1e-4 {
                    let norm_x = self.jelly_offsets[i][0] / b.spring.jelly_radius;
                    let norm_y = self.jelly_offsets[i][1] / b.spring.jelly_radius;
                    (norm_y - norm_x) * 0.06
                } else {
                    0.0
                };
                let along = (1.0 + self.stretch_offsets[i] + jelly_sq).clamp(0.65, 1.45);
                let across = (1.0 / along.sqrt()).clamp(0.75, 1.35);
                self.scales[i] = [base_sc[0] * along, base_sc[1] * across];
            } else {
                self.scales[i] = base_sc;
            }
        }

        forward_extended(
            rig,
            &self.angles,
            &self.translations,
            &self.scales,
            &mut self.pose,
        );
        project_collisions(
            rig,
            &mut self.angles,
            &self.translations,
            &self.scales,
            &mut self.pose,
        );
        for (i, b) in rig.bones.iter().enumerate().filter(|(_, b)| b.dynamic) {
            let offset = b.clamp(self.angles[i]) - base_angle(i);
            if (offset - self.offsets[i]).abs() > 1e-5 {
                self.velocities[i] *= 0.15;
            }
            self.offsets[i] = offset;
        }
        Some(&self.pose)
    }

    fn world_head_for(
        &self,
        i: usize,
        authored: &[BoneTransform],
        motion: SkeletonMotionInput,
    ) -> Point {
        let shift = match self.effective_anchors[i] {
            BoneAnchor::Head | BoneAnchor::Neck => motion.head_shift,
            BoneAnchor::Body | BoneAnchor::None => motion.body_shift,
        };
        add(authored[i].head, shift)
    }

    fn reset_state(&mut self) {
        self.offsets.clear();
        self.velocities.clear();
        self.prev_ang_accel.clear();
        self.stretch_offsets.clear();
        self.stretch_velocities.clear();
        self.jelly_offsets.clear();
        self.jelly_velocities.clear();
        self.accumulator = 0.0;
        self.initialized = false;
        self.head_ang_vel = 0.0;
        self.body_ang_vel = 0.0;
        self.last_heads.clear();
        self.head_vels.clear();
        self.last_wake_pts.clear();
    }
}

fn compute_topo_order(rig: &SkeletonRig) -> Vec<usize> {
    fn visit(
        i: usize,
        rig: &SkeletonRig,
        visited: &mut [bool; MAX_TREE_BONES],
        out: &mut Vec<usize>,
    ) {
        if visited[i] {
            return;
        }
        if let Some(p) = rig.bones[i].parent {
            visit(p, rig, visited, out);
        }
        visited[i] = true;
        out.push(i);
    }
    let mut visited = [false; MAX_TREE_BONES];
    let mut out = Vec::with_capacity(rig.bones.len());
    for i in 0..rig.bones.len() {
        visit(i, rig, &mut visited, &mut out);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn simulation_runs_fixed_steps_and_disables_cleanly() {
        let mut r = SkeletonRig::default();
        let mut bone = TreeBone::new("strand".into(), None, [0., 0.], [0., 80.]);
        bone.dynamic = true;
        bone.min_angle = -0.5;
        bone.max_angle = 0.5;
        r.bones.push(bone);
        let rig = Arc::new(r);
        let mut authored = vec![];
        forward(&rig, &[0.], &mut authored);
        let mut runtime = SkeletonPhysics::default();
        let mut moved = false;
        for i in 0..180 {
            let pose = runtime
                .step(&rig, &authored, STEP, (i as f32 * 0.1).sin() * 0.3, true)
                .unwrap();
            assert!(pose[0].angle.is_finite() && pose[0].angle.abs() <= 0.5001);
            moved |= pose[0].angle.abs() > 0.01;
        }
        assert!(moved);
        assert!(runtime.step(&rig, &authored, STEP, 0., false).is_none());
    }

    #[test]
    fn stationary_dynamic_bone_has_no_ambient_wind() {
        let mut rig = SkeletonRig::default();
        let mut bone = TreeBone::new("skirt".into(), None, [0., 0.], [0., 100.]);
        bone.dynamic = true;
        bone.spring.wind = 4.0;
        rig.bones.push(bone);
        let rig = Arc::new(rig);
        let mut authored = vec![];
        forward(&rig, &[0.], &mut authored);
        let mut physics = SkeletonPhysics::default();
        for _ in 0..240 {
            let pose = physics.step(&rig, &authored, STEP, 0., true).unwrap();
            assert_eq!(pose[0], authored[0]);
        }
    }

    #[test]
    fn gravity_pulls_horizontal_dynamic_bone_downward() {
        let mut r = SkeletonRig::default();
        let mut bone = TreeBone::new("ribbon".into(), None, [0., 0.], [60., 0.]);
        bone.dynamic = true;
        bone.spring = BoneSpringParams {
            stiffness: 18.0,
            damping: 6.0,
            wind: 0.0,
            gravity: 16.0,
            ..Default::default()
        };
        r.bones.push(bone);
        let rig = Arc::new(r);
        let mut authored = vec![];
        forward(&rig, &[0.], &mut authored);
        let mut runtime = SkeletonPhysics::default();
        let mut final_angle = 0.0;
        for _ in 0..180 {
            let pose = runtime.step(&rig, &authored, STEP, 0.0, true).unwrap();
            final_angle = pose[0].angle;
        }
        assert!(
            final_angle > 0.12,
            "expected downward sag, got {final_angle}"
        );
    }

    #[test]
    fn parent_motion_excites_child_chain_with_whip_and_stretch_bounce() {
        let mut r = SkeletonRig::default();
        let mut b0 = TreeBone::new("hair1".into(), None, [100., 100.], [100., 180.]);
        b0.dynamic = true;
        b0.anchor = BoneAnchor::Head;
        b0.spring = BoneSpringParams::hair_strand(0.0);
        let mut b1 = TreeBone::new("hair2".into(), Some(0), [100., 180.], [100., 260.]);
        b1.dynamic = true;
        b1.spring = BoneSpringParams::hair_strand(0.5);
        let mut b2 = TreeBone::new("hair3".into(), Some(1), [100., 260.], [100., 340.]);
        b2.dynamic = true;
        b2.spring = BoneSpringParams::hair_strand(1.0);
        r.bones.extend([b0, b1, b2]);
        let rig = Arc::new(r);
        let mut authored = vec![];
        forward(&rig, &[0., 0., 0.], &mut authored);
        let mut physics = SkeletonPhysics::default();

        let mut max_root = 0.0f32;
        let mut max_tip = 0.0f32;
        let mut max_stretch_dev = 0.0f32;
        for step in 0..240 {
            let t = step as f32 / 60.0;
            // Quick side-to-side + vertical head nod pulse then hold still to observe rebound.
            let env = if t < 0.35 {
                (t / 0.35 * std::f32::consts::PI).sin()
            } else {
                0.0
            };
            let motion = SkeletonMotionInput {
                head_angle: env * 0.25,
                head_shift: [env * 45.0, env * 28.0],
                ..Default::default()
            };
            let pose = physics
                .step_with_motion(&rig, &authored, 1.0 / 60.0, motion, true)
                .unwrap();
            max_root = max_root.max(pose[0].angle.abs());
            max_tip = max_tip.max(pose[2].angle.abs());
            max_stretch_dev = max_stretch_dev.max((pose[2].scale[0] - 1.0).abs());
            // Connected joints remain glued even under simultaneous rotation + axial stretch.
            assert!(length(sub(pose[0].tail, pose[1].head)) < 1e-3);
            assert!(length(sub(pose[1].tail, pose[2].head)) < 1e-3);
        }
        assert!(
            max_tip > max_root * 1.15,
            "tip should whip further than root (root={max_root}, tip={max_tip})"
        );
        assert!(
            max_stretch_dev > 0.005,
            "expected visible axial stretch/squash bounce, got {max_stretch_dev}"
        );
    }

    #[test]
    fn articulated_arm_swing_excites_attached_sleeve_without_head_motion() {
        let mut r = SkeletonRig::default();
        let upper = TreeBone::new("upper".into(), None, [100., 100.], [100., 220.]);
        let mut sleeve = TreeBone::new("sleeve".into(), Some(0), [100., 180.], [100., 260.]);
        sleeve.dynamic = true;
        sleeve.spring = BoneSpringParams::cloth(0.5, 0.0);
        r.bones.extend([upper, sleeve]);
        let rig = Arc::new(r);
        let mut physics = SkeletonPhysics::default();
        let mut authored = vec![];
        let mut max_rel_swing = 0.0f32;
        for step in 0..90 {
            let arm_angle = ((step as f32 / 18.0).sin()) * 0.7;
            forward(&rig, &[arm_angle, 0.0], &mut authored);
            let pose = physics
                .step_with_motion(
                    &rig,
                    &authored,
                    1.0 / 60.0,
                    SkeletonMotionInput::default(),
                    true,
                )
                .unwrap();
            let rel = (pose[1].angle - authored[1].angle).abs();
            max_rel_swing = max_rel_swing.max(rel);
        }
        assert!(
            max_rel_swing > 0.02,
            "arm swing should excite sleeve drape dynamically, got {max_rel_swing}"
        );
    }

    #[test]
    fn jelly_bone_displaces_within_radius_and_rebounds() {
        let mut r = SkeletonRig::default();
        let mut highlight = TreeBone::new("eye_hi".into(), None, [200., 200.], [200., 220.]);
        highlight.dynamic = true;
        highlight.anchor = BoneAnchor::Head;
        highlight.spring = BoneSpringParams::jelly(8.0);
        r.bones.push(highlight);
        let rig = Arc::new(r);
        let mut authored = vec![];
        forward(&rig, &[0.], &mut authored);
        let mut physics = SkeletonPhysics::default();

        let mut max_disp = 0.0f32;
        let mut final_disp = 0.0f32;
        for step in 0..180 {
            let t = step as f32 / 60.0;
            let shift_x = if t < 0.25 {
                (t / 0.25 * std::f32::consts::PI).sin() * 50.0
            } else {
                0.0
            };
            let motion = SkeletonMotionInput {
                head_shift: [shift_x, shift_x * 0.5],
                ..Default::default()
            };
            let pose = physics
                .step_with_motion(&rig, &authored, 1.0 / 60.0, motion, true)
                .unwrap();
            let disp = length(sub(pose[0].head, authored[0].head));
            assert!(disp <= 8.05, "jelly offset must stay within radius: {disp}");
            max_disp = max_disp.max(disp);
            final_disp = disp;
        }
        assert!(max_disp > 0.4, "expected jelly bounce displacement, got {max_disp}");
        assert!(
            final_disp < 0.15,
            "jelly bone should settle back to rest, got {final_disp}"
        );
    }

    #[test]
    fn sweeping_arm_wake_rustles_nearby_hair_strand() {
        let mut r = SkeletonRig::default();
        let mut arm = TreeBone::new("forearm".into(), None, [200., 200.], [200., 340.]);
        arm.driver = Some(BoneParamDriver::symmetric("ParamElbowR", 1.5));
        let mut hair = TreeBone::new("side_hair".into(), None, [260., 180.], [260., 340.]);
        hair.dynamic = true;
        hair.anchor = BoneAnchor::Head;
        hair.spring = BoneSpringParams::hair_strand(0.5);
        r.bones.extend([arm, hair]);
        let rig = Arc::new(r);
        let mut physics = SkeletonPhysics::default();
        let mut authored = vec![];
        let mut max_hair = 0.0f32;
        for step in 0..90 {
            let a = (step as f32 / 14.0).sin() * 0.9;
            forward(&rig, &[a, 0.0], &mut authored);
            let pose = physics
                .step_with_motion(
                    &rig,
                    &authored,
                    1.0 / 60.0,
                    SkeletonMotionInput::default(),
                    true,
                )
                .unwrap();
            max_hair = max_hair.max(pose[1].angle.abs());
        }
        assert!(
            max_hair > 0.015,
            "nearby sweeping arm wake should sway hair strand, got {max_hair}"
        );
    }
}
