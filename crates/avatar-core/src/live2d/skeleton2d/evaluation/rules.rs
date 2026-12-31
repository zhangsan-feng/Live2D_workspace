//! Data-driven generic part channel & shader effect rules for SP2D evaluation.
//! Enables parameter-driven slot switching (gestures/mouths/eyes), opacity crossfades
//! (blinking/expressions), pivot squash/translate, and shader glow/blush without
//! hardcoding any character anatomy or part names in the engine.
use crate::live2d::params::Live2DParams;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PartRuleChannel {
    /// Multiplies the part's effective opacity using piecewise-linear `keys`.
    OpacityMul,
    /// Overrides authored base opacity (and forces visible when > 0.004) using `keys`.
    OpacitySet,
    /// Shows the part only when parameter lies inside `[min, max]` (`range`), else hides it.
    VisibilityRange,
    /// Scales vertices around `pivot` (or bounds center) along Y in bind space.
    ScaleY,
    /// Scales vertices around `pivot` (or bounds center) along X in bind space.
    ScaleX,
    /// Translates vertices along X in bind space (pixels).
    TranslateX,
    /// Translates vertices along Y in bind space (pixels).
    TranslateY,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PartRule {
    pub parameter: String,
    pub channel: PartRuleChannel,
    pub parts: Vec<String>,
    /// Piecewise-linear `(param_value, output_value)` pairs sorted by `param_value`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub keys: Vec<[f32; 2]>,
    /// Inclusive `[min, max]` range for `VisibilityRange`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub range: Option<[f32; 2]>,
    /// Optional pivot in canvas pixels for `ScaleX` / `ScaleY` (defaults to part bounds center).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pivot: Option<[f32; 2]>,
}

impl PartRule {
    pub fn valid(&self) -> bool {
        !self.parameter.is_empty()
            && self.parameter.len() <= 128
            && !self.parts.is_empty()
            && self.parts.iter().all(|p| !p.is_empty() && p.len() <= 128)
            && self
                .keys
                .iter()
                .all(|k| k[0].is_finite() && k[1].is_finite())
            && self.keys.windows(2).all(|w| w[0][0] <= w[1][0])
            && self
                .range
                .is_none_or(|r| r[0].is_finite() && r[1].is_finite() && r[0] <= r[1])
            && self
                .pivot
                .is_none_or(|p| p[0].is_finite() && p[1].is_finite())
            && match self.channel {
                PartRuleChannel::VisibilityRange => self.range.is_some(),
                _ => !self.keys.is_empty(),
            }
    }

    pub fn eval_scalar(&self, params: &Live2DParams) -> f32 {
        let x = params.get(&self.parameter);
        eval_piecewise(&self.keys, x)
    }

    pub fn matches_range(&self, params: &Live2DParams) -> bool {
        let Some([lo, hi]) = self.range else {
            return true;
        };
        let x = params.get(&self.parameter);
        x >= lo && x <= hi
    }
}

pub fn eval_piecewise(keys: &[[f32; 2]], x: f32) -> f32 {
    if keys.is_empty() {
        return 0.0;
    }
    if x <= keys[0][0] {
        return keys[0][1];
    }
    let last = keys.len() - 1;
    if x >= keys[last][0] {
        return keys[last][1];
    }
    for w in keys.windows(2) {
        let (x0, y0) = (w[0][0], w[0][1]);
        let (x1, y1) = (w[1][0], w[1][1]);
        if x <= x1 {
            let span = x1 - x0;
            if span <= 1e-6 {
                return y1;
            }
            let t = ((x - x0) / span).clamp(0.0, 1.0);
            return y0 + (y1 - y0) * t;
        }
    }
    keys[last][1]
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ShaderEffectTarget {
    LedGlow,
    CheekBlush,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ShaderEffectRule {
    pub parameter: String,
    pub target: ShaderEffectTarget,
    pub parts: Vec<String>,
    #[serde(default = "default_scale")]
    pub scale: f32,
}

fn default_scale() -> f32 {
    1.0
}

impl ShaderEffectRule {
    pub fn valid(&self) -> bool {
        !self.parameter.is_empty()
            && self.parameter.len() <= 128
            && !self.parts.is_empty()
            && self.scale.is_finite()
            && (0.0..=5.0).contains(&self.scale)
    }
}
