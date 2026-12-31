//! Posed authoring lattice sampled from the same vertices sent to the renderer.
use super::{Live2DDeformState, Live2DFrameOutput};
use crate::live2d::layer_tree::{LayerTree2D, NodeId};

/// A displayed control and the linear response to an authored offset (row-major).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PosedWarpControl {
    pub position: [f32; 2],
    pub response: [f32; 4],
}

#[derive(Clone, Copy)]
struct Sample {
    bind: [f32; 2],
    displacement: [f32; 2],
    response: [f32; 4],
}

fn map(m: [f32; 4], p: [f32; 2]) -> [f32; 2] {
    [m[0] * p[0] + m[1] * p[1], m[2] * p[0] + m[3] * p[1]]
}

impl Live2DDeformState {
    /// Interpolate the posed displacement across a logical node's visible meshes.
    /// Remove this lattice's own contribution at the source vertices, then
    /// reapply the exact authored control offset at its original grid location.
    /// Other deformers, bones, parent/child animation and physics stay included.
    pub fn posed_warp_controls(
        &self,
        tree: &LayerTree2D,
        node: NodeId,
        grid: u32,
        frame: &Live2DFrameOutput,
        params: Option<&crate::live2d::Live2DParams>,
    ) -> Option<Vec<PosedWarpControl>> {
        let warp = tree
            .node(node)?
            .capabilities
            .local_warps
            .get(grid)?
            .warp
            .evaluated(tree, params);
        if !warp.enabled || !warp.valid() {
            return None;
        }
        let bounds = tree.node_bounds(node)?;
        let [x, y, w, h] = bounds;
        if w <= 0.0 || h <= 0.0 {
            return None;
        }
        let mut samples = Vec::new();
        for item in &frame.draw_items {
            if item.opacity <= 0.001 {
                continue;
            }
            let part = self.parts.get(item.part_index)?;
            let Some(animation) = self
                .last_node_animation
                .get(item.part_index)
                .and_then(Option::as_ref)
            else {
                continue;
            };
            let Some(local) = animation.local_warps.iter().find(|local| {
                local.node == node && local.grid == grid && local.warp.enabled && local.warp.valid()
            }) else {
                continue;
            };
            let [a, b, c, d, _, _] = animation.affine.0;
            let response = [a, b, c, d].map(|v| v * animation.warp * local.strength);
            let start = part.base_vertex_offset as usize;
            let count = part.base_positions.len() / 2;
            let Some(vertices) = frame.vertices.get(start..start + count) else {
                continue;
            };
            for (bind, posed) in part.base_positions.chunks_exact(2).zip(vertices) {
                let bind = [bind[0], bind[1]];
                let own = map(
                    [a, b, c, d],
                    local
                        .warp
                        .displacement_validated(local.bounds, bind)
                        .map(|v| v * animation.warp),
                );
                let displacement = std::array::from_fn(|k| posed.position[k] - bind[k] - own[k]);
                if bind
                    .iter()
                    .chain(&displacement)
                    .chain(&response)
                    .all(|v| v.is_finite())
                {
                    samples.push(Sample {
                        bind,
                        displacement,
                        response,
                    });
                }
            }
        }
        if samples.is_empty() {
            return None;
        }
        let [cols, rows] = warp.size;
        let mut result = Vec::with_capacity(warp.offsets.len());
        for (i, &offset) in warp.offsets.iter().enumerate() {
            let bind = [
                x + w * (i % cols) as f32 / (cols - 1) as f32,
                y + h * (i / cols) as f32 / (rows - 1) as f32,
            ];
            result.push(interpolate(&samples, bind, offset));
        }
        Some(result)
    }
}

/// Local inverse-distance interpolation of mesh motion, not of absolute positions.
/// This keeps controls outside sparse artwork anchored to the nearest artwork.
fn interpolate(samples: &[Sample], bind: [f32; 2], offset: [f32; 2]) -> PosedWarpControl {
    const K: usize = 8;
    let mut nearest = [(f32::INFINITY, 0usize); K];
    for (i, s) in samples.iter().enumerate() {
        let dx = s.bind[0] - bind[0];
        let dy = s.bind[1] - bind[1];
        let dist = dx * dx + dy * dy;
        if dist >= nearest[K - 1].0 {
            continue;
        }
        let j = nearest.partition_point(|entry| entry.0 <= dist);
        if j < K {
            nearest.copy_within(j..K - 1, j + 1);
            nearest[j] = (dist, i);
        }
    }
    let mut delta = [0.0; 2];
    let mut response = [0.0; 4];
    let mut total = 0.0;
    for (distance, index) in nearest.into_iter().filter(|p| p.0.is_finite()) {
        let s = samples[index];
        let weight = 1.0 / (distance + 1.0);
        total += weight;
        for k in 0..2 {
            delta[k] += s.displacement[k] * weight;
        }
        for k in 0..4 {
            response[k] += s.response[k] * weight;
        }
    }
    response = response.map(|v| v / total);
    let own = map(response, offset);
    PosedWarpControl {
        position: std::array::from_fn(|k| bind[k] + delta[k] / total + own[k]),
        response,
    }
}
