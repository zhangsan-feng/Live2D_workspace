//! Shared 2D skeleton authoring data. All geometry is in model canvas pixels (Y down).
//! Legacy per-layer bone chains remain in `bones`; one shared tree may bind many parts.
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, f32::consts::PI};

pub const MAX_TREE_BONES: usize = 64;
pub const MAX_IK_TARGETS: usize = 8;
pub const MAX_IK_CHAIN: usize = 12;
pub const MAX_COLLIDERS: usize = 16;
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

/// Per-bone angular spring parameters for dynamic 2D skeleton simulation.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct BoneSpringParams {
    pub stiffness: f32,
    pub damping: f32,
    pub wind: f32,
    pub gravity: f32,
}

impl Default for BoneSpringParams {
    fn default() -> Self {
        Self {
            stiffness: 26.0,
            damping: 4.8,
            wind: 1.0,
            gravity: 0.0,
        }
    }
}

impl BoneSpringParams {
    pub fn valid(self) -> bool {
        self.stiffness.is_finite()
            && (1.0..=120.0).contains(&self.stiffness)
            && self.damping.is_finite()
            && (0.5..=30.0).contains(&self.damping)
            && self.wind.is_finite()
            && (0.0..=4.0).contains(&self.wind)
            && self.gravity.is_finite()
            && (0.0..=40.0).contains(&self.gravity)
    }
}

/// Optional Live2D parameter driving a bone's local rotation (in radians).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BoneParamDriver {
    pub param: String,
    /// Local rotation delta (radians) when the parameter is `+1.0`.
    pub positive_rad: f32,
    /// Local rotation delta (radians) when the parameter is `-1.0`.
    pub negative_rad: f32,
}

impl BoneParamDriver {
    pub fn new(param: impl Into<String>, positive_rad: f32, negative_rad: f32) -> Self {
        Self {
            param: param.into(),
            positive_rad,
            negative_rad,
        }
    }

    pub fn symmetric(param: impl Into<String>, max_rad: f32) -> Self {
        Self::new(param, max_rad, -max_rad)
    }

    pub fn valid(&self) -> bool {
        !self.param.is_empty()
            && self.param.len() <= 64
            && self.positive_rad.is_finite()
            && self.negative_rad.is_finite()
            && self.positive_rad.abs() <= PI
            && self.negative_rad.abs() <= PI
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
}

fn default_true() -> bool {
    true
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
    /// Optional Live2D parameter driving this bone's local rotation.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub driver: Option<BoneParamDriver>,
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
        }
    }
    pub fn clamp(&self, a: f32) -> f32 {
        a.clamp(self.min_angle, self.max_angle)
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
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LayerSkin {
    pub points: Vec<WeightPoint>,
}

impl LayerSkin {
    pub fn rigid(bone: usize) -> Self {
        let mut point = WeightPoint::default();
        point[0] = Influence { bone, weight: 1.0 };
        Self {
            points: vec![point; PAINT_GRID * PAINT_GRID],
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
}

impl Default for SkeletonRig {
    fn default() -> Self {
        Self {
            bones: Vec::new(),
            layers: BTreeMap::new(),
            ik: Vec::new(),
            colliders: Vec::new(),
            suppress_overlapping_physics3: true,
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
            if b.driver.as_ref().is_some_and(|d| d.param == param_id) {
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
        self.bones.iter().any(|b| b.driver.is_some())
    }

    pub fn valid(&self) -> bool {
        let n = self.bones.len();
        n <= MAX_TREE_BONES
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
    /// Positive camera-facing depth in canvas pixels, used for draw ordering.
    pub depth: f32,
}

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct BoneTransform {
    pub rest_head: Point,
    pub head: Point,
    pub tail: Point,
    /// Global delta from bind orientation, not the rest orientation itself.
    pub angle: f32,
    pub projection: Option<BoneProjection>,
}
impl BoneTransform {
    pub fn transform_vector(self, v: Point) -> Point {
        let v = if let Some(projection) = self.projection {
            let axis = projection.rest_axis;
            let normal = [-axis[1], axis[0]];
            add(mul(axis, dot(v, axis) * projection.along_scale),
                mul(normal, dot(v, normal) * projection.across_scale))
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
    fn visit(
        i: usize,
        rig: &SkeletonRig,
        angles: &[f32],
        out: &mut SkeletonPose,
        visited: &mut [bool; MAX_TREE_BONES],
    ) {
        if visited[i] {
            return;
        }
        let bone = &rig.bones[i];
        let parent = bone.parent.map(|p| {
            visit(p, rig, angles, out, visited);
            out[p]
        });
        let head = parent.map_or(bone.head, |p| p.transform(bone.head));
        let angle = parent.map_or(0.0, |p| p.angle)
            + bone.clamp(angles.get(i).copied().unwrap_or(bone.rotation));
        let tail = add(head, rotate(sub(bone.tail, bone.head), angle));
        out[i] = BoneTransform {
            rest_head: bone.head,
            head,
            tail,
            angle,
            projection: None,
        };
        visited[i] = true;
    }
    // Callers validate the authored graph once before installing it.
    out.resize(rig.bones.len(), BoneTransform::default());
    let mut visited = [false; MAX_TREE_BONES];
    for i in 0..rig.bones.len() {
        visit(i, rig, angles, out, &mut visited);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn forked_children_share_parent_transform() {
        let mut r = SkeletonRig::default();
        r.bones
            .push(TreeBone::new("root".into(), None, [0., 0.], [0., 10.]));
        r.bones
            .push(TreeBone::new("left".into(), Some(0), [0., 10.], [-5., 15.]));
        r.bones
            .push(TreeBone::new("right".into(), Some(0), [0., 10.], [5., 15.]));
        let mut p = vec![];
        forward(&r, &[PI / 2., 0., 0.], &mut p);
        assert_eq!(p[1].head, p[2].head);
        assert!(length(sub(p[1].head, [-10., 0.])) < 1e-4);
        assert!(r.valid());
        r.bones[1].parent = Some(2);
        assert!(r.valid());
        forward(&r, &[PI / 2., 0., 0.], &mut p);
        assert!(length(sub(p[1].head, p[2].head)) < 1e-4);
        r.bones[0].parent = Some(2);
        assert!(!r.valid());
    }
}
