//! Render authored topology by interpolating original posed vertices; source skin and keyform indices remain stable.
use super::*;
use crate::live2d::layer_tree::LayerTree2D;

impl Live2DDeformState {
    pub fn apply_edited_topology(
        &self,
        tree: &LayerTree2D,
        out: &mut Live2DFrameOutput,
    ) -> Option<(Vec<u32>, Vec<u32>)> {
        if !tree.nodes.iter().any(|n| n.capabilities.topology.is_some()) {
            return None;
        }
        let mut indices = self.static_indices.clone();
        let mut wire = self.static_wire_indices.clone();
        for (part_index, part) in self.parts.iter().enumerate() {
            let Some(topology) = tree
                .find_by_part(&part.meta.id)
                .and_then(|id| tree.node(id))
                .and_then(|n| n.capabilities.topology.as_ref())
            else {
                continue;
            };
            if topology.source_count != part.base_positions.len() / 2 {
                continue;
            }
            let source_start = part.base_vertex_offset as usize;
            let base = out.vertices.len() as u32;
            for v in &topology.vertices {
                let mut result = Live2DVertex::default();
                for &(i, weight) in &v.source {
                    let src = out.vertices[source_start + i as usize];
                    for k in 0..2 {
                        result.position[k] += src.position[k] * weight;
                        result.uv[k] += src.uv[k] * weight;
                    }
                }
                for k in 0..2 {
                    result.position[k] += v.offset[k];
                }
                out.vertices.push(result);
            }
            let start = indices.len() as u32;
            let wire_start = wire.len() as u32;
            for t in &topology.triangles {
                let [a, b, c] = t.map(|i| base + i);
                indices.extend([a, b, c]);
                wire.extend([a, b, b, c, c, a]);
            }
            for item in out
                .draw_items
                .iter_mut()
                .chain(out.mask_sources.iter_mut())
                .filter(|d| d.part_index == part_index)
            {
                item.index_start = start;
                item.index_count = indices.len() as u32 - start;
                item.wire_index_start = wire_start;
                item.wire_index_count = wire.len() as u32 - wire_start;
            }
        }
        Some((indices, wire))
    }
}
