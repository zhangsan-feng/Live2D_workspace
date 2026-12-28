//! Fixed-step adapter of the existing spring-pendulum solver for authored 2D bones.
use crate::{PendulumChain, PendulumConfig};
use avatar_core::live2d::bones::{BonePose, BoneRig, MAX_BONES};
use std::{collections::BTreeMap, sync::Arc};

#[derive(Default)]
pub struct BonePhysics {
    rig: Arc<BoneRig>,
    chains: BTreeMap<String, PendulumChain>,
    accumulator: f32,
    previous: Option<f32>,
    velocity: f32,
    acceleration: f32,
    time: f32,
}

impl BonePhysics {
    pub fn step(
        &mut self,
        rig: &Arc<BoneRig>,
        dt: f32,
        head: f32,
        enabled: bool,
        out: &mut BonePose,
    ) {
        if !Arc::ptr_eq(&self.rig, rig) {
            self.chains.retain(|id, _| {
                rig.get(id).is_some_and(|b| {
                    self.rig.get(id).is_some_and(|old| {
                        old.joints == b.joints
                            && old.dynamic == b.dynamic
                            && old.enabled == b.enabled
                    })
                })
            });
            self.rig = rig.clone();
        }
        if !enabled || rig.is_empty() {
            self.chains.clear();
            self.previous = None;
            self.velocity = 0.0;
            self.acceleration = 0.0;
            self.accumulator = 0.0;
            out.clear();
            return;
        }
        let dt = dt.clamp(0.0, 0.1);
        if dt <= 0.0 {
            return;
        }
        let velocity = (head - self.previous.replace(head).unwrap_or(head)) / dt;
        let accel = ((velocity - self.velocity) / dt).clamp(-200.0, 200.0);
        self.velocity = velocity;
        self.acceleration += (accel - self.acceleration) * (1.0 - (-dt * 14.0).exp());
        out.retain(|id, _| rig.get(id).is_some_and(|b| b.enabled && b.dynamic));
        self.chains
            .retain(|id, _| rig.get(id).is_some_and(|b| b.enabled && b.dynamic));
        for (id, b) in rig.iter().filter(|(_, b)| b.enabled && b.dynamic) {
            let cfg = PendulumConfig {
                stiffness: b.stiffness,
                damping: b.damping,
                gravity: b.gravity,
                impulse_gain: 1.35,
                wind_gain: b.wind,
                max_angle_rad: b.limit,
            };
            self.chains
                .entry(id.clone())
                .or_insert_with(|| PendulumChain::new(id, b.bone_count(), cfg))
                .config = cfg;
        }
        const STEP: f32 = 1.0 / 120.0;
        self.accumulator += dt;
        while self.accumulator >= STEP {
            self.accumulator -= STEP;
            self.time += STEP;
            let wind = (self.time * 1.9).sin() * 7.0 + (self.time * 3.7).sin() * 2.0;
            for chain in self.chains.values_mut() {
                chain.step_fixed(STEP, self.acceleration, wind);
            }
        }
        for (id, chain) in &self.chains {
            let mut angles = [0.0; MAX_BONES];
            for (angle, v) in angles.iter_mut().zip(chain.angles()) {
                *angle = v;
            }
            out.insert(id.clone(), angles);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use avatar_core::live2d::bones::{BoneBinding, WEIGHT_POINTS};
    #[test]
    fn chain_moves_and_clears_when_disabled() {
        let b = BoneBinding {
            joints: vec![[0.5, 0.0], [0.5, 0.5], [0.5, 1.0]],
            rotations: [0.0; MAX_BONES],
            weights: vec![[0.0; MAX_BONES]; WEIGHT_POINTS],
            enabled: true,
            dynamic: true,
            stiffness: 26.0,
            damping: 4.8,
            wind: 0.5,
            gravity: 9.8,
            limit: 0.85,
        };
        let rig = Arc::new([("hair".into(), b)].into());
        let mut runtime = BonePhysics::default();
        let mut pose = BonePose::new();
        for i in 0..120 {
            runtime.step(
                &rig,
                1.0 / 120.0,
                (i as f32 * 0.1).sin() * 0.4,
                true,
                &mut pose,
            );
        }
        assert!(pose["hair"][..2].iter().any(|v| v.abs() > 0.001));
        assert!(
            pose["hair"]
                .iter()
                .all(|v| v.is_finite() && v.abs() <= 0.85)
        );
        runtime.step(&rig, 1.0 / 60.0, 0.0, false, &mut pose);
        assert!(pose.is_empty());
    }
}
