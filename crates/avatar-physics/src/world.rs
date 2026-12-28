//! Fixed-timestep physics world coordinating 2D pendulum chains and 3D SpringBones.

use avatar_core::AvatarParams;

use crate::{
    pendulum::{PendulumChain, PendulumConfig},
    spring_bone::{Collider3D, SpringBoneConfig, SpringBoneState},
};

const FIXED_DT: f32 = 1.0 / 120.0;
const MAX_FRAME_DT: f32 = 0.05;

/// Deterministic fixed-timestep physics coordinator.
#[derive(Debug, Clone)]
pub struct PhysicsWorld {
    pub wind_strength: f32,
    hair_chain: PendulumChain,
    accumulator: f32,
    prev_head_x: f32,
    prev_head_vx: f32,
    /// Reserved 3D SpringBone rigs for VRM/glTF mode.
    pub spring_bones: Vec<(SpringBoneConfig, SpringBoneState)>,
    pub colliders: Vec<Collider3D>,
}

impl Default for PhysicsWorld {
    fn default() -> Self {
        Self::new()
    }
}

impl PhysicsWorld {
    pub fn new() -> Self {
        Self {
            wind_strength: 0.35,
            hair_chain: PendulumChain::new("hair_primary", 3, PendulumConfig::default()),
            accumulator: 0.0,
            prev_head_x: 0.0,
            prev_head_vx: 0.0,
            spring_bones: Vec::new(),
            colliders: Vec::new(),
        }
    }

    /// Advances physics simulation and writes resulting secondary sway into `params`.
    pub fn step(&mut self, dt_secs: f32, params: &mut AvatarParams) {
        let clamped_dt = dt_secs.clamp(0.0, MAX_FRAME_DT);
        if clamped_dt <= f32::EPSILON {
            return;
        }

        let head_x_norm = params.head_angle_x / 30.0;
        let head_vx = (head_x_norm - self.prev_head_x) / clamped_dt;
        let lateral_accel = ((head_vx - self.prev_head_vx) / clamped_dt).clamp(-25.0, 25.0);
        self.prev_head_x = head_x_norm;
        self.prev_head_vx = head_vx;

        self.accumulator += clamped_dt;
        while self.accumulator >= FIXED_DT {
            let wind_x = (params.time_secs * 1.45).sin() * self.wind_strength
                + (params.time_secs * 3.1).cos() * self.wind_strength * 0.35;
            self.hair_chain.step_fixed(FIXED_DT, lateral_accel, wind_x);
            self.accumulator -= FIXED_DT;
        }

        params.hair_sway_x = self.hair_chain.normalized_tip_sway();
        params.hair_sway_y = self.hair_chain.normalized_bounce();
        params.clamp();
    }
}

#[cfg(test)]
mod tests {
    use avatar_core::AvatarParams;

    use super::PhysicsWorld;

    #[test]
    fn long_simulation_remains_finite_and_bounded() {
        let mut world = PhysicsWorld::new();
        let mut params = AvatarParams::default();

        for frame in 0..600 {
            params.time_secs = frame as f32 / 60.0;
            params.head_angle_x = (params.time_secs * 3.0).sin() * 25.0;
            world.step(1.0 / 60.0, &mut params);

            assert!(params.hair_sway_x.is_finite());
            assert!(params.hair_sway_y.is_finite());
            assert!((-1.0..=1.0).contains(&params.hair_sway_x));
            assert!((-1.0..=1.0).contains(&params.hair_sway_y));
        }
    }
}
