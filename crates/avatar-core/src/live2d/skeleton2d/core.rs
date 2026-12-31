//! Shared 2D skeleton authoring data. All geometry is in model canvas pixels (Y down).
//! Legacy per-layer bone chains remain in `bones`; one shared tree may bind many parts.
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, f32::consts::PI};

pub const MAX_TREE_BONES: usize = 128;
pub const MAX_IK_TARGETS: usize = 16;
pub const MAX_IK_CHAIN: usize = 12;
pub const MAX_COLLIDERS: usize = 32;
pub const PAINT_GRID: usize = 16;
pub const MAX_STROKE_POINTS: usize = 512;

pub type Point = [f32; 2];
pub fn add(a: Point, b: Point) -> Point {
    [a[0] + b[0], a[1] + b[1]]
}
pub fn sub(a: Point, b: Point) -> Point {
    [a[0] - b[0], a[1] - b[1]]
}
pub fn mul(a: Point, s: f32) -> Point {
    [a[0] * s, a[1] * s]
}
pub fn dot(a: Point, b: Point) -> f32 {
    a[0] * b[0] + a[1] * b[1]
}
pub fn length(a: Point) -> f32 {
    a[0].hypot(a[1])
}
pub fn rotate(a: Point, angle: f32) -> Point {
    let (s, c) = angle.sin_cos();
    [c * a[0] - s * a[1], s * a[0] + c * a[1]]
}
pub fn angle_between(a: Point, b: Point) -> f32 {
    (a[0] * b[1] - a[1] * b[0]).atan2(dot(a, b))
}
pub fn closest_on_segment(p: Point, a: Point, b: Point) -> Point {
    let ab = sub(b, a);
    add(
        a,
        mul(
            ab,
            (dot(sub(p, a), ab) / dot(ab, ab).max(1e-8)).clamp(0.0, 1.0),
        ),
    )
}
pub fn valid_point(p: Point) -> bool {
    p.iter().all(|x| x.is_finite() && x.abs() <= 1e6)
}

/// Anatomical FFD anchor that a bone (and its descendants without an explicit override)
/// follows during Live2D evaluation.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum BoneAnchor {
    #[default]
    None,
    Head,
    Neck,
    Body,
}

use super::spring::{BoneParamDriver, BoneSpringParams};

fn default_true() -> bool {
    true
}

fn default_scale_one() -> Point {
    [1.0, 1.0]
}

fn is_zero_point(p: &Point) -> bool {
    p[0].abs() < 1e-6 && p[1].abs() < 1e-6
}

fn is_unit_scale(p: &Point) -> bool {
    (p[0] - 1.0).abs() < 1e-6 && (p[1] - 1.0).abs() < 1e-6
}

fn is_normal_inherit(i: &super::BoneInherit) -> bool {
    *i == super::BoneInherit::Normal
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TreeBone {
    pub name: String,
    /// A stable index; parent order is independent of storage order.
    pub parent: Option<usize>,
    pub head: Point,
    pub tail: Point,
    /// Local rotation delta relative to the bind pose, in radians.
    pub rotation: f32,
    pub min_angle: f32,
    pub max_angle: f32,
    pub dynamic: bool,
    /// Collision radius of the bone segment, in canvas pixels.
    pub radius: f32,
    /// Optional FFD anchor (Head/Neck/Body); `None` inherits from parent.
    #[serde(default)]
    pub anchor: BoneAnchor,
    /// Per-bone spring physics tuning when `dynamic` is enabled.
    #[serde(default)]
    pub spring: BoneSpringParams,
    /// Optional Live2D parameter driving this bone's local rotation/translation/scale.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub driver: Option<BoneParamDriver>,
    /// Optional additional Live2D parameter drivers layered atop `driver` (e.g. multi-axis torso).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub extra_drivers: Vec<BoneParamDriver>,
    /// Authored local 2D translation delta relative to bind head, in canvas pixels.
    #[serde(default, skip_serializing_if = "is_zero_point")]
    pub translation: Point,
    /// Authored bone-local `[along, across]` scale relative to bind pose.
    #[serde(default = "default_scale_one", skip_serializing_if = "is_unit_scale")]
    pub scale: Point,
    /// Authored bone-local `[shear_x, shear_y]` angular offsets in radians.
    #[serde(default, skip_serializing_if = "is_zero_point")]
    pub shear: Point,
    /// Spine / `zipzi-eval` transform inheritance mode from parent bone.
    #[serde(default, skip_serializing_if = "is_normal_inherit")]
    pub inherit: super::BoneInherit,
}

impl TreeBone {
    pub fn new(name: String, parent: Option<usize>, head: Point, tail: Point) -> Self {
        Self {
            name,
            parent,
            head,
            tail,
            rotation: 0.0,
            min_angle: -PI,
            max_angle: PI,
            dynamic: false,
            radius: 4.0,
            anchor: BoneAnchor::None,
            spring: BoneSpringParams::default(),
            driver: None,
            extra_drivers: Vec::new(),
            translation: [0.0, 0.0],
            scale: [1.0, 1.0],
            shear: [0.0, 0.0],
            inherit: super::BoneInherit::Normal,
        }
    }
    pub fn clamp(&self, a: f32) -> f32 {
        a.clamp(self.min_angle, self.max_angle)
    }
    pub fn iter_drivers(&self) -> impl Iterator<Item = &BoneParamDriver> {
        self.driver.iter().chain(self.extra_drivers.iter())
    }
    pub fn has_any_driver(&self) -> bool {
        self.driver.is_some() || !self.extra_drivers.is_empty()
    }
    fn valid(&self, index: usize, count: usize) -> bool {
        !self.name.is_empty()
            && self.name.len() <= 128
            && self.parent.is_none_or(|p| p < count && p != index)
            && valid_point(self.head)
            && valid_point(self.tail)
            && length(sub(self.tail, self.head)) >= 0.1
            && (-PI..=PI).contains(&self.min_angle)
            && (self.min_angle..=PI).contains(&self.max_angle)
            && (self.min_angle..=self.max_angle).contains(&self.rotation)
            && (0.0..=10000.0).contains(&self.radius)
            && self.spring.valid()
            && self.driver.as_ref().is_none_or(BoneParamDriver::valid)
            && self.extra_drivers.len() <= 4
            && self.extra_drivers.iter().all(BoneParamDriver::valid)
            && valid_point(self.translation)
            && self.scale.iter().all(|s| s.is_finite() && (0.2..=3.0).contains(s))
            && self.shear.iter().all(|s| s.is_finite() && (-PI..=PI).contains(s))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct IkTarget {
    pub effector: usize,
    pub target: Point,
    pub chain_len: usize,
}

/// Circular obstacle in bind coordinates; optionally follows a bone's transform.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct CircleCollider {
    pub bone: Option<usize>,
    pub center: Point,
    pub radius: f32,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct Influence {
    pub bone: usize,
    pub weight: f32,
}
pub type WeightPoint = [Influence; 4];

/// A UV paint field; each actual mesh vertex samples four neighbors. Sparse weights
/// keep authored storage independent of the renderer's mesh tessellation.
#[derive(Debug, Clone, PartialEq)]
pub struct LayerSkin {
    pub points: Vec<WeightPoint>,
    /// Optional exact mesh-vertex bindings for the generic evaluator. Unlisted
    /// vertices continue to sample the editable UV weight field.
    pub vertices: Option<super::MeshVertexSkin>,
}

impl LayerSkin {
    pub fn rigid(bone: usize) -> Self {
        let mut point = WeightPoint::default();
        point[0] = Influence { bone, weight: 1.0 };
        Self {
            points: vec![point; PAINT_GRID * PAINT_GRID],
            vertices: None,
        }
    }
    pub fn weight(&self, point: usize, bone: usize) -> f32 {
        self.points[point]
            .iter()
            .filter(|w| w.bone == bone)
            .map(|w| w.weight)
            .sum()
    }
    pub fn samples(&self, uv: Point) -> [(&WeightPoint, f32); 4] {
        let [x, y] = uv.map(|v| v.clamp(0.0, 1.0) * (PAINT_GRID - 1) as f32);
        let (i, j) = (x.floor() as usize, y.floor() as usize);
        let (i1, j1) = ((i + 1).min(PAINT_GRID - 1), (j + 1).min(PAINT_GRID - 1));
        let (u, v) = (x - i as f32, y - j as f32);
        [
            (&self.points[j * PAINT_GRID + i], (1.0 - u) * (1.0 - v)),
            (&self.points[j * PAINT_GRID + i1], u * (1.0 - v)),
            (&self.points[j1 * PAINT_GRID + i], (1.0 - u) * v),
            (&self.points[j1 * PAINT_GRID + i1], u * v),
        ]
    }
    pub fn valid(&self, bones: usize) -> bool {
        self.points.len() == PAINT_GRID * PAINT_GRID
            && self.vertices.as_ref().is_none_or(|v| v.valid(bones))
            && self.points.iter().all(|p| {
                p.iter().enumerate().all(|(i, w)| {
                    (0.0..=1.0).contains(&w.weight)
                        && (w.weight == 0.0
                            || (w.bone < bones
                                && p[..i].iter().all(|v| v.weight == 0.0 || v.bone != w.bone)))
                }) && p.iter().map(|w| w.weight).sum::<f32>() <= 1.00001
            })
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SkeletonRig {
    pub bones: Vec<TreeBone>,
    pub layers: BTreeMap<String, LayerSkin>,
    pub ik: Vec<IkTarget>,
    pub colliders: Vec<CircleCollider>,
    /// Suppresses overlapping Physics3 secondary-motion channels on layers driven
    /// by dynamic shared-skeleton bones to avoid double-swinging.
    #[serde(default = "default_true")]
    pub suppress_overlapping_physics3: bool,
    /// Layer IDs explicitly configured to be driven by 2D skeleton physics
    /// instead of legacy FFD/Physics3 secondary sway.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub skeleton_physics_layers: Vec<String>,
    #[serde(default)]
    pub evaluation: super::Sp2dEvaluation,
}

impl Default for SkeletonRig {
    fn default() -> Self {
        Self {
            bones: Vec::new(),
            layers: BTreeMap::new(),
            ik: Vec::new(),
            colliders: Vec::new(),
            suppress_overlapping_physics3: true,
            skeleton_physics_layers: Vec::new(),
            evaluation: Default::default(),
        }
    }
}

impl SkeletonRig {
    /// Resolves a bone's effective FFD anchor by walking up its ancestor chain until
    /// an explicit non-`None` anchor is found.
    pub fn effective_anchor(&self, mut bone: usize) -> BoneAnchor {
        for _ in 0..=self.bones.len() {
            let Some(b) = self.bones.get(bone) else {
                return BoneAnchor::None;
            };
            if b.anchor != BoneAnchor::None {
                return b.anchor;
            }
            let Some(parent) = b.parent else {
                return BoneAnchor::None;
            };
            bone = parent;
        }
        BoneAnchor::None
    }

    /// Returns whether `bone` or any of its ancestors is driven by `param_id`.
    pub fn bone_or_ancestor_driven_by(&self, mut bone: usize, param_id: &str) -> bool {
        for _ in 0..=self.bones.len() {
            let Some(b) = self.bones.get(bone) else {
                return false;
            };
            if b.iter_drivers().any(|d| d.param == param_id) {
                return true;
            }
            let Some(parent) = b.parent else {
                return false;
            };
            bone = parent;
        }
        false
    }

    /// Returns whether any bone in this skeleton is driven by a Live2D parameter.
    pub fn has_param_drivers(&self) -> bool {
        self.bones.iter().any(TreeBone::has_any_driver)
    }

    pub fn valid(&self) -> bool {
        let n = self.bones.len();
        n <= MAX_TREE_BONES
            && self.evaluation.valid(n)
            && self.bones.iter().enumerate().all(|(i, b)| b.valid(i, n))
            && (0..n).all(|i| {
                let mut p = self.bones[i].parent;
                for _ in 0..n {
                    let Some(id) = p else {
                        return true;
                    };
                    if id == i {
                        return false;
                    }
                    p = self.bones[id].parent;
                }
                p.is_none()
            })
            && self.layers.values().all(|v| v.valid(n))
            && self.ik.len() <= MAX_IK_TARGETS
            && self.ik.iter().enumerate().all(|(i, t)| {
                t.effector < n
                    && valid_point(t.target)
                    && (1..=MAX_IK_CHAIN).contains(&t.chain_len)
                    && self.ik[..i].iter().all(|o| o.effector != t.effector)
            })
            && self.colliders.len() <= MAX_COLLIDERS
            && self.colliders.iter().all(|c| {
                c.bone.is_none_or(|b| b < n)
                    && valid_point(c.center)
                    && (0.1..=10000.0).contains(&c.radius)
            })
    }
}

/// Transient camera projection for articulated limbs. Bind/authoring data and
/// physical bone lengths remain in the original 2D skeleton.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BoneProjection {
    pub rest_axis: Point,
    pub along_scale: f32,
    pub across_scale: f32,
    /// Projective width taper from head (`-taper/2`) to tail (`+taper/2`) so a forward-reaching
    /// segment visibly widens closer to the camera (2.5D trapezoidal perspective).
    pub across_taper: f32,
    /// Positive camera-facing depth in canvas pixels, used for draw ordering & self-shadow.
    pub depth: f32,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BoneTransform {
    pub rest_head: Point,
    pub head: Point,
    pub tail: Point,
    /// Global delta from bind orientation, not the rest orientation itself.
    pub angle: f32,
    /// Unit vector along the rest bone (`tail - head`), used for bone-local scale/stretch.
    pub rest_axis: Point,
    /// Bone-local `[along, across]` scale multiplier (`[1.0, 1.0]` = rigid).
    pub scale: Point,
    pub projection: Option<BoneProjection>,
    /// Generic FK's complete bind-to-world linear map (including inherited scale/shear).
    pub linear: Option<[Point; 2]>,
}

impl Default for BoneTransform {
    fn default() -> Self {
        Self {
            rest_head: [0.0, 0.0],
            head: [0.0, 0.0],
            tail: [0.0, 0.0],
            angle: 0.0,
            rest_axis: [0.0, 1.0],
            scale: [1.0, 1.0],
            projection: None,
            linear: None,
        }
    }
}

impl BoneTransform {
    /// Invert the posed affine for conversion back into parent-local bind space.
    pub fn inverse_vector(self, v: Point) -> Point {
        if let Some([x, y]) = self.linear {
            let det = x[0] * y[1] - y[0] * x[1];
            if det.abs() > 1e-12 { return [(v[0] * y[1] - v[1] * y[0]) / det, (x[0] * v[1] - x[1] * v[0]) / det]; }
            return [0.0; 2];
        }
        let axis = self.projection.map_or(self.rest_axis, |p| p.rest_axis);
        let normal = [-axis[1], axis[0]];
        let unrotated = rotate(v, -self.angle);
        let [sx, sy] = self.projection.map_or(self.scale, |p| [self.scale[0] * p.along_scale, self.scale[1] * p.across_scale]);
        add(mul(axis, dot(unrotated, axis) / sx.max(1e-5)), mul(normal, dot(unrotated, normal) / sy.max(1e-5)))
    }
    pub fn inverse_point(self, p: Point) -> Point {
        add(self.rest_head, self.inverse_vector(sub(p, self.head)))
    }
    #[inline]
    pub fn is_unit_scale(self) -> bool {
        (self.scale[0] - 1.0).abs() < 1e-6 && (self.scale[1] - 1.0).abs() < 1e-6
    }

    pub fn transform_vector(self, v: Point) -> Point {
        if let Some([x, y]) = self.linear {
            return add(mul(x, v[0]), mul(y, v[1]));
        }
        let v = if let Some(projection) = self.projection {
            let axis = projection.rest_axis;
            let normal = [-axis[1], axis[0]];
            add(
                mul(axis, dot(v, axis) * projection.along_scale * self.scale[0]),
                mul(
                    normal,
                    dot(v, normal) * projection.across_scale * self.scale[1],
                ),
            )
        } else if !self.is_unit_scale() {
            let axis = self.rest_axis;
            let normal = [-axis[1], axis[0]];
            add(
                mul(axis, dot(v, axis) * self.scale[0]),
                mul(normal, dot(v, normal) * self.scale[1]),
            )
        } else {
            v
        };
        rotate(v, self.angle)
    }

    pub fn transform(self, p: Point) -> Point {
        add(self.head, self.transform_vector(sub(p, self.rest_head)))
    }
}
pub type SkeletonPose = Vec<BoneTransform>;

/// Topological forward kinematics; child offsets are carried by their parent even
/// when the authored head is not coincident with the parent's tail.
pub fn forward(rig: &SkeletonRig, angles: &[f32], out: &mut SkeletonPose) {
    forward_extended(rig, angles, &[], &[], out);
}

/// Extended topological forward kinematics supporting per-bone local 2D translations
/// and `[along, across]` squash/stretch scales.
pub fn forward_extended(
    rig: &SkeletonRig,
    angles: &[f32],
    translations: &[Point],
    scales: &[Point],
    out: &mut SkeletonPose,
) {
    forward_full(rig, angles, translations, scales, &[], out);
}

/// Complete topological forward kinematics supporting per-bone rotation, translation,
/// scale, shear, and `BoneInherit` modes (`zipzi-eval` compatible).
pub fn forward_full(
    rig: &SkeletonRig,
    angles: &[f32],
    translations: &[Point],
    scales: &[Point],
    shears: &[Point],
    out: &mut SkeletonPose,
) {
    fn visit(
        i: usize,
        rig: &SkeletonRig,
        angles: &[f32],
        translations: &[Point],
        scales: &[Point],
        shears: &[Point],
        out: &mut SkeletonPose,
        visited: &mut [bool; MAX_TREE_BONES],
    ) {
        if visited[i] {
            return;
        }
        let bone = &rig.bones[i];
        let parent = bone.parent.map(|p| {
            visit(p, rig, angles, translations, scales, shears, out, visited);
            out[p]
        });
        let local_tr = translations
            .get(i)
            .copied()
            .unwrap_or(bone.translation);
        let local_sc = scales.get(i).copied().unwrap_or(bone.scale);
        let sc = [
            if local_sc[0] < 0.0 {
                local_sc[0].clamp(-3.0, -0.1)
            } else {
                local_sc[0].clamp(0.1, 3.0)
            },
            if local_sc[1] < 0.0 {
                local_sc[1].clamp(-3.0, -0.1)
            } else {
                local_sc[1].clamp(0.1, 3.0)
            },
        ];
        let local_shear = shears.get(i).copied().unwrap_or(bone.shear);
        let authored_head = add(bone.head, local_tr);
        let head = parent.map_or(authored_head, |p| p.transform(authored_head));
        let local_angle = bone.clamp(angles.get(i).copied().unwrap_or(bone.rotation));
        let rest_vec = sub(bone.tail, bone.head);
        let rest_len = length(rest_vec).max(1e-4);
        let rest_axis = mul(rest_vec, 1.0 / rest_len);
        let linear = rig.evaluation.generic().then(|| {
            super::compose_generic_basis(
                rest_axis,
                local_angle,
                sc,
                local_shear,
                bone.inherit,
                parent,
            )
        });
        let tail = add(
            head,
            linear.map_or_else(
                || rotate(mul(rest_vec, sc[0]), parent.map_or(0.0, |p| p.angle) + local_angle),
                |[x, y]| add(mul(x, rest_vec[0]), mul(y, rest_vec[1])),
            ),
        );
        let angle = if let Some([x, y]) = linear {
            let world_axis = add(mul(x, rest_axis[0]), mul(y, rest_axis[1]));
            super::wrap_rad(world_axis[1].atan2(world_axis[0]) - rest_axis[1].atan2(rest_axis[0]))
        } else {
            parent.map_or(0.0, |p| p.angle) + local_angle
        };
        out[i] = BoneTransform {
            rest_head: bone.head,
            head,
            tail,
            angle,
            rest_axis,
            scale: sc,
            projection: None,
            linear,
        };
        visited[i] = true;
    }
    // Callers validate the authored graph once before installing it.
    out.resize(rig.bones.len(), BoneTransform::default());
    let mut visited = [false; MAX_TREE_BONES];
    for i in 0..rig.bones.len() {
        visit(i, rig, angles, translations, scales, shears, out, &mut visited);
    }
}
