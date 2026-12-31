//! Pose-space secondary motion for arbitrary skeletons. No anatomical channels.
use super::collision::project_collisions;
use avatar_core::live2d::skeleton2d::*;
use std::sync::Arc;

const STEP: f32 = 1.0 / 120.0;

#[derive(Clone, Copy, Default)]
struct JointState {
    angle: f32,
    angular_velocity: f32,
    stretch: f32,
    stretch_velocity: f32,
    jelly: Point,
    jelly_velocity: Point,
    last_head: Point,
    head_velocity: Point,
    target_angle: f32,
    target_velocity: f32,
    angular_drive: f32,
}

#[derive(Default)]
pub(super) struct GenericPhysics {
    rig: Option<Arc<SkeletonRig>>,
    states: Vec<JointState>,
    angles: Vec<f32>,
    translations: Vec<Point>,
    scales: Vec<Point>,
    base_angles: Vec<f32>,
    base_translations: Vec<Point>,
    base_scales: Vec<Point>,
    pose: SkeletonPose,
    accumulator: f32,
    elapsed: f32,
}

fn spring(
    value: &mut f32,
    velocity: &mut f32,
    force: f32,
    stiffness: f32,
    damping: f32,
    limit: f32,
) {
    *velocity = (*velocity + (force - stiffness * *value) * STEP) * (-damping * STEP).exp();
    let next = *value + *velocity * STEP;
    *value = next.clamp(-limit, limit);
    if next != *value {
        *velocity = 0.0;
    }
}

impl GenericPhysics {
    pub(super) fn step(
        &mut self,
        rig: &Arc<SkeletonRig>,
        authored: &[BoneTransform],
        dt: f32,
        enabled: bool,
    ) -> Option<&SkeletonPose> {
        if !enabled || authored.len() != rig.bones.len() || !rig.bones.iter().any(|b| b.dynamic) {
            *self = Self::default();
            return None;
        }
        let n = rig.bones.len();
        if self.rig.as_ref().is_none_or(|old| !Arc::ptr_eq(old, rig)) {
            *self = Self::default();
            self.rig = Some(rig.clone());
            self.states = authored
                .iter()
                .map(|b| JointState {
                    last_head: b.head,
                    target_angle: (b.tail[1] - b.head[1]).atan2(b.tail[0] - b.head[0]),
                    ..Default::default()
                })
                .collect();
            self.pose = authored.to_vec();
            self.angles.resize(n, 0.0);
            self.translations.resize(n, [0.0; 2]);
            self.scales.resize(n, [1.0; 2]);
            self.base_angles.resize(n, 0.0);
            self.base_translations.resize(n, [0.0; 2]);
            self.base_scales.resize(n, [1.0; 2]);
        }
        for (i, bone) in rig.bones.iter().enumerate() {
            let parent = bone.parent.map(|p| authored[p]);
            self.base_angles[i] = authored[i].angle - parent.map_or(0.0, |p| p.angle);
            self.base_translations[i] = sub(
                parent.map_or(authored[i].head, |p| p.inverse_point(authored[i].head)),
                bone.head,
            );
            self.base_scales[i] = authored[i].scale;
            if dt > 1e-6 {
                let p = authored[i];
                let angle = (p.tail[1] - p.head[1]).atan2(p.tail[0] - p.head[0]);
                let s = &mut self.states[i];
                let change = angle - s.target_angle;
                let velocity = change.sin().atan2(change.cos()) / dt.max(STEP);
                s.angular_drive =
                    (-(velocity - s.target_velocity) / dt.max(STEP)).clamp(-70.0, 70.0);
                s.target_velocity = velocity;
                s.target_angle = angle;
            }
        }
        let gravity = mul(
            rig.evaluation.gravity_direction,
            1.0 / length(rig.evaluation.gravity_direction).max(1e-5),
        );
        self.accumulator = (self.accumulator + dt.clamp(0.0, 0.1)).min(STEP * 12.0);
        // Publish the new authored target using the previous spring state first;
        // subsequent substeps observe actual simulated parent joint motion.
        self.publish(rig);
        while self.accumulator >= STEP {
            self.accumulator -= STEP;
            self.elapsed += STEP;
            for (i, bone) in rig.bones.iter().enumerate() {
                let live = self.pose[i];
                let head = live.head;
                let axis = mul(
                    sub(live.tail, head),
                    1.0 / length(sub(live.tail, head)).max(1e-5),
                );
                let tangent = [-axis[1], axis[0]];
                let parent_lag = bone.parent.map_or(0.0, |p| {
                    self.states[p].angular_velocity * bone.spring.coupling
                });
                let state = &mut self.states[i];
                let velocity = mul(sub(head, state.last_head), 1.0 / STEP);
                let acceleration = mul(sub(velocity, state.head_velocity), 1.0 / STEP);
                state.last_head = head;
                state.head_velocity = velocity;
                if !bone.dynamic {
                    continue;
                }
                let cfg = bone.spring;
                let len = length(sub(live.tail, head)).max(12.0);
                let live_wind = rig.evaluation.effective_wind(self.elapsed, i as f32 * 0.55);
                let force = add(
                    mul(acceleration, -cfg.inertia),
                    mul(live_wind, cfg.wind),
                );
                let torque = (dot(force, tangent) / len).clamp(-70.0, 70.0)
                    + state.angular_drive * cfg.inertia * 0.5
                    + dot(gravity, tangent) * cfg.gravity
                    + parent_lag;
                spring(
                    &mut state.angle,
                    &mut state.angular_velocity,
                    torque,
                    cfg.stiffness,
                    cfg.damping,
                    1.35,
                );
                let clamped = bone.clamp(self.base_angles[i] + state.angle) - self.base_angles[i];
                if clamped != state.angle {
                    state.angle = clamped;
                    state.angular_velocity = 0.0;
                }
                spring(
                    &mut state.stretch,
                    &mut state.stretch_velocity,
                    (dot(force, axis) / len).clamp(-30.0, 30.0),
                    cfg.stretch_stiffness,
                    cfg.stretch_damping,
                    cfg.stretch,
                );
                let local_force = bone
                    .parent
                    .map_or(force, |p| self.pose[p].inverse_vector(force));
                for j in 0..2 {
                    spring(
                        &mut state.jelly[j],
                        &mut state.jelly_velocity[j],
                        (local_force[j] * 0.008).clamp(-1200.0, 1200.0),
                        cfg.stretch_stiffness,
                        cfg.stretch_damping,
                        cfg.jelly_radius,
                    );
                }
                let distance = length(state.jelly);
                if distance > cfg.jelly_radius {
                    state.jelly = mul(state.jelly, cfg.jelly_radius / distance.max(1e-5));
                }
            }
            self.publish(rig);
            project_collisions(
                rig,
                &mut self.angles,
                &self.translations,
                &self.scales,
                &mut self.pose,
            );
            for (i, bone) in rig.bones.iter().enumerate().filter(|(_, b)| b.dynamic) {
                let offset = bone.clamp(self.angles[i]) - self.base_angles[i];
                if (offset - self.states[i].angle).abs() > 1e-5 {
                    self.states[i].angular_velocity *= 0.15;
                }
                self.states[i].angle = offset;
            }
        }
        Some(&self.pose)
    }

    fn publish(&mut self, rig: &SkeletonRig) {
        for (i, bone) in rig.bones.iter().enumerate() {
            let s = self.states[i];
            self.angles[i] = bone.clamp(self.base_angles[i] + s.angle);
            self.translations[i] = add(self.base_translations[i], s.jelly);
            let stretch = (1.0 + s.stretch).max(0.65);
            self.scales[i] = [
                self.base_scales[i][0] * stretch,
                self.base_scales[i][1] / stretch.sqrt(),
            ];
        }
        forward_extended(
            rig,
            &self.angles,
            &self.translations,
            &self.scales,
            &mut self.pose,
        );
    }
}
