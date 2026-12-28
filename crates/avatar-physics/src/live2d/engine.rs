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
    // Auto-blink state machine
    blink_timer: f32,
    blink_interval: f32,
    blink_phase: f32,
    blink_active: bool,
    blink_double: bool,
    rng_state: u32,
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
            blink_timer: 0.0,
            blink_interval: 2.8,
            blink_phase: 0.0,
            blink_active: false,
            blink_double: false,
            rng_state: 0x9E37_79B9,
        };
        engine.set_chains(None, None);
        engine
    }

    pub fn set_chains(&mut self, custom: Option<&[PhysicsChainSpec]>, fps: Option<f32>) {
        let specs = match custom {
            Some(c) if !c.is_empty() => c.to_vec(),
            _ => default_physics_chains(),
        };
        self.chains = specs
            .into_iter()
            .map(|spec| {
                let chain = MultiPendulumChain::new(spec.nodes.clone());
                ActiveChain { spec, chain }
            })
            .collect();
        let target_fps = fps.unwrap_or(60.0).clamp(30.0, 120.0);
        self.step_dt = 1.0 / target_fps;
        self.reset();
    }

    pub fn set_hair_tuning(&mut self, tuning: HairPhysicsTuning) {
        self.hair_tuning = tuning;
    }

    pub fn set_head_range(&mut self, range: Option<HeadRangeConfig>) {
        self.head_range = range.unwrap_or_default();
    }

    pub fn reset(&mut self) {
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
        self.blink_timer = 0.0;
        self.blink_phase = 0.0;
        self.blink_active = false;
        self.blink_double = false;
    }

    fn next_rand(&mut self) -> f32 {
        // xorshift32 for deterministic, dependency-free blink intervals
        let mut x = self.rng_state;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.rng_state = x;
        (x as f32) / (u32::MAX as f32)
    }

    /// Advances breathing, auto-blink, pendulum chains, and bust spring, writing results into `params`.
    pub fn update(
        &mut self,
        raw_dt: f32,
        params: &mut Live2DParams,
        config: &Live2DPhysicsConfig,
        allow_auto_blink: bool,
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

        // 3. Natural auto-blink (only modulates eyes that are currently open)
        if config.auto_blink && allow_auto_blink {
            let blink_mult = self.step_auto_blink(dt, config.blink_interval);
            if blink_mult < 0.999 {
                let l = params.get("ParamEyeLOpen") * blink_mult;
                let r = params.get("ParamEyeROpen") * blink_mult;
                params.set("ParamEyeLOpen", l);
                params.set("ParamEyeROpen", r);
            }
        } else {
            self.blink_active = false;
            self.blink_phase = 0.0;
        }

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
        let breeze1 = (self.elapsed * 1.15).sin() * 0.06 + (self.elapsed * 2.3).cos() * 0.025;
        let breeze2 = (self.elapsed * 0.85 + 1.1).sin() * 0.07 + (self.elapsed * 1.7).cos() * 0.03;
        let aquatic = (self.elapsed * 1.35).sin() * 0.14 + (self.elapsed * 0.68).cos() * 0.06;

        let mut stepped = false;
        while self.accum >= self.step_dt {
            self.accum -= self.step_dt;
            stepped = true;
            self.step_chains_once(params, &velocities, config, breeze1, breeze2, aquatic);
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
        breeze1: f32,
        breeze2: f32,
        aquatic: f32,
    ) {
        let step_dt = self.step_dt;
        let wind_scale = 1.0f32;
        let head_scale = ((self.head_range.x + self.head_range.y) * 0.5).clamp(0.5, 2.0);

        for active in &mut self.chains {
            let spec = &active.spec;
            let mut target_angle = 0.0f32;
            for term in &spec.angle {
                target_angle += eval_angle_term(
                    term,
                    params,
                    breeze1 * wind_scale,
                    breeze2 * wind_scale,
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

    fn step_auto_blink(&mut self, dt: f32, base_interval: f32) -> f32 {
        if !self.blink_active {
            self.blink_timer += dt;
            if self.blink_timer >= self.blink_interval {
                self.blink_timer = 0.0;
                self.blink_active = true;
                self.blink_phase = 0.0;
                self.blink_double = self.next_rand() < 0.16;
                let base = base_interval.clamp(1.2, 8.0);
                self.blink_interval = base * (0.65 + self.next_rand() * 0.75);
            }
            return 1.0;
        }
        // Smooth asymmetric blink (~0.19s: close 0.075s, hold 0.025s, open 0.09s)
        self.blink_phase += dt;
        let close_t = 0.075f32;
        let hold_t = 0.025f32;
        let open_t = 0.090f32;
        let total = close_t + hold_t + open_t;

        if self.blink_phase >= total {
            if self.blink_double {
                self.blink_double = false;
                self.blink_phase = 0.0;
            } else {
                self.blink_active = false;
                self.blink_phase = 0.0;
            }
            return 1.0;
        }

        if self.blink_phase < close_t {
            let u = self.blink_phase / close_t;
            (u * std::f32::consts::FRAC_PI_2).cos().max(0.0)
        } else if self.blink_phase < close_t + hold_t {
            0.0
        } else {
            let u = (self.blink_phase - close_t - hold_t) / open_t;
            (u * std::f32::consts::FRAC_PI_2).sin().clamp(0.0, 1.0)
        }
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
    breeze1: f32,
    breeze2: f32,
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
            PhysicsSignal::Breeze1 => breeze1,
            PhysicsSignal::Breeze2 => breeze2,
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
