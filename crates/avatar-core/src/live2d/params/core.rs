//! Parameter values, tracking mode and physics settings.

use std::collections::HashMap;
use super::{PARAM_DEFINITIONS, param_def, param_default};

/// Active input tracking mode for the 2D Live2D stage.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
pub enum Live2DTrackingMode {
    /// Autonomous natural body sway, independent of pointer input.
    #[default]
    NaturalStand,
    /// Authored pose with automatic animation/physics clocks stopped.
    Still,
    Cursor,
    SystemInput,
    Pose,
    Demo,
    Manual,
}

impl Live2DTrackingMode {
    pub fn is_manual_pose(self) -> bool {
        matches!(self, Self::Manual | Self::Still)
    }

    pub fn natural_idle(self, configured: bool) -> bool {
        match self {
            Self::NaturalStand => true,
            Self::Still => false,
            _ => configured,
        }
    }
}

/// Tuning knobs for `Live2DPhysicsEngine`.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Live2DPhysicsConfig {
    pub enabled: bool,
    pub face_turn: bool,
    #[serde(default = "default_head_rebound")]
    pub head_rebound: f32,
    #[serde(default = "default_body_rebound")]
    pub body_rebound: f32,
    #[serde(default = "default_limb_rebound")]
    pub limb_rebound: f32,
    pub bust_enabled: bool,
    pub bust_intensity: f32,
    pub bust_softness: f32,
    pub breath_enabled: bool,
    pub breath_speed: f32,
    pub breath_amp: f32,
    pub auto_blink: bool,
    pub blink_interval: f32,
    pub led_pulse: bool,
    pub hair_stiffness: f32,
    pub hair_damping: f32,
    pub cloth_intensity: f32,
    pub eye_jelly_intensity: f32,
    pub ear_bounce: f32,
}

fn default_head_rebound() -> f32 {
    0.8
}

fn default_body_rebound() -> f32 {
    0.6
}

fn default_limb_rebound() -> f32 {
    0.5
}

impl Default for Live2DPhysicsConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            face_turn: true,
            head_rebound: default_head_rebound(),
            body_rebound: default_body_rebound(),
            limb_rebound: default_limb_rebound(),
            bust_enabled: true,
            bust_intensity: 0.90,
            bust_softness: 1.00,
            breath_enabled: true,
            breath_speed: 1.0,
            breath_amp: 1.0,
            auto_blink: true,
            blink_interval: 3.4,
            led_pulse: true,
            hair_stiffness: 0.92,
            hair_damping: 0.72,
            cloth_intensity: 1.05,
            eye_jelly_intensity: 0.85,
            ear_bounce: 1.05,
        }
    }
}

/// Dynamic parameter map holding all canonical and custom rig parameters.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Live2DParams {
    values: HashMap<String, f32>,
    #[serde(skip)]
    pub strands: HashMap<String, super::super::strand::StrandMotion>,
    #[serde(skip)]
    pub reset_layers: bool,
}

impl Default for Live2DParams {
    fn default() -> Self {
        let mut values = HashMap::with_capacity(PARAM_DEFINITIONS.len() + 8);
        for def in PARAM_DEFINITIONS {
            values.insert(def.id.to_owned(), def.default_value);
        }
        Self { values, strands: Default::default(), reset_layers: false }
    }
}

impl Live2DParams {
    pub fn get_optional(&self,id:&str)->Option<f32>{
        self.values.get(id).copied().filter(|v|v.is_finite())
    }

    pub fn get(&self, id: &str) -> f32 {
        self.values
            .get(id)
            .copied()
            .filter(|v| v.is_finite())
            .unwrap_or_else(|| param_default(id))
    }

    pub fn set(&mut self, id: &str, value: f32) {
        if !value.is_finite() {
            return;
        }
        let clamped = if let Some(def) = param_def(id) {
            value.clamp(def.min, def.max)
        } else {
            value
        };
        if let Some(slot) = self.values.get_mut(id) {
            *slot = clamped;
        } else {
            self.values.insert(id.to_owned(), clamped);
        }
    }

    pub fn set_unclamped(&mut self, id: &str, value: f32) {
        if !value.is_finite() {
            return;
        }
        if let Some(slot) = self.values.get_mut(id) {
            *slot = value;
        } else {
            self.values.insert(id.to_owned(), value);
        }
    }

    pub fn remove(&mut self,id:&str){self.values.remove(id);}

    pub fn iter(&self) -> impl Iterator<Item = (&str, f32)> {
        self.values.iter().map(|(k, &v)| (k.as_str(), v))
    }

    pub fn reset_defaults(&mut self) {
        self.values.clear();
        self.strands.clear();
        self.reset_layers = false;
        for def in PARAM_DEFINITIONS {
            self.values.insert(def.id.to_owned(), def.default_value);
        }
    }

    pub fn apply_patch(&mut self, patch: &[(&str, f32)]) {
        for &(id, value) in patch {
            self.set(id, value);
        }
    }
}

