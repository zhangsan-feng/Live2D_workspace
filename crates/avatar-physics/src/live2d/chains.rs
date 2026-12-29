//! Coupled N-node damped pendulum chain and default Live2D Physics3 chain presets.

use avatar_core::live2d::{
    manifest::{PhysicsChainSpec, PhysicsIntensity, PhysicsNode, PhysicsOutput, PhysicsSignal, PhysicsTerm},
    math::soft_limit,
    params::param_range,
};

#[derive(Debug, Clone, Copy, Default)]
struct PendulumNodeState {
    angle: f32,
    vel: f32,
    prev_angle: f32,
}

/// Exact Rust port of `banana-live2d-player`'s `MultiPendulumChain`.
#[derive(Debug, Clone)]
pub struct MultiPendulumChain {
    configs: Vec<PhysicsNode>,
    nodes: Vec<PendulumNodeState>,
    prev_outputs: Vec<f32>,
    outputs: Vec<f32>,
}

impl MultiPendulumChain {
    pub fn new(configs: Vec<PhysicsNode>) -> Self {
        let len = configs.len();
        Self {
            configs,
            nodes: vec![PendulumNodeState::default(); len],
            prev_outputs: vec![0.0; len],
            outputs: vec![0.0; len],
        }
    }

    pub fn reset(&mut self) {
        for n in &mut self.nodes {
            *n = PendulumNodeState::default();
        }
        self.prev_outputs.fill(0.0);
        self.outputs.fill(0.0);
    }

    /// Advances all coupled segments by `dt` seconds and caches prev/current outputs.
    pub fn step(
        &mut self,
        dt: f32,
        target_angle: f32,
        root_impulse: f32,
        stiffness_mult: f32,
        damping_mult: f32,
    ) {
        self.prev_outputs.copy_from_slice(&self.outputs);
        let mut parent_accel = root_impulse;
        let mut parent_angle = target_angle;
        let safe_dt = dt.max(0.001);

        for i in 0..self.nodes.len() {
            let cfg = self.configs[i];
            let st = &mut self.nodes[i];
            if !st.vel.is_finite() || !st.angle.is_finite() {
                st.vel = 0.0;
                st.angle = 0.0;
            }
            st.prev_angle = st.angle;
            let raw_k = cfg.stiffness * stiffness_mult / cfg.length.max(0.35);
            let max_k = if dt > 0.0 && dt.is_finite() {
                2.0 / (dt * dt)
            } else {
                raw_k
            };
            let k = if raw_k.is_finite() {
                raw_k.clamp(0.0, max_k)
            } else {
                0.0
            };
            let raw_c = cfg.damping * damping_mult;
            let c = if raw_c.is_finite() { raw_c.max(0.0) } else { 0.0 };

            let force = (parent_angle - st.angle) * k + parent_accel * cfg.reaction;
            st.vel += force * dt;
            st.vel *= (-c * dt).exp();
            st.angle += st.vel * dt;

            if st.angle > 1.35 {
                st.angle = 1.35;
                st.vel *= -0.2;
            } else if st.angle < -1.35 {
                st.angle = -1.35;
                st.vel *= -0.2;
            }

            let seg_vel = (st.angle - st.prev_angle) / safe_dt;
            parent_accel = parent_accel * 0.45 + seg_vel * 0.95;
            parent_angle = st.angle * 0.85 + target_angle * 0.15;
            self.outputs[i] = soft_limit(st.angle * cfg.scale);
        }
    }

    pub fn prev_outputs(&self) -> &[f32] {
        &self.prev_outputs
    }

    pub fn outputs(&self) -> &[f32] {
        &self.outputs
    }
}

fn a(param: &str, per_unit: f32) -> PhysicsTerm {
    PhysicsTerm {
        param: Some(param.to_owned()),
        signal: None,
        weight: per_unit * param_range(param),
        center: None,
        clamp: None,
        abs: false,
    }
}

fn m(param: &str, per_unit_per_sec: f32, clamp: Option<f32>, abs: bool) -> PhysicsTerm {
    PhysicsTerm {
        param: Some(param.to_owned()),
        signal: None,
        weight: per_unit_per_sec * param_range(param),
        center: None,
        clamp,
        abs,
    }
}

fn sig(signal: PhysicsSignal, weight: f32) -> PhysicsTerm {
    PhysicsTerm {
        param: None,
        signal: Some(signal),
        weight,
        center: None,
        clamp: None,
        abs: false,
    }
}

fn node(length: f32, reaction: f32, damping: f32, stiffness: f32, scale: f32) -> PhysicsNode {
    PhysicsNode {
        length,
        reaction,
        damping,
        stiffness,
        scale,
    }
}

fn out(param: &str, node: usize, clamp: Option<f32>) -> PhysicsOutput {
    PhysicsOutput {
        param: param.to_owned(),
        node,
        clamp,
    }
}

fn head_tilt(k: f32) -> Vec<PhysicsTerm> {
    vec![
        a("ParamAngleZ", 0.72 / 30.0 * k),
        a("ParamBodyAngleZ", 0.35 / 15.0 * k),
        sig(PhysicsSignal::GravityX, 0.72 * k),
    ]
}

fn hair_move(k: f32) -> Vec<PhysicsTerm> {
    vec![
        m("ParamAngleX", -0.272 * k, None, false),
        m("ParamAngleZ", -0.4 * k, None, false),
        m("ParamBodyAngleZ", -0.512 * k, None, false),
        m("ParamBodyPosX", -7.5 * k, Some(8.0), false),
        sig(PhysicsSignal::ShakeX, -14.0 * k),
    ]
}

fn body_tilt(k: f32) -> Vec<PhysicsTerm> {
    vec![
        a("ParamBodyAngleZ", 0.52 / 12.0 * k),
        a("ParamBodyAngleX", -0.25 / 15.0 * k),
        sig(PhysicsSignal::GravityX, 0.68 * k),
    ]
}

fn cloth_move(k: f32) -> Vec<PhysicsTerm> {
    vec![
        m("ParamBodyAngleX", -0.756 * k, None, false),
        m("ParamBodyAngleZ", -0.99 * k, None, false),
        m("ParamAngleX", -0.008 * 18.0 * k, None, false),
        m("ParamBodyPosX", -9.5 * k, Some(8.0), false),
        sig(PhysicsSignal::ShakeX, -16.0 * k),
    ]
}

/// Built-in default physics chains matching `banana-live2d-player`'s `DEFAULT_PHYSICS_CHAINS`.
pub fn default_physics_chains() -> Vec<PhysicsChainSpec> {
    let mut hair_front_angle = head_tilt(0.68);
    hair_front_angle.push(sig(PhysicsSignal::Breeze1, 0.75));

    let mut hair_side_angle = head_tilt(1.0);
    hair_side_angle.push(sig(PhysicsSignal::Breeze1, 1.0));

    let mut hair_back_angle = head_tilt(0.92);
    hair_back_angle.push(a("ParamAngleX", -0.25 / 30.0));
    hair_back_angle.push(sig(PhysicsSignal::Breeze2, 1.0));

    let mut ahoge_angle = head_tilt(0.85);
    ahoge_angle.extend([
        sig(PhysicsSignal::Breeze1, 1.6),
        a("ParamEyeLSmile", 0.1),
        a("ParamEyeRSmile", 0.1),
        a("ParamEyeStarry", 0.28),
    ]);

    let mut skirt_angle = body_tilt(1.0);
    skirt_angle.push(sig(PhysicsSignal::Breeze2, 0.65));

    let mut ribbon_angle = body_tilt(1.15);
    ribbon_angle.push(sig(PhysicsSignal::Breeze1, 1.25));

    vec![
        PhysicsChainSpec {
        strand: None,
            id: "hair_front".to_owned(),
            nodes: vec![node(0.8, 0.95, 6.4, 52.0, 1.0)],
            angle: hair_front_angle,
            r#move: hair_move(0.85),
            user_springs: true,
            stiffness: 1.0,
            damping: 1.0,
            intensity: PhysicsIntensity::None,
            hair_tuning: true,
            limit: None,
            mix: 1.0,
            outputs: vec![out("ParamHairFront", 0, None)],
        },
        PhysicsChainSpec {
        strand: None,
            id: "hair_side".to_owned(),
            nodes: vec![node(0.95, 1.0, 5.5, 46.0, 0.85), node(1.25, 1.15, 4.4, 36.0, 1.15)],
            angle: hair_side_angle,
            r#move: hair_move(1.15),
            user_springs: true,
            stiffness: 1.0,
            damping: 1.0,
            intensity: PhysicsIntensity::None,
            hair_tuning: true,
            limit: None,
            mix: 1.0,
            outputs: vec![out("ParamHairSide1", 0, None), out("ParamHairSide2", 1, None)],
        },
        PhysicsChainSpec {
        strand: None,
            id: "hair_back".to_owned(),
            nodes: vec![node(1.15, 0.92, 5.0, 38.0, 0.85), node(1.45, 1.1, 4.0, 30.0, 1.15)],
            angle: hair_back_angle,
            r#move: hair_move(0.95),
            user_springs: true,
            stiffness: 1.0,
            damping: 1.0,
            intensity: PhysicsIntensity::None,
            hair_tuning: true,
            limit: None,
            mix: 1.0,
            outputs: vec![out("ParamHairBack1", 0, None), out("ParamHairBack2", 1, None)],
        },
        PhysicsChainSpec {
        strand: None,
            id: "ahoge".to_owned(),
            nodes: vec![node(0.65, 1.45, 3.6, 68.0, 1.15)],
            angle: ahoge_angle,
            r#move: vec![
                m("ParamAngleX", -0.432, None, false),
                m("ParamAngleZ", -0.038 * 18.0, None, false),
                m("ParamAngleY", 0.022 * 18.0, None, false),
                m("ParamBodyPosX", -9.0, Some(8.0), false),
                m("ParamBodyPosY", 6.5, Some(8.0), false),
                m("ParamBodyPosZ", 3.2, Some(8.0), false),
                sig(PhysicsSignal::ShakeX, -16.0),
                sig(PhysicsSignal::ShakeY, 14.0),
            ],
            user_springs: true,
            stiffness: 1.0,
            damping: 1.0,
            intensity: PhysicsIntensity::None,
            hair_tuning: true,
            limit: None,
            mix: 1.0,
            outputs: vec![out("ParamAhoge", 0, None)],
        },
        PhysicsChainSpec {
        strand: None,
            id: "cat_ear".to_owned(),
            nodes: vec![node(0.6, 1.25, 5.4, 88.0, 1.0)],
            angle: vec![a("ParamBreath", 0.14), sig(PhysicsSignal::GravityY, 0.16)],
            r#move: vec![
                m("ParamAngleY", -0.72, None, false),
                m("ParamAngleZ", 0.28, None, true),
                m("ParamBodyPosY", 7.5, Some(8.0), false),
                m("ParamBodyPosZ", 3.8, Some(8.0), false),
                sig(PhysicsSignal::ShakeY, 14.0),
            ],
            user_springs: true,
            stiffness: 1.0,
            damping: 1.0,
            intensity: PhysicsIntensity::Ear,
            hair_tuning: false,
            limit: None,
            mix: 1.0,
            outputs: vec![out("ParamCatEarBounce", 0, None)],
        },
        PhysicsChainSpec {
        strand: None,
            id: "eye_jelly_x".to_owned(),
            nodes: vec![node(0.55, 1.35, 4.2, 95.0, 1.0)],
            angle: Vec::new(),
            r#move: vec![
                m("ParamEyeBallX", -0.95 * 18.0, None, false),
                m("ParamAngleX", -0.016 * 18.0, None, false),
                m("ParamAngleZ", -0.018 * 18.0, None, false),
                m("ParamBodyPosX", -5.0, Some(8.0), false),
                sig(PhysicsSignal::ShakeX, -12.0),
            ],
            user_springs: false,
            stiffness: 1.0,
            damping: 0.85,
            intensity: PhysicsIntensity::Jelly,
            hair_tuning: false,
            limit: None,
            mix: 1.0,
            outputs: vec![out("ParamEyeJellyX", 0, None)],
        },
        PhysicsChainSpec {
        strand: None,
            id: "eye_jelly_y".to_owned(),
            nodes: vec![node(0.55, 1.45, 4.0, 98.0, 1.0)],
            angle: Vec::new(),
            r#move: vec![
                m("ParamEyeBallY", -0.95 * 18.0, None, false),
                m("ParamAngleY", 0.018 * 18.0, None, false),
                m("ParamEyeLOpen", 9.9 / 2.0, None, false),
                m("ParamEyeROpen", 9.9 / 2.0, None, false),
                m("ParamBodyPosY", 4.5, Some(8.0), false),
                m("ParamBodyPosZ", 2.2, Some(8.0), false),
                sig(PhysicsSignal::ShakeY, 12.0),
            ],
            user_springs: false,
            stiffness: 1.0,
            damping: 0.85,
            intensity: PhysicsIntensity::Jelly,
            hair_tuning: false,
            limit: None,
            mix: 1.0,
            outputs: vec![out("ParamEyeJellyY", 0, None)],
        },
        PhysicsChainSpec {
        strand: None,
            id: "lash_wiggle".to_owned(),
            nodes: vec![node(0.45, 1.5, 5.8, 120.0, 1.0)],
            angle: Vec::new(),
            r#move: vec![
                m("ParamEyeLOpen", 11.52 / 2.0, None, false),
                m("ParamEyeROpen", 11.52 / 2.0, None, false),
                m("ParamAngleZ", -0.288, None, false),
            ],
            user_springs: false,
            stiffness: 1.0,
            damping: 1.0,
            intensity: PhysicsIntensity::Jelly,
            hair_tuning: false,
            limit: None,
            mix: 1.0,
            outputs: vec![out("ParamLashWiggle", 0, None)],
        },
        PhysicsChainSpec {
        strand: None,
            id: "skirt".to_owned(),
            nodes: vec![node(1.45, 0.95, 4.3, 32.0, 1.05), node(1.85, 1.15, 3.4, 24.0, 1.2)],
            angle: skirt_angle,
            r#move: cloth_move(1.0),
            user_springs: true,
            stiffness: 0.9,
            damping: 1.0,
            intensity: PhysicsIntensity::Cloth,
            hair_tuning: false,
            limit: None,
            mix: 1.0,
            outputs: vec![out("ParamSkirtSway", 0, None), out("ParamSkirtSway2", 1, None)],
        },
        PhysicsChainSpec {
        strand: None,
            id: "ribbon".to_owned(),
            nodes: vec![node(1.1, 1.15, 3.8, 34.0, 0.85), node(1.4, 1.35, 3.1, 26.0, 1.2)],
            angle: ribbon_angle,
            r#move: cloth_move(1.32),
            user_springs: true,
            stiffness: 0.85,
            damping: 0.92,
            intensity: PhysicsIntensity::Cloth,
            hair_tuning: false,
            limit: None,
            mix: 1.0,
            outputs: vec![out("ParamRibbonSway", 1, None)],
        },
        PhysicsChainSpec {
        strand: None,
            id: "tail".to_owned(),
            nodes: vec![
                node(1.05, 0.9, 3.4, 28.0, 0.85),
                node(1.35, 1.15, 2.8, 22.0, 1.05),
                node(1.65, 1.35, 2.3, 17.0, 1.2),
            ],
            angle: vec![
                a("ParamBodyAngleZ", 0.48 / 12.0),
                a("ParamBodyAngleX", -0.25 / 15.0),
                sig(PhysicsSignal::GravityX, 0.65),
                sig(PhysicsSignal::Aquatic, 1.0),
            ],
            r#move: vec![
                m("ParamBodyAngleX", -0.768, None, false),
                m("ParamBodyAngleZ", -0.832, None, false),
                m("ParamBodyPosX", -8.5, Some(8.0), false),
                sig(PhysicsSignal::ShakeX, -14.0),
            ],
            user_springs: true,
            stiffness: 0.78,
            damping: 0.82,
            intensity: PhysicsIntensity::Cloth,
            hair_tuning: false,
            limit: None,
            mix: 1.0,
            outputs: vec![out("ParamTailSway", 2, Some(1.2))],
        },
        PhysicsChainSpec {
        strand: None,
            id: "head_pendant".to_owned(),
            nodes: vec![node(0.85, 1.0, 4.6, 52.0, 0.9)],
            angle: vec![sig(PhysicsSignal::GravityX, 0.72)],
            r#move: hair_move(1.15),
            user_springs: true,
            stiffness: 1.0,
            damping: 1.0,
            intensity: PhysicsIntensity::None,
            hair_tuning: true,
            limit: None,
            mix: 1.0,
            outputs: vec![out("ParamHeadPendant", 0, None)],
        },
    ]
}
