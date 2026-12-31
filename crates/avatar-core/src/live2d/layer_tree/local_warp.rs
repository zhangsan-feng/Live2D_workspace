//! Authored local lattice shared by group and artwork nodes, in model-space pixels.
use super::{LayerNodeKind, LayerTree2D, NodeId};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LocalWarp {
    pub size: [usize; 2],
    pub offsets: Vec<[f32; 2]>,
    pub enabled: bool,
}
impl Default for LocalWarp {
    fn default() -> Self {
        Self {
            size: [3, 3],
            offsets: vec![[0.0; 2]; 9],
            enabled: true,
        }
    }
}
impl LocalWarp {
    pub fn valid(&self) -> bool {
        self.size.iter().all(|n| (2..=16).contains(n))
            && self.offsets.len() == self.size[0] * self.size[1]
            && self
                .offsets
                .iter()
                .flatten()
                .all(|v| v.is_finite() && v.abs() <= 10000.0)
    }
    pub fn displacement(&self, bounds: [f32; 4], point: [f32; 2]) -> [f32; 2] {
        if !self.enabled || !self.valid() {
            return [0.0; 2];
        }
        let [cols, rows] = self.size;
        let x = ((point[0] - bounds[0]) / bounds[2].max(1.0)).clamp(0.0, 1.0) * (cols - 1) as f32;
        let y = ((point[1] - bounds[1]) / bounds[3].max(1.0)).clamp(0.0, 1.0) * (rows - 1) as f32;
        let (i, j) = (x.floor() as usize, y.floor() as usize);
        let (u, v) = (x - i as f32, y - j as f32);
        let (i1, j1) = ((i + 1).min(cols - 1), (j + 1).min(rows - 1));
        let sample = |i: usize, j: usize, k: usize| self.offsets[j * cols + i][k];
        std::array::from_fn(|k| {
            (sample(i, j, k) * (1.0 - u) + sample(i1, j, k) * u) * (1.0 - v)
                + (sample(i, j1, k) * (1.0 - u) + sample(i1, j1, k) * u) * v
        })
    }
}
impl LayerTree2D {
    pub fn node_bounds(&self, node: NodeId) -> Option<[f32; 4]> {
        let mut bounds: Option<[f32; 4]> = None;
        for id in self.subtree_leaves(node) {
            let LayerNodeKind::ArtLayer {
                bounds: [x, y, w, h],
                ..
            } = self.nodes[id].kind
            else {
                continue;
            };
            bounds = Some(match bounds {
                None => [x, y, w, h],
                Some([a, b, c, d]) => {
                    let l = x.min(a);
                    let t = y.min(b);
                    [l, t, (a + c).max(x + w) - l, (b + d).max(y + h) - t]
                }
            });
        }
        bounds
    }
}
