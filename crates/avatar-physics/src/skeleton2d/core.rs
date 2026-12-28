//! Fixed-step angular springs, with collision projection against authored circles.
use avatar_core::live2d::skeleton2d::*;
use std::sync::Arc;

const STEP: f32 = 1.0 / 120.0;

#[derive(Default)]
pub struct SkeletonPhysics {
    rig: Arc<SkeletonRig>,
    offsets: Vec<f32>,
    velocities: Vec<f32>,
    angles: Vec<f32>,
    pose: SkeletonPose,
    accumulator: f32,
    last_head: Option<f32>,
    head_velocity: f32,
}

impl SkeletonPhysics {
    /// Returns None for static trees. No vertex data or event publication occurs here.
    pub fn step(
        &mut self,
        rig: &Arc<SkeletonRig>,
        authored: &[BoneTransform],
        dt: f32,
        head: f32,
        enabled: bool,
    ) -> Option<&SkeletonPose> {
        if !enabled || !rig.bones.iter().any(|b| b.dynamic) || authored.len() != rig.bones.len() {
            self.offsets.clear();
            self.velocities.clear();
            self.last_head = None;
            self.accumulator = 0.0;
            self.head_velocity = 0.0;
            return None;
        }
        if !Arc::ptr_eq(&self.rig, rig) || self.offsets.len() != rig.bones.len() {
            let compatible = self.rig.bones.len() == rig.bones.len()
                && self.rig.bones.iter().zip(&rig.bones).all(|(a, b)| {
                    a.parent == b.parent
                        && a.head == b.head
                        && a.tail == b.tail
                        && a.dynamic == b.dynamic
                });
            if !compatible || self.offsets.len() != rig.bones.len() {
                self.offsets = vec![0.0; rig.bones.len()];
                self.velocities = vec![0.0; rig.bones.len()];
                self.accumulator = 0.0;
            }
            self.rig = rig.clone();
            self.angles.resize(rig.bones.len(), 0.0);
        }
        let dt = dt.clamp(0.0, 0.1);
        let speed = (head - self.last_head.replace(head).unwrap_or(head)) / dt.max(STEP);
        let accel = ((speed - self.head_velocity) / dt.max(STEP)).clamp(-200.0, 200.0);
        self.head_velocity = speed;
        let base_angle =
            |i: usize| authored[i].angle - rig.bones[i].parent.map_or(0.0, |p| authored[p].angle);
        self.accumulator += dt;
        // Bounded 12 fixed substeps even if the renderer was suspended.
        while self.accumulator >= STEP {
            self.accumulator -= STEP;
            for (i, b) in rig.bones.iter().enumerate() {
                let base = base_angle(i);
                if b.dynamic {
                    let gravity_torque = if b.spring.gravity > 1e-4 {
                        let rest = sub(b.tail, b.head);
                        let len = length(rest).max(1e-4);
                        let world_angle = authored[i].angle + self.offsets[i] + head;
                        let dir = rotate([rest[0] / len, rest[1] / len], world_angle);
                        // In Y-down canvas coordinates, +angle rotates +X toward +Y (downward).
                        dir[0] * b.spring.gravity * 0.35
                    } else {
                        0.0
                    };
                    let impulse = -accel * 0.7 + gravity_torque;
                    self.velocities[i] += (-b.spring.stiffness * self.offsets[i]
                        - b.spring.damping * self.velocities[i]
                        + impulse)
                        * STEP;
                    let candidate =
                        base + (self.offsets[i] + self.velocities[i] * STEP).clamp(-1.2, 1.2);
                    let limit = b.clamp(candidate);
                    self.offsets[i] = limit - base;
                    if (candidate - limit).abs() > 1e-6 {
                        self.velocities[i] = 0.0;
                    }
                }
                self.angles[i] = b.clamp(base + self.offsets[i]);
            }
        }
        // Pose is evaluated once per render step, not once for each substep/vertex.
        for (i, b) in rig.bones.iter().enumerate() {
            self.angles[i] = b.clamp(base_angle(i) + self.offsets[i]);
        }
        forward(rig, &self.angles, &mut self.pose);
        project_collisions(rig, &mut self.angles, &mut self.pose);
        for (i, b) in rig.bones.iter().enumerate().filter(|(_, b)| b.dynamic) {
            let offset = b.clamp(self.angles[i]) - base_angle(i);
            if (offset - self.offsets[i]).abs() > 1e-5 {
                self.velocities[i] *= 0.15;
            }
            self.offsets[i] = offset;
        }
        Some(&self.pose)
    }
}

fn descendant(rig: &SkeletonRig, mut child: usize, ancestor: usize) -> bool {
    loop {
        if child == ancestor {
            return true;
        }
        let Some(next) = rig.bones[child].parent else {
            return false;
        };
        child = next;
    }
}

/// Project a capsule segment away from a circle by changing its joint angle.
/// Pinned roots and unreachable/contradictory constraints retain their joint limits.
pub fn project_collisions(rig: &SkeletonRig, angles: &mut [f32], pose: &mut SkeletonPose) {
    if rig.colliders.is_empty() {
        return;
    }
    for _ in 0..3 {
        let mut changed = false;
        for (i, b) in rig.bones.iter().enumerate().filter(|(_, b)| b.dynamic) {
            for collider in &rig.colliders {
                if collider.bone.is_some_and(|id| descendant(rig, id, i)) {
                    continue;
                }
                let center = collider
                    .bone
                    .map_or(collider.center, |id| pose[id].transform(collider.center));
                let p = pose[i];
                let closest = closest_on_segment(center, p.head, p.tail);
                let away = sub(closest, center);
                let distance = length(away);
                let radius = collider.radius + b.radius;
                let lever = sub(closest, p.head);
                let arm = length(lever);
                if distance >= radius || arm < 0.01 {
                    continue;
                }
                let tangent = [-lever[1] / arm, lever[0] / arm];
                let direction = if dot(tangent, away) < 0.0 { -1.0 } else { 1.0 };
                let correction = direction * ((radius - distance) / arm).clamp(0., 1.).asin();
                let next = b.clamp(angles[i] + correction);
                if (next - angles[i]).abs() > 1e-6 {
                    angles[i] = next;
                    forward(rig, angles, pose);
                    changed = true;
                }
            }
        }
        if !changed {
            break;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn collision_pushes_dynamic_bone_out_without_changing_length() {
        let mut rig = SkeletonRig::default();
        let mut bone = TreeBone::new("hair".into(), None, [0., 0.], [0., 100.]);
        bone.dynamic = true;
        bone.radius = 2.;
        rig.bones.push(bone);
        rig.colliders.push(CircleCollider {
            bone: None,
            center: [0., 60.],
            radius: 10.,
        });
        let mut pose = vec![];
        let mut angles = [0.];
        forward(&rig, &angles, &mut pose);
        project_collisions(&rig, &mut angles, &mut pose);
        assert!(
            length(sub(
                closest_on_segment([0., 60.], pose[0].head, pose[0].tail),
                [0., 60.]
            )) >= 11.9
        );
        assert!((length(sub(pose[0].tail, pose[0].head)) - 100.).abs() < 0.001);
    }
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
        bone.spring.wind = 4.0; // Old saved rig values cannot re-enable ambient wind.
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
        // In Y-down coordinates, positive angle tilts +X downward toward +Y.
        assert!(final_angle > 0.12, "expected downward sag, got {final_angle}");
    }
}
