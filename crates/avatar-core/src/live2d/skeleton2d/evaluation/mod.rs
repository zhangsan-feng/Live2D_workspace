//! Portable SP2D graph configuration, independent of character anatomy.
mod constraints;
mod rules;

pub use constraints::*;
pub use rules::*;

use super::{MAX_TREE_BONES, Point, SkeletonRig, valid_point};
use crate::live2d::params::Live2DParams;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet};

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EvaluationMode {
    #[default]
    Legacy,
    Generic,
}

/// Optional parameter mapping overrides: arbitrary source range and neutral value.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct DriverRange {
    pub min: f32,
    pub neutral: f32,
    pub max: f32,
}

impl DriverRange {
    fn valid(self) -> bool {
        self.min.is_finite()
            && self.neutral.is_finite()
            && self.max.is_finite()
            && self.min < self.max
            && self.min <= self.neutral
            && self.neutral <= self.max
    }

    fn normalize(self, v: f32) -> f32 {
        let span = if v >= self.neutral {
            self.max - self.neutral
        } else {
            self.neutral - self.min
        };
        ((v - self.neutral) / span.max(1e-6)).clamp(-1.0, 1.0)
    }
}

/// Optional data-authored idle oscillators. Empty means no automatic movement.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct IdleChannel {
    pub parameter: String,
    pub amplitude: f32,
    pub frequency_hz: f32,
    #[serde(default)]
    pub phase: f32,
    #[serde(default)]
    pub bias: f32,
}

/// Living environmental wind field for Spine 4.2/4.3 physics constraints and dynamic bones.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct WindConfig {
    /// Steady directional breeze (canvas-space force units).
    pub base: Point,
    /// Primary gust oscillation amplitude.
    pub gust_amplitude: Point,
    /// Primary gust frequency in Hz.
    pub gust_frequency_hz: f32,
    /// Secondary harmonic turbulence factor (`0..=2`).
    pub turbulence: f32,
}

impl Default for WindConfig {
    fn default() -> Self {
        Self {
            base: [0.0, 0.0],
            gust_amplitude: [0.0, 0.0],
            gust_frequency_hz: 0.35,
            turbulence: 0.4,
        }
    }
}

impl WindConfig {
    pub fn valid(self) -> bool {
        self.base.iter().all(|v| v.is_finite() && v.abs() <= 1000.0)
            && self
                .gust_amplitude
                .iter()
                .all(|v| v.is_finite() && v.abs() <= 1000.0)
            && self.gust_frequency_hz.is_finite()
            && (0.0..=10.0).contains(&self.gust_frequency_hz)
            && self.turbulence.is_finite()
            && (0.0..=3.0).contains(&self.turbulence)
    }

    /// Evaluates organic multi-harmonic wind at `(time_sec, phase_offset)`.
    pub fn sample(self, time_sec: f32, phase_offset: f32) -> Point {
        let w = std::f32::consts::TAU * self.gust_frequency_hz;
        let primary = (time_sec * w + phase_offset).sin();
        let secondary = (time_sec * w * 1.73 + phase_offset * 1.41 + 1.1).sin();
        let swell = 0.5 + 0.5 * (time_sec * w * 0.43 + phase_offset * 0.35).cos();
        let wave = primary * (0.65 + 0.35 * swell) + secondary * (0.35 * self.turbulence);
        [
            self.base[0] + self.gust_amplitude[0] * wave,
            self.base[1] + self.gust_amplitude[1] * wave,
        ]
    }
}

/// Optional data-driven natural blinking oscillator for generic SP2D rigs.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AutoBlinkConfig {
    pub enabled: bool,
    pub left_param: String,
    pub right_param: String,
    pub interval_sec: f32,
    pub close_sec: f32,
    pub hold_sec: f32,
    pub open_sec: f32,
    pub asymmetry_sec: f32,
}

impl Default for AutoBlinkConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            left_param: "ParamEyeLOpen".into(),
            right_param: "ParamEyeROpen".into(),
            interval_sec: 3.6,
            close_sec: 0.065,
            hold_sec: 0.045,
            open_sec: 0.135,
            asymmetry_sec: 0.012,
        }
    }
}

impl AutoBlinkConfig {
    pub fn valid(&self) -> bool {
        !self.left_param.is_empty()
            && !self.right_param.is_empty()
            && self.interval_sec.is_finite()
            && (0.5..=30.0).contains(&self.interval_sec)
            && self.close_sec.is_finite()
            && (0.01..=1.0).contains(&self.close_sec)
            && self.hold_sec.is_finite()
            && (0.0..=1.0).contains(&self.hold_sec)
            && self.open_sec.is_finite()
            && (0.01..=1.0).contains(&self.open_sec)
            && self.asymmetry_sec.is_finite()
            && self.asymmetry_sec.abs() <= 0.25
    }

    /// Evaluates natural single + periodic double blink envelope `(left_factor, right_factor)`.
    pub fn sample_factors(&self, time_sec: f32) -> [f32; 2] {
        if !self.enabled || !time_sec.is_finite() || time_sec < 0.0 {
            return [1.0, 1.0];
        }
        let eval_eye = |t: f32| -> f32 {
            let period = self.interval_sec.max(0.8);
            let cycle = (t / period).floor();
            // Deterministic subtle cadence variation without RNG state.
            let jitter = ((cycle * 1.618034).sin() * 0.22) * period;
            let local = (t + jitter).rem_euclid(period);
            let blink_len = self.close_sec + self.hold_sec + self.open_sec;
            let env = |u: f32| -> f32 {
                if u < 0.0 || u >= blink_len {
                    1.0
                } else if u < self.close_sec {
                    let s = (u / self.close_sec).clamp(0.0, 1.0);
                    1.0 - s * s * (3.0 - 2.0 * s)
                } else if u < self.close_sec + self.hold_sec {
                    0.0
                } else {
                    let s = ((u - self.close_sec - self.hold_sec) / self.open_sec).clamp(0.0, 1.0);
                    s * s * (3.0 - 2.0 * s)
                }
            };
            let first = env(local - 0.8);
            // Every 4th cycle performs a natural double blink.
            let is_double = ((cycle as i64).rem_euclid(4)) == 2;
            let second = if is_double {
                env(local - (0.8 + blink_len + 0.14))
            } else {
                1.0
            };
            first.min(second)
        };
        [eval_eye(time_sec + self.asymmetry_sec), eval_eye(time_sec)]
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Sp2dEvaluation {
    pub mode: EvaluationMode,
    /// Evaluate in list order within each stage; later constraints see earlier writes.
    pub constraints: Vec<RigConstraint>,
    pub driver_ranges: BTreeMap<String, DriverRange>,
    pub idle: Vec<IdleChannel>,
    /// Canvas-space environmental forces, independent of model anatomy.
    pub gravity_direction: Point,
    pub wind: Point,
    /// Living dynamic wind gusts layered atop `wind`.
    pub wind_config: WindConfig,
    /// Optional generic auto-blink envelope.
    pub auto_blink: AutoBlinkConfig,
    /// Data-driven part opacity, visibility range, and bind-space pivot deform rules.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub part_rules: Vec<PartRule>,
    /// Data-driven shader glow / cheek blush rules.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub effect_rules: Vec<ShaderEffectRule>,
    /// Explicit opt-in for the legacy parameter-space Physics3 engine.
    pub parameter_physics: bool,
    /// Composes 2.5D volumetric face/head/eye/mouth/bust deformation beneath the SP2D
    /// skeleton, constraints, and Spine 4.2 physics (Live2D + Spine hybrid workflow).
    #[serde(default)]
    pub volumetric_25d: bool,
}

impl Default for Sp2dEvaluation {
    fn default() -> Self {
        Self {
            mode: Default::default(),
            constraints: Vec::new(),
            driver_ranges: BTreeMap::new(),
            idle: Vec::new(),
            gravity_direction: [0.0, 1.0],
            wind: [0.0; 2],
            wind_config: WindConfig::default(),
            auto_blink: AutoBlinkConfig::default(),
            part_rules: Vec::new(),
            effect_rules: Vec::new(),
            parameter_physics: false,
            volumetric_25d: false,
        }
    }
}

impl Sp2dEvaluation {
    pub fn generic(&self) -> bool {
        self.mode == EvaluationMode::Generic
    }

    pub fn effective_wind(&self, time_sec: f32, phase_offset: f32) -> Point {
        let gust = self.wind_config.sample(time_sec, phase_offset);
        [self.wind[0] + gust[0], self.wind[1] + gust[1]]
    }

    pub fn valid(&self, n: usize) -> bool {
        let mut ids = HashSet::new();
        valid_point(self.gravity_direction)
            && super::length(self.gravity_direction) > 1e-5
            && self.wind.iter().all(|v| v.is_finite() && v.abs() <= 1000.0)
            && self.wind_config.valid()
            && self.auto_blink.valid()
            && self.constraints.len() <= 256
            && self
                .constraints
                .iter()
                .all(|c| ids.insert(&c.id) && c.valid(n))
            && self.driver_ranges.len() <= 256
            && self
                .driver_ranges
                .iter()
                .all(|(k, r)| !k.is_empty() && k.len() <= 128 && r.valid())
            && self.idle.len() <= 256
            && self.idle.iter().all(|c| {
                !c.parameter.is_empty()
                    && c.parameter.len() <= 128
                    && c.amplitude.is_finite()
                    && c.amplitude.abs() <= 10000.0
                    && (0.0..=30.0).contains(&c.frequency_hz)
                    && c.phase.is_finite()
                    && c.bias.is_finite()
                    && c.bias.abs() <= 10000.0
            })
            && self.part_rules.len() <= 512
            && self.part_rules.iter().all(PartRule::valid)
            && self.effect_rules.len() <= 128
            && self.effect_rules.iter().all(ShaderEffectRule::valid)
    }

    pub fn driver_value(&self, id: &str, params: &Live2DParams) -> f32 {
        let raw = params.get(id);
        let range = self.driver_ranges.get(id).copied().or_else(|| {
            crate::live2d::params::param_def(id).map(|d| DriverRange {
                min: d.min,
                neutral: d.default_value,
                max: d.max,
            })
        });
        range.map_or(raw.clamp(-1.0, 1.0), |r| r.normalize(raw))
    }

    pub fn apply_idle(&self, time: f32, params: &mut Live2DParams) {
        self.apply_idle_scaled(time, 1.0, params);
    }

    pub fn apply_idle_scaled(&self, time: f32, strength: f32, params: &mut Live2DParams) {
        for c in &self.idle {
            let wave = (time * std::f32::consts::TAU * c.frequency_hz + c.phase).sin();
            params.set(
                &c.parameter,
                params.get(&c.parameter) + (c.bias + c.amplitude * wave) * strength,
            );
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BoneAnimationInput {
    pub rotation: f32,
    pub translation: Point,
    pub scale: Point,
}

impl Default for BoneAnimationInput {
    fn default() -> Self {
        Self {
            rotation: 0.0,
            translation: [0.0; 2],
            scale: [1.0; 2],
        }
    }
}

/// One time-sampled set of FK and constraint channels, shared by all runtime stages.
#[derive(Debug, Clone)]
pub struct RigAnimationInputs {
    pub bones: [BoneAnimationInput; MAX_TREE_BONES],
    pub constraint_mixes: BTreeMap<String, f32>,
}

impl Default for RigAnimationInputs {
    fn default() -> Self {
        Self {
            bones: [BoneAnimationInput::default(); MAX_TREE_BONES],
            constraint_mixes: BTreeMap::new(),
        }
    }
}

impl RigAnimationInputs {
    pub fn has_bone_channels(&self, rig: &SkeletonRig) -> bool {
        self.bones[..rig.bones.len()]
            .iter()
            .any(|b| *b != BoneAnimationInput::default())
    }
}

/// Explicit contribution to a geometry vertex, in the bone's bind-local basis
/// (along its rest axis, then perpendicular), measured in canvas pixels.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct LocalVertexInfluence {
    pub bone: usize,
    pub weight: f32,
    pub local: Point,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MeshVertexBinding {
    pub vertex: usize,
    pub influences: Vec<LocalVertexInfluence>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MeshVertexSkin {
    pub vertex_count: usize,
    /// Sorted by geometry vertex index; matching mesh topology is required.
    pub bindings: Vec<MeshVertexBinding>,
}

impl MeshVertexSkin {
    pub fn valid(&self, bones: usize) -> bool {
        self.vertex_count > 0
            && self.vertex_count <= 65536
            && self.bindings.len() <= self.vertex_count
            && self
                .bindings
                .windows(2)
                .all(|pair| pair[0].vertex < pair[1].vertex)
            && self.bindings.iter().all(|v| {
                v.vertex < self.vertex_count
                    && v.influences.len() <= 32
                    && v.influences.iter().all(|i| {
                        i.bone < bones && (0.0..=1.0).contains(&i.weight) && valid_point(i.local)
                    })
                    && v.influences.iter().map(|i| i.weight).sum::<f32>() <= 1.00001
            })
    }

    pub fn remove_bone(&mut self, removed: usize) {
        for binding in &mut self.bindings {
            binding.influences.retain_mut(|i| {
                if i.bone == removed {
                    false
                } else {
                    if i.bone > removed {
                        i.bone -= 1;
                    }
                    true
                }
            });
        }
    }
}
