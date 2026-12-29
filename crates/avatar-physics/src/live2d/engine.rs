//! Live2D Physics3 runtime: fixed-step pendulum chains, 2D bust mass-spring, breathing,
//! LED pulse, and natural auto-blink.

use std::collections::HashMap;

use avatar_core::live2d::{
    manifest::{
        HairPhysicsTuning, HeadRangeConfig, PhysicsChainSpec, PhysicsIntensity, PhysicsSignal,
        PhysicsTerm,
    },
    math::{extend_soft, soft_limit},
    params::{Live2DParams, Live2DPhysicsConfig, param_default, param_range},
};

use super::chains::{MultiPendulumChain, default_physics_chains};

struct ActiveChain {
    spec: PhysicsChainSpec,
    chain: MultiPendulumChain,
}

/// Complete Live2D 2.5D secondary motion engine (ported from `Live2DPhysicsEngine`).
pub struct Live2DPhysicsEngine {
    chains: Vec<ActiveChain>,
    strands: super::strand2d::Strands,
    step_dt: f32,
    accum: f32,
    elapsed: f32,
    hair_tuning: HairPhysicsTuning,
    head_range: HeadRangeConfig,
    prev_params: HashMap<String, f32>,
    has_prev: bool,
    // 2D bust mass-spring state
    bust_x: f32,
    bust_vx: f32,
    bust_y: f32,
    bust_vy: f32,
    blink: super::blink::Blink,
}

impl Default for Live2DPhysicsEngine {
    fn default() -> Self {
        Self::new()
    }
}

impl Live2DPhysicsEngine {
    pub fn new() -> Self {
        let mut engine = Self {
            chains: Vec::new(),
            strands: Default::default(),
            step_dt: 1.0 / 60.0,
            accum: 0.0,
            elapsed: 0.0,
            hair_tuning: HairPhysicsTuning::default(),
            head_range: HeadRangeConfig::default(),
            prev_params: HashMap::new(),
            has_prev: false,
            bust_x: 0.0,
            bust_vx: 0.0,
            bust_y: 0.0,
            bust_vy: 0.0,
            blink: Default::default(),
        };
        engine.set_chains(None, None);
        engine
    }

    pub fn set_chains(&mut self, custom: Option<&[PhysicsChainSpec]>, fps: Option<f32>) {
        let specs = match custom {
            Some(c) if !c.is_empty() => c.to_vec(),
            _ => default_physics_chains(),
        };
        self.strands.set(&specs);
        self.chains = specs
            .into_iter()
            .filter(|spec| spec.strand.is_none())
            .map(|spec| {
                let chain = MultiPendulumChain::new(spec.nodes.clone());
                ActiveChain { spec, chain }
            })
            .collect();
        let target_fps = fps.unwrap_or(60.0).clamp(30.0, 120.0);
        self.step_dt = 1.0 / target_fps;
        self.reset();
    }

    pub fn set_strand_geometry(&mut self, rig: Option<std::sync::Arc<avatar_core::live2d::RigManifest>>) {
        self.strands.configure(rig);
        self.strands.set_turn(true);
    }

    pub fn set_head_turn(&mut self, enabled: bool) {
        self.strands.set_turn(enabled);
    }

    pub fn set_hair_tuning(&mut self, tuning: HairPhysicsTuning) {
        self.hair_tuning = tuning;
    }

    pub fn set_head_range(&mut self, range: Option<HeadRangeConfig>) {
        self.head_range = range.unwrap_or_default();
    }

    /// A clip wrap is a pose discontinuity, but the blink clock is continuous.
    pub fn on_motion_loop(&mut self) {
        let mut blink = std::mem::take(&mut self.blink);
        self.reset();
        blink.clear_turn_history();
        self.blink = blink;
    }

    pub fn reset(&mut self) {
        self.strands.reset();
        for c in &mut self.chains {
            c.chain.reset();
        }
        self.accum = 0.0;
        self.prev_params.clear();
        self.has_prev = false;
        self.bust_x = 0.0;
        self.bust_vx = 0.0;
        self.bust_y = 0.0;
        self.bust_vy = 0.0;
        self.blink = Default::default();
    }

    /// Advances breathing, auto-blink, pendulum chains, and bust spring, writing results into `params`.
    pub fn update(
        &mut self,
        raw_dt: f32,
        params: &mut Live2DParams,
        config: &Live2DPhysicsConfig,
        allow_auto_blink: [bool; 2],
    ) {
        let dt = raw_dt.clamp(0.0, 0.1);
        self.elapsed += dt;

        // 1. Auto-breath
        if config.breath_enabled {
            let amp = config.breath_amp.clamp(0.0, 2.0);
            let breath = (0.5 + 0.5 * amp * (self.elapsed * 1.82 * config.breath_speed).sin())
                .clamp(0.0, 1.0);
            params.set("ParamBreath", breath);
        }

        // 2. Subtle cat-ear LED pulse around current authored glow baseline
        if config.led_pulse {
            let base_glow = params.get("ParamCatEarGlow");
            if base_glow > 0.01 {
                let pulse = 1.0 + 0.06 * (self.elapsed * 2.4).sin();
                params.set("ParamCatEarGlow", (base_glow * pulse).clamp(0.0, 1.5));
            }
        }

        let factors = self.blink.advance(
            dt,
            config.blink_interval,
            [params.get("ParamAngleX"), params.get("ParamAngleY")],
            config.auto_blink && allow_auto_blink.iter().any(|&allowed| allowed),
        );
        for (i, id) in ["ParamEyeLOpen", "ParamEyeROpen"].iter().enumerate() {
            if allow_auto_blink[i] && factors[i] < 1. {
                params.set(id, params.get(id) * factors[i]);
            }
        }

        self.strands.update(raw_dt,params,config.enabled);
        if !config.enabled {
            for ch in &self.chains {
                for out in &ch.spec.outputs {
                    params.set(&out.param, 0.0);
                }
            }
            params.set("ParamBustX", 0.0);
            params.set("ParamBustY", 0.0);
            self.snapshot_prev(params);
            return;
        }

        // Compute parameter velocities for this frame
        let vel_dt = dt.max(1.0 / 120.0);
        let mut velocities: HashMap<String, f32> = HashMap::new();
        if self.has_prev {
            for (k, &prev_v) in &self.prev_params {
                let cur_v = params.get(k);
                velocities.insert(k.clone(), (cur_v - prev_v) / vel_dt);
            }
        }

        // Fixed-step accumulator (max 8 substeps per frame)
        self.accum = (self.accum + dt).min(self.step_dt * 8.0);
        let aquatic = (self.elapsed * 1.35).sin() * 0.14 + (self.elapsed * 0.68).cos() * 0.06;

        let mut stepped = false;
        while self.accum >= self.step_dt {
            self.accum -= self.step_dt;
            stepped = true;
            self.step_chains_once(params, &velocities, config, aquatic);
            self.step_bust_once(params, &velocities, config);
        }

        // Extrapolate / write pendulum outputs with sub-step smoothing
        let ahead = (self.accum / self.step_dt).clamp(0.0, 1.0);
        for active in &self.chains {
            let intensity_mult = match active.spec.intensity {
                PhysicsIntensity::None => 1.0,
                PhysicsIntensity::Cloth => config.cloth_intensity,
                PhysicsIntensity::Jelly => config.eye_jelly_intensity,
                PhysicsIntensity::Ear => config.ear_bounce,
            };
            let prev = active.chain.prev_outputs();
            let now = active.chain.outputs();
            for out in &active.spec.outputs {
                if out.node >= now.len() {
                    continue;
                }
                let raw_val = if stepped {
                    extend_soft(prev[out.node], now[out.node], ahead)
                } else {
                    now[out.node]
                };
                let mut val = raw_val * intensity_mult * active.spec.mix;
                if let Some(limit) = active.spec.limit.or(out.clamp) {
                    val = val.clamp(-limit, limit);
                } else {
                    val = val.clamp(-1.5, 1.5);
                }
                params.set(&out.param, val);
            }
        }

        if config.bust_enabled {
            params.set("ParamBustX", soft_limit(self.bust_x));
            params.set("ParamBustY", soft_limit(self.bust_y));
        } else {
            params.set("ParamBustX", 0.0);
            params.set("ParamBustY", 0.0);
        }

        self.snapshot_prev(params);
    }

    fn step_chains_once(
        &mut self,
        params: &mut Live2DParams,
        velocities: &HashMap<String, f32>,
        config: &Live2DPhysicsConfig,
        aquatic: f32,
    ) {
        let step_dt = self.step_dt;
        let head_scale = ((self.head_range.x + self.head_range.y) * 0.5).clamp(0.5, 2.0);

        for active in &mut self.chains {
            let spec = &active.spec;
            let mut target_angle = 0.0f32;
            for term in &spec.angle {
                target_angle += eval_angle_term(
                    term,
                    params,
                    aquatic,
                );
            }

            let mut impulse = 0.0f32;
            for term in &spec.r#move {
                impulse += eval_move_term(term, velocities);
            }

            if spec.hair_tuning {
                impulse *= self.hair_tuning.impulse / head_scale;
            }

            let stiff_mult = spec.stiffness
                * if spec.user_springs {
                    config.hair_stiffness
                } else {
                    1.0
                };
            let damp_mult = spec.damping
                * if spec.user_springs {
                    config.hair_damping
                } else {
                    1.0
                }
                * if spec.hair_tuning {
                    self.hair_tuning.damping
                } else {
                    1.0
                };

            active
                .chain
                .step(step_dt, target_angle, impulse, stiff_mult, damp_mult);

            // Immediately publish outputs so downstream chains in topological order can read them.
            let now = active.chain.outputs();
            for out in &spec.outputs {
                if out.node < now.len() {
                    params.set(&out.param, now[out.node]);
                }
            }
        }
    }

    fn step_bust_once(
        &mut self,
        params: &Live2DParams,
        velocities: &HashMap<String, f32>,
        config: &Live2DPhysicsConfig,
    ) {
        if !config.bust_enabled {
            self.bust_x = 0.0;
            self.bust_vx = 0.0;
            self.bust_y = 0.0;
            self.bust_vy = 0.0;
            return;
        }
        let dt = self.step_dt;
        let intensity = config.bust_intensity.clamp(0.0, 2.0);
        let softness = config.bust_softness.clamp(0.4, 2.0);
        let body_x = params.get("ParamBodyAngleX") / 15.0;
        let body_z = params.get("ParamBodyAngleZ") / 12.0;
        let breath = params.get("ParamBreath") - 0.5;

        let vx_in = velocities.get("ParamBodyAngleX").copied().unwrap_or(0.0) / 15.0
            + velocities.get("ParamBodyPosX").copied().unwrap_or(0.0) * 1.4
            + velocities.get("ParamAngleX").copied().unwrap_or(0.0) / 80.0;
        let vy_in = velocities.get("ParamBodyAngleY").copied().unwrap_or(0.0) / 10.0
            + velocities.get("ParamBodyPosY").copied().unwrap_or(0.0) * 1.8
            + velocities.get("ParamBreath").copied().unwrap_or(0.0) * 0.45
            + velocities.get("ParamAngleY").copied().unwrap_or(0.0) / 90.0;

        let target_x = (body_z * 0.28 - body_x * 0.16) * intensity;
        let target_y = (breath * 0.22) * intensity;

        let kx = 54.0 / softness;
        let ky = 68.0 / softness;
        let cx = 5.4 / softness.sqrt();
        let cy = 5.8 / softness.sqrt();

        let ax = (target_x - self.bust_x) * kx - vx_in.clamp(-8.0, 8.0) * 1.35 * intensity;
        let ay = (target_y - self.bust_y) * ky + vy_in.clamp(-8.0, 8.0) * 1.55 * intensity;

        self.bust_vx = (self.bust_vx + ax * dt) * (-cx * dt).exp();
        self.bust_vy = (self.bust_vy + ay * dt) * (-cy * dt).exp();
        self.bust_x = (self.bust_x + self.bust_vx * dt).clamp(-1.3, 1.3);
        self.bust_y = (self.bust_y + self.bust_vy * dt).clamp(-1.3, 1.3);
    }

    fn snapshot_prev(&mut self, params: &Live2DParams) {
        self.prev_params.clear();
        for (k, v) in params.iter() {
            self.prev_params.insert(k.to_owned(), v);
        }
        self.has_prev = true;
    }
}

fn eval_angle_term(
    term: &PhysicsTerm,
    params: &Live2DParams,
    aquatic: f32,
) -> f32 {
    if let Some(param) = &term.param {
        let range = param_range(param).max(1e-4);
        let center = term.center.unwrap_or_else(|| param_default(param));
        let v = (params.get(param) - center) / range;
        return v * term.weight;
    }
    if let Some(sig) = term.signal {
        let s = match sig {
            // Ambient wind is intentionally disabled for the studio.
            PhysicsSignal::Breeze1 | PhysicsSignal::Breeze2 => 0.0,
            PhysicsSignal::Aquatic => aquatic,
            PhysicsSignal::GravityX | PhysicsSignal::GravityY | PhysicsSignal::ShakeX | PhysicsSignal::ShakeY => 0.0,
        };
        return s * term.weight;
    }
    0.0
}

fn eval_move_term(term: &PhysicsTerm, velocities: &HashMap<String, f32>) -> f32 {
    if let Some(param) = &term.param {
        let range = param_range(param).max(1e-4);
        let mut vel = velocities.get(param).copied().unwrap_or(0.0) / range;
        if let Some(clamp) = term.clamp {
            vel = vel.clamp(-clamp, clamp);
        }
        if term.abs {
            vel = vel.abs();
        }
        return vel * term.weight;
    }
    0.0
}
