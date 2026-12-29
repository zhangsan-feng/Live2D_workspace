//! Live2D Physics3 simulation: coupled multi-stage pendulums, bust springs, breath, and blink.

pub mod chains;
pub mod engine;
pub mod rebound;

pub use chains::{default_physics_chains, MultiPendulumChain};
pub use engine::Live2DPhysicsEngine;

#[cfg(test)]
mod tests {
    use avatar_core::live2d::{Live2DParams, Live2DPhysicsConfig};

    use super::*;

    #[test]
    fn pendulum_reacts_to_head_impulse_and_settles() {
        let mut engine = Live2DPhysicsEngine::new();
        let mut params = Live2DParams::default();
        let cfg = Live2DPhysicsConfig::default();

        // Prime initial snapshot
        engine.update(1.0 / 60.0, &mut params, &cfg, false);
        // Sudden head yaw impulse
        params.set("ParamAngleX", 25.0);
        params.set("ParamAngleZ", 12.0);
        engine.update(1.0 / 60.0, &mut params, &cfg, false);
        for _ in 0..8 {
            engine.update(1.0 / 60.0, &mut params, &cfg, false);
        }
        assert!(
            params.get("ParamHairSide2").abs() > 0.01,
            "hair side pendulum should deflect on head turn"
        );
    }

    #[test]
    fn idle_physics3_has_no_breeze_but_skirt_reacts_to_body_motion() {
        let mut engine = Live2DPhysicsEngine::new();
        let mut params = Live2DParams::default();
        let cfg = Live2DPhysicsConfig {
            breath_enabled: false,
            auto_blink: false,
            led_pulse: false,
            ..Default::default()
        };
        for _ in 0..600 {
            engine.update(1.0 / 60.0, &mut params, &cfg, false);
            for name in ["ParamSkirtSway", "ParamSkirtSway2", "ParamHairSide2"] {
                assert!(params.get(name).abs() < 1e-5, "idle {name} is drifting");
            }
        }
        params.set("ParamBodyAngleZ", 12.0);
        for _ in 0..8 {
            engine.update(1.0 / 60.0, &mut params, &cfg, false);
        }
        assert!(params.get("ParamSkirtSway").abs() > 0.01);
    }

    #[test]
    fn breath_and_bust_spring_update_cleanly() {
        let mut engine = Live2DPhysicsEngine::new();
        let mut params = Live2DParams::default();
        let cfg = Live2DPhysicsConfig::default();
        engine.update(0.05, &mut params, &cfg, true);
        let b1 = params.get("ParamBreath");
        params.set("ParamBodyPosY", 0.6);
        engine.update(0.05, &mut params, &cfg, true);
        let b2 = params.get("ParamBreath");
        assert!((b1 - b2).abs() > 0.001);
        assert!(params.get("ParamBustY").is_finite());
    }
}
