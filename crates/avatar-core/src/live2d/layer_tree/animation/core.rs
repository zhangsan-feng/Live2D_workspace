//! Keyframe data and bounded validation, shared by GUI, renderer and external API.
use crate::live2d::motion::{MotionEase, MotionKeyframe, sample_track};
use serde::{Deserialize, Serialize};

pub const MAX_ANIMATION_SECONDS: f32 = 600.0;
pub const MAX_TRACKS: usize = 256;
pub const MAX_KEYS: usize = 2048;

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "kind", content = "target")]
pub enum AnimationTarget {
    TranslateX,
    TranslateY,
    Rotation,
    ScaleX,
    ScaleY,
    Opacity,
    Visible,
    DrawOrder,
    WarpStrength,
    MeshBendX,
    MeshBendY,
    VertexX(u32),
    VertexY(u32),
    Frame,
    Parameter(String),
    BoneRotation(String),
    BoneTranslateX(String),
    BoneTranslateY(String),
    BoneScaleX(String),
    BoneScaleY(String),
    ConstraintMix(String),
    /// Local shape offsets evaluated before Warp and skeleton skinning.
    BindVertexX(u32),
    BindVertexY(u32),
}
impl AnimationTarget {
    pub fn neutral(&self) -> f32 {
        match self {
            Self::ScaleX | Self::ScaleY | Self::Opacity | Self::Visible | Self::WarpStrength
            | Self::BoneScaleX(_) | Self::BoneScaleY(_) | Self::ConstraintMix(_) => 1.0,
            _ => 0.0,
        }
    }
    pub fn bounds(&self) -> (f32, f32) {
        match self {
            Self::ScaleX | Self::ScaleY | Self::BoneScaleX(_) | Self::BoneScaleY(_) => (0.1, 4.0),
            Self::Visible | Self::Opacity | Self::ConstraintMix(_) => (0.0, 1.0),
            Self::WarpStrength => (0.0, 2.0),
            Self::Rotation | Self::BoneRotation(_) => (-360.0, 360.0),
            Self::Frame => (0.0, 10000.0),
            Self::Parameter(id) => {
                crate::live2d::params::param_def(id).map_or((-10000.0, 10000.0), |d| (d.min, d.max))
            }
            _ => (-10000.0, 10000.0),
        }
    }
    pub fn discrete(&self) -> bool {
        matches!(self, Self::Frame | Self::Visible)
    }
    pub fn sanitize(&self, v: f32) -> f32 {
        let (lo, hi) = self.bounds();
        let v = v.clamp(lo, hi);
        if self.discrete() { v.round() } else { v }
    }
    fn valid(&self) -> bool {
        match self {
            Self::Parameter(s) | Self::BoneRotation(s) | Self::BoneTranslateX(s) | Self::BoneTranslateY(s)
            | Self::BoneScaleX(s) | Self::BoneScaleY(s) | Self::ConstraintMix(s) => !s.is_empty() && s.len() <= 128,
            _ => true,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AnimationTrack {
    pub target: AnimationTarget,
    pub keys: Vec<MotionKeyframe>,
}
impl AnimationTrack {
    pub fn sample(&self, time: f32) -> Option<f32> {
        if self.keys.is_empty() {
            return None;
        }
        let value = if self.target.discrete() {
            let i = self
                .keys
                .partition_point(|key| key.t <= time)
                .saturating_sub(1);
            self.keys[i].v
        } else {
            sample_track(&self.keys, time)
        };
        Some(self.target.sanitize(value))
    }
    pub fn set_key(&mut self, mut key: MotionKeyframe) {
        key.v = self.target.sanitize(key.v);
        if self.target.discrete() {
            key.ease = MotionEase::Step;
            key.bezier = None;
        }
        if let Some(existing) = self.keys.iter_mut().find(|k| (k.t - key.t).abs() < 0.0001) {
            *existing = key;
        } else {
            self.keys.push(key);
        }
        self.keys.sort_by(|a, b| a.t.total_cmp(&b.t));
    }
    fn valid(&self, duration: f32) -> bool {
        self.target.valid()
            && self.keys.len() <= MAX_KEYS
            && self.keys.windows(2).all(|k| k[0].t < k[1].t)
            && self
                .keys
                .iter()
                .all(|k| key_valid(k, duration) && self.target.sanitize(k.v) == k.v)
    }
}

pub fn key_valid(key: &MotionKeyframe, duration: f32) -> bool {
    key.t.is_finite()
        && (0.0..=duration).contains(&key.t)
        && key.v.is_finite()
        && key.bezier.is_none_or(|b| {
            b.iter().all(|v| v.is_finite())
                && (0.0..=1.0).contains(&b[0])
                && (0.0..=1.0).contains(&b[2])
                && b[1].abs() <= 4.0
                && b[3].abs() <= 4.0
        })
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct NodeAnimation {
    pub enabled: bool,
    pub duration: f32,
    pub looping: bool,
    pub weight: f32,
    /// Optional canvas-space pivot. Missing uses the layer pivot or group bounds center.
    pub pivot: Option<[f32; 2]>,
    pub tracks: Vec<AnimationTrack>,
}
impl Default for NodeAnimation {
    fn default() -> Self {
        Self {
            enabled: true,
            duration: 4.0,
            looping: false,
            weight: 1.0,
            pivot: None,
            tracks: Vec::new(),
        }
    }
}
impl NodeAnimation {
    pub fn valid(&self) -> bool {
        let mut targets = std::collections::HashSet::new();
        (0.01..=MAX_ANIMATION_SECONDS).contains(&self.duration)
            && (0.0..=1.0).contains(&self.weight)
            && self
                .pivot
                .is_none_or(|p| p.iter().all(|v| v.is_finite() && v.abs() <= 1e6))
            && self.tracks.len() <= MAX_TRACKS
            && self
                .tracks
                .iter()
                .all(|t| targets.insert(&t.target) && t.valid(self.duration))
    }
    pub fn samples(&self, time: f32) -> impl Iterator<Item = (&AnimationTarget, f32)> {
        let t = if self.looping && time > self.duration {
            time.rem_euclid(self.duration)
        } else {
            time.clamp(0.0, self.duration)
        };
        self.tracks.iter().filter_map(move |track| {
            if !self.enabled || self.weight <= 0.0 {
                return None;
            }
            track.sample(t).map(|v| (&track.target, v))
        })
    }
    pub fn track(&self, target: &AnimationTarget) -> Option<&AnimationTrack> {
        self.tracks.iter().find(|t| &t.target == target)
    }
}

/// Shared model playback clock, reused from the generic timeline crate.
pub use avatar_timeline::external::SecondsPlayback as NodeAnimationPlayback;
