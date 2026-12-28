//! Authored, per-layer 2D skeletons. Coordinates are layer-local UV, Y down.
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub const MAX_BONES: usize = 8;
pub const WEIGHT_GRID: usize = 5;
pub const WEIGHT_POINTS: usize = WEIGHT_GRID * WEIGHT_GRID;
pub type BoneRig = BTreeMap<String, BoneBinding>;
pub type BonePose = BTreeMap<String, [f32; MAX_BONES]>;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BoneBinding {
    /// Consecutive joints form a parent-child chain, from pinned root to tip.
    pub joints: Vec<[f32; 2]>,
    #[serde(default)]
    pub rotations: [f32; MAX_BONES],
    /// Each control point carries up to eight influences. Remaining weight is rest pose.
    pub weights: Vec<[f32; MAX_BONES]>,
    pub enabled: bool,
    pub dynamic: bool,
    pub stiffness: f32,
    pub damping: f32,
    pub wind: f32,
    pub gravity: f32,
    pub limit: f32,
}

impl BoneBinding {
    pub fn bone_count(&self) -> usize {
        self.joints.len().saturating_sub(1)
    }

    pub fn valid(&self) -> bool {
        (2..=MAX_BONES + 1).contains(&self.joints.len())
            && self
                .joints
                .iter()
                .flatten()
                .all(|v| (0.0..=1.0).contains(v))
            && self
                .joints
                .windows(2)
                .all(|p| (p[0][0] - p[1][0]).hypot(p[0][1] - p[1][1]) >= 0.001)
            && self.weights.len() == WEIGHT_POINTS
            && self
                .rotations
                .iter()
                .all(|v| (-3.141593..=3.141593).contains(v))
            && self.weights.iter().all(|w| {
                w.iter().all(|v| (0.0..=1.0).contains(v))
                    && w.iter().sum::<f32>() <= 1.00001
                    && w[self.bone_count()..].iter().all(|v| *v == 0.0)
            })
            && (1.0..=80.0).contains(&self.stiffness)
            && (1.0..=20.0).contains(&self.damping)
            && (0.0..=3.0).contains(&self.wind)
            && (0.0..=30.0).contains(&self.gravity)
            && (0.05..=1.5).contains(&self.limit)
    }

    /// Bilinear interpolation provides continuous weights for arbitrary mesh topology.
    pub fn weights_at(&self, uv: [f32; 2]) -> [f32; MAX_BONES] {
        let [x, y] = uv.map(|v| v.clamp(0.0, 1.0) * (WEIGHT_GRID - 1) as f32);
        let (i, j) = (x.floor() as usize, y.floor() as usize);
        let (i1, j1) = ((i + 1).min(WEIGHT_GRID - 1), (j + 1).min(WEIGHT_GRID - 1));
        let (u, v) = (x - i as f32, y - j as f32);
        std::array::from_fn(|b| {
            let a = self.weights[j * WEIGHT_GRID + i][b] * (1.0 - u)
                + self.weights[j * WEIGHT_GRID + i1][b] * u;
            let c = self.weights[j1 * WEIGHT_GRID + i][b] * (1.0 - u)
                + self.weights[j1 * WEIGHT_GRID + i1][b] * u;
            a * (1.0 - v) + c * v
        })
    }
}
