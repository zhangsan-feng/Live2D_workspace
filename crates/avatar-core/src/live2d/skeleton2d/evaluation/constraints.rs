//! Portable SP2D constraint and Spine 4.2/4.3 physics constraint schema.
//! Mirrors `zipzi-contract::skeleton::constraints` without character hardcoding.
use super::super::{MAX_IK_CHAIN, Point, valid_point};
use super::RigAnimationInputs;
use crate::live2d::params::Live2DParams;
use serde::{Deserialize, Serialize};

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ConstraintStage {
    #[default]
    BeforePhysics,
    /// Inline physics stage executed in authored constraint list order.
    Physics,
    AfterPhysics,
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ScaleYMode {
    #[default]
    None,
    Uniform,
    Volume,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TransformProperty {
    Rotate,
    X,
    Y,
    ScaleX,
    ScaleY,
    ShearY,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct TransformMapping {
    pub from: TransformProperty,
    pub to: TransformProperty,
    #[serde(default)]
    pub origin: f32,
    #[serde(default = "one")]
    pub scale: f32,
    #[serde(default)]
    pub offset: f32,
    #[serde(default)]
    pub max: f32,
    #[serde(default = "one")]
    pub mix: f32,
}

impl TransformMapping {
    pub fn valid(self) -> bool {
        [self.origin, self.scale, self.offset, self.max, self.mix]
            .iter()
            .all(|v| v.is_finite())
            && (0.0..=1.0).contains(&self.mix)
    }
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PathSpacing {
    #[default]
    Length,
    Fixed,
    Percent,
    Proportional,
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PathRotation {
    #[default]
    Tangent,
    Chain,
    ChainScale,
}

/// Spine 4.2/4.3 world-space spring physics constraint (ported from `zipzi-eval/src/physics.rs`).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct PhysicsConstraintConfig {
    pub bone: usize,
    /// XY world-translation spring weights (`0..=2`).
    pub translation: Point,
    /// Angular pendulum weight (`0..=2`).
    pub rotate: f32,
    /// Additional X-axis shear swing weight (`0..=2`).
    pub shear: f32,
    /// Longitudinal stretch/squash weight (`0..=2`).
    pub scale: f32,
    pub scale_y: ScaleYMode,
    /// Inertial coupling to parent origin motion (`0..=4`).
    pub inertia: f32,
    /// Spring restoring stiffness (`1..=500`).
    pub strength: f32,
    /// Per-60Hz exponential damping retention (`0..=1`, e.g. `0.85`).
    pub damping: f32,
    pub mass: f32,
    /// Sensitivity to environmental wind (`-10..=10`).
    pub wind: f32,
    /// Sensitivity to environmental gravity (`-10..=10`).
    pub gravity: f32,
    /// Reference canvas scale in pixels (e.g. `100.0`).
    pub reference_scale: f32,
    /// Maximum world displacement per second (`px/s`, e.g. `5000.0`).
    pub limit: f32,
    /// Fixed simulation step rate in Hz (`30..=240`).
    pub fps: f32,
    /// Spatial wind phase offset in radians so parallel strands ripple organically.
    pub wind_phase: f32,
}

impl Default for PhysicsConstraintConfig {
    fn default() -> Self {
        Self {
            bone: 0,
            translation: [0.0, 0.0],
            rotate: 1.0,
            shear: 0.0,
            scale: 0.0,
            scale_y: ScaleYMode::None,
            inertia: 0.55,
            strength: 80.0,
            damping: 0.85,
            mass: 1.0,
            wind: 0.0,
            gravity: 0.8,
            reference_scale: 100.0,
            limit: 5000.0,
            fps: 60.0,
            wind_phase: 0.0,
        }
    }
}

impl PhysicsConstraintConfig {
    pub fn valid(&self, bones: usize) -> bool {
        self.bone < bones
            && self.translation.iter().all(|v| v.is_finite() && (0.0..=4.0).contains(v))
            && [
                self.rotate,
                self.shear,
                self.scale,
                self.inertia,
                self.strength,
                self.damping,
                self.mass,
                self.wind,
                self.gravity,
                self.reference_scale,
                self.limit,
                self.fps,
                self.wind_phase,
            ]
            .iter()
            .all(|v| v.is_finite())
            && self.reference_scale > 0.0
            && self.mass > 0.0
            && (0.0..=1.0).contains(&self.damping)
            && self.strength >= 0.0
            && self.limit >= 0.0
            && (15.0..=500.0).contains(&self.fps)
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ConstraintTarget {
    Point {
        position: Point,
    },
    Bone {
        bone: usize,
        #[serde(default)]
        offset: Point,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ConstraintKind {
    Aim {
        bone: usize,
        target: ConstraintTarget,
    },
    Ik {
        effector: usize,
        target: ConstraintTarget,
        chain: usize,
        #[serde(default = "default_true")]
        bend_positive: bool,
        #[serde(default)]
        softness: f32,
        #[serde(default)]
        stretch: bool,
        #[serde(default)]
        compress: bool,
        #[serde(default)]
        scale_y: ScaleYMode,
    },
    CopyLocal {
        bone: usize,
        source: usize,
        rotation: bool,
        translation: bool,
        scale: bool,
    },
    /// Full Spine 2D / `zipzi-eval` transform constraint (local or world space).
    Transform {
        bones: Vec<usize>,
        target: usize,
        #[serde(default)]
        local_source: bool,
        #[serde(default)]
        local_target: bool,
        #[serde(default)]
        additive: bool,
        #[serde(default)]
        clamp: bool,
        #[serde(default)]
        offsets: [f32; 6],
        mappings: Vec<TransformMapping>,
    },
    /// Cubic Bezier path constraint ported from `zipzi-eval/src/constraints/path.rs`.
    Path {
        bones: Vec<usize>,
        /// Optional bone whose world frame carries the control points (None = canvas space).
        #[serde(default)]
        anchor_bone: Option<usize>,
        /// Cubic Bezier control points (3*N points: handle_in, knot, handle_out per knot).
        points: Vec<Point>,
        #[serde(default)]
        closed: bool,
        #[serde(default = "default_true")]
        constant_speed: bool,
        #[serde(default = "default_true")]
        position_percent: bool,
        #[serde(default)]
        position: f32,
        #[serde(default)]
        spacing_mode: PathSpacing,
        #[serde(default)]
        spacing: f32,
        #[serde(default)]
        rotation_mode: PathRotation,
        #[serde(default)]
        offset_deg: f32,
        #[serde(default = "one")]
        mix_rotate: f32,
        #[serde(default = "one")]
        mix_x: f32,
        #[serde(default = "one")]
        mix_y: f32,
        #[serde(default)]
        position_param: Option<String>,
        #[serde(default = "one")]
        position_scale: f32,
    },
    /// Spine 4.2/4.3 world-space spring physics constraint executed in ordered schedule.
    Physics(PhysicsConstraintConfig),
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RigConstraint {
    pub id: String,
    #[serde(default)]
    pub stage: ConstraintStage,
    #[serde(default = "one")]
    pub mix: f32,
    /// Optional normalized 0..1 parameter controlling constraint influence.
    #[serde(default)]
    pub mix_parameter: Option<String>,
    pub operation: ConstraintKind,
}

fn one() -> f32 {
    1.0
}

fn default_true() -> bool {
    true
}

impl RigConstraint {
    pub fn weight(&self, params: &Live2DParams, animation: &RigAnimationInputs) -> f32 {
        let param = self
            .mix_parameter
            .as_ref()
            .map_or(1.0, |id| params.get(id).clamp(0.0, 1.0));
        (self.mix
            * param
            * animation
                .constraint_mixes
                .get(&self.id)
                .copied()
                .unwrap_or(1.0))
        .clamp(0.0, 1.0)
    }

    pub fn valid(&self, n: usize) -> bool {
        let target_valid = |target: &ConstraintTarget| match target {
            ConstraintTarget::Point { position } => valid_point(*position),
            ConstraintTarget::Bone { bone, offset } => *bone < n && valid_point(*offset),
        };
        !self.id.is_empty()
            && self.id.len() <= 128
            && (0.0..=1.0).contains(&self.mix)
            && self
                .mix_parameter
                .as_ref()
                .is_none_or(|p| !p.is_empty() && p.len() <= 128)
            && match &self.operation {
                ConstraintKind::Aim { bone, target } => *bone < n && target_valid(target),
                ConstraintKind::Ik {
                    effector,
                    target,
                    chain,
                    softness,
                    ..
                } => {
                    *effector < n
                        && (1..=MAX_IK_CHAIN).contains(chain)
                        && target_valid(target)
                        && softness.is_finite()
                        && *softness >= 0.0
                }
                ConstraintKind::CopyLocal {
                    bone,
                    source,
                    rotation,
                    translation,
                    scale,
                } => {
                    *bone < n
                        && *source < n
                        && bone != source
                        && (*rotation || *translation || *scale)
                }
                ConstraintKind::Transform {
                    bones,
                    target,
                    offsets,
                    mappings,
                    ..
                } => {
                    !bones.is_empty()
                        && bones.iter().all(|&b| b < n)
                        && *target < n
                        && offsets.iter().all(|v| v.is_finite())
                        && !mappings.is_empty()
                        && mappings.iter().all(|m| m.valid())
                }
                ConstraintKind::Path {
                    bones,
                    anchor_bone,
                    points,
                    position,
                    spacing,
                    offset_deg,
                    mix_rotate,
                    mix_x,
                    mix_y,
                    position_scale,
                    ..
                } => {
                    !bones.is_empty()
                        && bones.iter().all(|&b| b < n)
                        && anchor_bone.is_none_or(|b| b < n)
                        && points.len() >= 6
                        && points.len() % 3 == 0
                        && points.iter().all(|&p| valid_point(p))
                        && [
                            *position,
                            *spacing,
                            *offset_deg,
                            *mix_rotate,
                            *mix_x,
                            *mix_y,
                            *position_scale,
                        ]
                        .iter()
                        .all(|v| v.is_finite())
                }
                ConstraintKind::Physics(cfg) => cfg.valid(n),
            }
    }

    /// Keep index references stable during editor leaf deletion; remove broken constraints.
    pub fn remove_bone(&mut self, removed: usize) -> bool {
        let remap = |i: &mut usize| {
            if *i == removed {
                false
            } else {
                if *i > removed {
                    *i -= 1;
                }
                true
            }
        };
        let target_remap = |target: &mut ConstraintTarget| match target {
            ConstraintTarget::Point { .. } => true,
            ConstraintTarget::Bone { bone, .. } => remap(bone),
        };
        match &mut self.operation {
            ConstraintKind::Aim { bone, target } => remap(bone) && target_remap(target),
            ConstraintKind::Ik {
                effector, target, ..
            } => remap(effector) && target_remap(target),
            ConstraintKind::CopyLocal { bone, source, .. } => remap(bone) && remap(source),
            ConstraintKind::Transform { bones, target, .. } => {
                bones.retain_mut(remap);
                !bones.is_empty() && remap(target)
            }
            ConstraintKind::Path {
                bones, anchor_bone, ..
            } => {
                bones.retain_mut(remap);
                let anchor_ok = match anchor_bone {
                    Some(b) => remap(b),
                    None => true,
                };
                !bones.is_empty() && anchor_ok
            }
            ConstraintKind::Physics(cfg) => remap(&mut cfg.bone),
        }
    }
}
