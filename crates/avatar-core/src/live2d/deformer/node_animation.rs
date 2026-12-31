//! Apply inherited node affine/mesh tracks after both legacy and shared skinning.
use super::{Live2DDeformState, Live2DFrameOutput};

impl Live2DDeformState {
    pub fn apply_node_animation(&self, out: &mut Live2DFrameOutput) {
        for (part, sample) in self.parts.iter().zip(&self.last_node_animation) {
            let Some(s) = sample else {
                continue;
            };
            if s.affine == Default::default() && s.bend == [0.0; 2] && s.vertex_offsets.is_empty() && s.local_warps.is_empty() {
                continue;
            }
            let start = part.base_vertex_offset as usize;
            let end = start + part.base_positions.len() / 2;
            let Some(vertices) = out.vertices.get_mut(start..end) else {
                continue;
            };
            // Validate each authored lattice once per part, not for every mesh vertex.
            let local_warps: Vec<_> = s.local_warps
                .iter()
                .filter(|local| local.warp.enabled && local.warp.valid())
                .collect();
            for (i, v) in vertices.iter_mut().enumerate() {
                let u = v.uv[0].clamp(0.0, 1.0);
                let t = v.uv[1].clamp(0.0, 1.0);
                // Generic mesh bend is anchored at the top edge, with maximum motion at the tip.
                let delta = s
                    .vertex_offsets
                    .get(&(i as u32))
                    .copied()
                    .unwrap_or_default();
                let mut p = [
                    v.position[0] + s.bend[0] * t * t + delta[0],
                    v.position[1] + s.bend[1] * u * u + delta[1],
                ];
                let bind = [part.base_positions[i*2],part.base_positions[i*2+1]];
                for local in &local_warps {
                    let delta=local.warp.displacement_validated(local.bounds,bind);
                    p[0]+=delta[0]*s.warp;
                    p[1]+=delta[1]*s.warp;
                }
                v.position = s.affine.point(p);
            }
        }
        // Explicit animated Z outranks automatic arm foreground ordering.
        if self
            .last_node_animation
            .iter()
            .flatten()
            .any(|s| s.z.abs() > 1e-6)
        {
            out.draw_items.sort_by(|a, b| {
                self.last_node_animation_z[a.part_index]
                    .total_cmp(&self.last_node_animation_z[b.part_index])
            });
            let last = out
                .draw_items
                .iter()
                .rposition(|d| self.fringe_indices.contains(&d.part_index) && d.opacity > 0.02);
            for (i, d) in out.draw_items.iter_mut().enumerate() {
                d.is_fringe_last = last == Some(i);
            }
        }
        // Keep optional procedural 3D hand replacements attached to the same transformed wrist.
        for (side, hand) in out.hand3d.iter_mut().enumerate() {
            let Some(hand) = hand else {
                continue;
            };
            let target = out
                .draw_items
                .iter()
                .find(|d| d.hand3d_side == Some(side as u8) && d.hand3d_replace)
                .or_else(|| {
                    out.draw_items
                        .iter()
                        .find(|d| d.hand3d_side == Some(side as u8))
                });
            if let Some(sample) = target
                .and_then(|d| self.last_node_animation.get(d.part_index))
                .and_then(Option::as_ref)
            {
                let a = sample.affine.point(hand.wrist);
                let b = sample.affine.point([
                    hand.wrist[0] + hand.dir[0] * hand.hand_len,
                    hand.wrist[1] + hand.dir[1] * hand.hand_len,
                ]);
                let v = [b[0] - a[0], b[1] - a[1]];
                let len = v[0].hypot(v[1]);
                if len > 1e-4 {
                    let lateral = sample
                        .affine
                        .point([hand.wrist[0] - hand.dir[1], hand.wrist[1] + hand.dir[0]]);
                    hand.across_scale *= (lateral[0] - a[0]).hypot(lateral[1] - a[1]);
                    hand.wrist = a;
                    hand.dir = [v[0] / len, v[1] / len];
                    hand.hand_len = len;
                }
            }
        }
    }
}
