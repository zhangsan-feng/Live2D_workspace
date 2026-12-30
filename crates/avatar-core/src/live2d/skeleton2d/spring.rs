//! Per-bone spring physics tuning and parameter driver definitions for the shared 2D skeleton.
use serde::{Deserialize, Serialize};
use std::f32::consts::PI;

use super::core::Point;

fn is_zero_f32(v: &f32) -> bool {
    v.abs() < 1e-6
}

fn default_inertia() -> f32 {
    1.0
}

fn default_coupling() -> f32 {
    0.65
}

fn default_stretch_stiffness() -> f32 {
    42.0
}

fn default_stretch_damping() -> f32 {
    6.0
}

fn default_driver_damping() -> f32 {
    0.65
}

fn default_driver_response() -> f32 {
    1.0
}

/// Per-bone angular, chain-coupled, axial-stretch, and 2D jelly spring parameters
/// for dynamic 2D skeleton simulation.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct BoneSpringParams {
    pub stiffness: f32,
    pub damping: f32,
    pub wind: f32,
    pub gravity: f32,
    /// Scales how strongly parent joint 2D acceleration excites this bone (`0..=4`).
    #[serde(default = "default_inertia")]
    pub inertia: f32,
    /// Parent-to-child chain wave propagation factor (`0..=1.5`).
    #[serde(default = "default_coupling")]
    pub coupling: f32,
    /// Maximum axial squash/stretch bounce fraction along the bone axis (`0..=0.35`).
    /// `0.0` keeps strict rigid bone length.
    #[serde(default)]
    pub stretch: f32,
    /// Spring stiffness for axial squash/stretch (`1..=200`).
    #[serde(default = "default_stretch_stiffness")]
    pub stretch_stiffness: f32,
    /// Damping ratio/rate for axial squash/stretch (`0.5..=40`).
    #[serde(default = "default_stretch_damping")]
    pub stretch_damping: f32,
    /// Optional 2D translational jelly bounce radius in canvas pixels (`0..=48`).
    /// Used for soft-body parts such as eye highlights, pupils, or bust/cheek springs.
    #[serde(default)]
    pub jelly_radius: f32,
}

impl Default for BoneSpringParams {
    fn default() -> Self {
        Self {
            stiffness: 26.0,
            damping: 4.8,
            wind: 1.0,
            gravity: 0.0,
            inertia: default_inertia(),
            coupling: default_coupling(),
            stretch: 0.0,
            stretch_stiffness: default_stretch_stiffness(),
            stretch_damping: default_stretch_damping(),
            jelly_radius: 0.0,
        }
    }
}

impl BoneSpringParams {
    /// Cascading spring preset for hair strands (`segment_t` in `0..=1` from root to tip).
    pub fn hair_strand(segment_t: f32) -> Self {
        let t = segment_t.clamp(0.0, 1.0);
        Self {
            stiffness: 38.0 - t * 14.0,
            damping: 5.4 - t * 1.4,
            wind: 0.0,
            gravity: 4.0 + t * 4.0,
            inertia: 1.0 + t * 0.45,
            coupling: 0.72 + t * 0.25,
            stretch: 0.05 + t * 0.05,
            stretch_stiffness: 46.0 - t * 8.0,
            stretch_damping: 5.8 - t * 0.8,
            jelly_radius: 0.0,
        }
    }

    /// Subtle elastic preset for forehead bangs.
    pub fn bangs() -> Self {
        Self {
            stiffness: 44.0,
            damping: 6.2,
            wind: 0.0,
            gravity: 2.0,
            inertia: 0.85,
            coupling: 0.5,
            stretch: 0.045,
            stretch_stiffness: 54.0,
            stretch_damping: 6.8,
            jelly_radius: 0.0,
        }
    }

    /// Lively bouncy preset for ahoge / cowlick strands.
    pub fn ahoge() -> Self {
        Self {
            stiffness: 52.0,
            damping: 3.4,
            wind: 0.0,
            gravity: 1.5,
            inertia: 1.55,
            coupling: 0.85,
            stretch: 0.14,
            stretch_stiffness: 62.0,
            stretch_damping: 4.2,
            jelly_radius: 0.0,
        }
    }

    /// Flowing cloth/skirt/ribbon preset (`segment_t` in `0..=1` from root to hem).
    pub fn cloth(segment_t: f32, gravity: f32) -> Self {
        let t = segment_t.clamp(0.0, 1.0);
        Self {
            stiffness: 28.0 - t * 9.0,
            damping: 4.6 - t * 1.0,
            wind: 0.0,
            gravity: gravity.clamp(0.0, 40.0),
            inertia: 1.15 + t * 0.45,
            coupling: 0.78 + t * 0.22,
            stretch: 0.04 + t * 0.04,
            stretch_stiffness: 38.0,
            stretch_damping: 5.2,
            jelly_radius: 0.0,
        }
    }

    /// Crisp pendulum preset for earrings and head tassels.
    pub fn pendant() -> Self {
        Self {
            stiffness: 34.0,
            damping: 3.8,
            wind: 0.0,
            gravity: 12.0,
            inertia: 1.3,
            coupling: 0.7,
            stretch: 0.03,
            stretch_stiffness: 60.0,
            stretch_damping: 7.0,
            jelly_radius: 0.0,
        }
    }

    /// 2D soft-body jelly preset (e.g. eye highlights, pupils, bust/cheek bounce).
    pub fn jelly(radius_px: f32) -> Self {
        Self {
            stiffness: 68.0,
            damping: 4.5,
            wind: 0.0,
            gravity: 0.0,
            inertia: 1.4,
            coupling: 0.35,
            stretch: 0.08,
            stretch_stiffness: 78.0,
            stretch_damping: 4.8,
            jelly_radius: radius_px.clamp(0.5, 48.0),
        }
    }

    pub fn valid(self) -> bool {
        self.stiffness.is_finite()
            && (1.0..=120.0).contains(&self.stiffness)
            && self.damping.is_finite()
            && (0.5..=30.0).contains(&self.damping)
            && self.wind.is_finite()
            && (0.0..=4.0).contains(&self.wind)
            && self.gravity.is_finite()
            && (0.0..=40.0).contains(&self.gravity)
            && self.inertia.is_finite()
            && (0.0..=4.0).contains(&self.inertia)
            && self.coupling.is_finite()
            && (0.0..=1.5).contains(&self.coupling)
            && self.stretch.is_finite()
            && (0.0..=0.35).contains(&self.stretch)
            && self.stretch_stiffness.is_finite()
            && (1.0..=200.0).contains(&self.stretch_stiffness)
            && self.stretch_damping.is_finite()
            && (0.5..=40.0).contains(&self.stretch_damping)
            && self.jelly_radius.is_finite()
            && (0.0..=48.0).contains(&self.jelly_radius)
    }
}

/// Optional Live2D parameter driving a bone's local rotation, translation, and/or scale,
/// with optional second-order spring dynamics for elastic follow-through and overshoot.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BoneParamDriver {
    pub param: String,
    /// Local rotation delta (radians) when the parameter is `+1.0`.
    pub positive_rad: f32,
    /// Local rotation delta (radians) when the parameter is `-1.0`.
    pub negative_rad: f32,
    /// Optional local X translation (canvas pixels) per normalized parameter unit.
    #[serde(default, skip_serializing_if = "is_zero_f32")]
    pub translate_x: f32,
    /// Optional local Y translation (canvas pixels) per normalized parameter unit.
    #[serde(default, skip_serializing_if = "is_zero_f32")]
    pub translate_y: f32,
    /// Optional axial scale delta (`along_scale = 1 + v * scale_x`) per normalized unit.
    #[serde(default, skip_serializing_if = "is_zero_f32")]
    pub scale_x: f32,
    /// Optional lateral scale delta (`across_scale = 1 + v * scale_y`) per normalized unit.
    #[serde(default, skip_serializing_if = "is_zero_f32")]
    pub scale_y: f32,
    /// Optional second-order spring frequency in Hz (`0.0` = instant/no spring filter).
    #[serde(default, skip_serializing_if = "is_zero_f32")]
    pub spring_freq: f32,
    /// Second-order damping ratio (`< 1.0` produces underdamped elastic overshoot).
    #[serde(default = "default_driver_damping")]
    pub spring_damping: f32,
    /// Second-order initial response (`1.0` = standard, `> 1.0` = snappy overshoot).
    #[serde(default = "default_driver_response")]
    pub spring_response: f32,
}

impl BoneParamDriver {
    pub fn new(param: impl Into<String>, positive_rad: f32, negative_rad: f32) -> Self {
        Self {
            param: param.into(),
            positive_rad,
            negative_rad,
            translate_x: 0.0,
            translate_y: 0.0,
            scale_x: 0.0,
            scale_y: 0.0,
            spring_freq: 0.0,
            spring_damping: default_driver_damping(),
            spring_response: default_driver_response(),
        }
    }

    pub fn symmetric(param: impl Into<String>, max_rad: f32) -> Self {
        Self::new(param, max_rad, -max_rad)
    }

    /// Creates a pure translation/scale driver (e.g. eye pupil gaze or breathing squash).
    pub fn translation(param: impl Into<String>, translate_x: f32, translate_y: f32) -> Self {
        Self {
            param: param.into(),
            positive_rad: 0.0,
            negative_rad: 0.0,
            translate_x,
            translate_y,
            scale_x: 0.0,
            scale_y: 0.0,
            spring_freq: 0.0,
            spring_damping: default_driver_damping(),
            spring_response: default_driver_response(),
        }
    }

    pub fn with_translation(mut self, translate_x: f32, translate_y: f32) -> Self {
        self.translate_x = translate_x;
        self.translate_y = translate_y;
        self
    }

    pub fn with_spring(mut self, freq_hz: f32, damping: f32, response: f32) -> Self {
        self.spring_freq = freq_hz;
        self.spring_damping = damping;
        self.spring_response = response;
        self
    }

    pub fn with_scale(mut self, scale_x: f32, scale_y: f32) -> Self {
        self.scale_x = scale_x;
        self.scale_y = scale_y;
        self
    }

    pub fn has_spring(&self) -> bool {
        self.spring_freq > 1e-4
    }

    pub fn valid(&self) -> bool {
        !self.param.is_empty()
            && self.param.len() <= 64
            && self.positive_rad.is_finite()
            && self.negative_rad.is_finite()
            && self.positive_rad.abs() <= PI
            && self.negative_rad.abs() <= PI
            && self.translate_x.is_finite()
            && self.translate_x.abs() <= 500.0
            && self.translate_y.is_finite()
            && self.translate_y.abs() <= 500.0
            && self.scale_x.is_finite()
            && self.scale_x.abs() <= 1.0
            && self.scale_y.is_finite()
            && self.scale_y.abs() <= 1.0
            && self.spring_freq.is_finite()
            && (0.0..=30.0).contains(&self.spring_freq)
            && self.spring_damping.is_finite()
            && (0.1..=3.0).contains(&self.spring_damping)
            && self.spring_response.is_finite()
            && (-2.0..=3.0).contains(&self.spring_response)
    }

    /// Evaluates the local rotation offset for a normalized parameter value (`-1..=1`).
    pub fn eval(&self, value: f32) -> f32 {
        if !value.is_finite() || value.abs() < 1e-6 {
            return 0.0;
        }
        let v = value.clamp(-1.0, 1.0);
        if v >= 0.0 {
            v * self.positive_rad
        } else {
            -v * self.negative_rad
        }
    }

    /// Evaluates local translation offset in canvas pixels for a parameter value (`-1.5..=1.5`).
    pub fn eval_translation(&self, value: f32) -> Point {
        if !value.is_finite() || (self.translate_x == 0.0 && self.translate_y == 0.0) {
            return [0.0, 0.0];
        }
        let v = value.clamp(-1.5, 1.5);
        [v * self.translate_x, v * self.translate_y]
    }

    /// Evaluates bone-local `[along, across]` scale multiplier for a parameter value (`-1.5..=1.5`).
    pub fn eval_scale(&self, value: f32) -> Point {
        if !value.is_finite() || (self.scale_x == 0.0 && self.scale_y == 0.0) {
            return [1.0, 1.0];
        }
        let v = value.clamp(-1.5, 1.5);
        [
            (1.0 + v * self.scale_x).clamp(0.35, 2.2),
            (1.0 + v * self.scale_y).clamp(0.35, 2.2),
        ]
    }
}
