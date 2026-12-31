//! Distance-based automatic multi-bone weight generation for the 16x16 UV skin field.
use super::core::*;

/// Returns `root` and all of its descendants in bone-index order.
pub fn subtree_bones(rig: &SkeletonRig, root: usize) -> Vec<usize> {
    if root >= rig.bones.len() {
        return Vec::new();
    }
    let mut result = Vec::new();
    for i in 0..rig.bones.len() {
        let mut cursor = Some(i);
        for _ in 0..=rig.bones.len() {
            let Some(curr) = cursor else {
                break;
            };
            if curr == root {
                result.push(i);
                break;
            }
            cursor = rig.bones[curr].parent;
        }
    }
    result
}

/// Computes smooth, top-4 normalized weights across the 16x16 UV grid for a layer
/// using inverse-distance falloff to the selected bone segments.
///
/// If `candidate_bones` is empty, all bones in `rig` participate.
pub fn auto_skin_for_bones(
    rig: &SkeletonRig,
    bounds: [f32; 4],
    candidate_bones: &[usize],
) -> LayerSkin {
    let mut bones: Vec<usize> = if candidate_bones.is_empty() {
        (0..rig.bones.len()).collect()
    } else {
        let mut unique = Vec::with_capacity(candidate_bones.len());
        for &id in candidate_bones {
            if id < rig.bones.len() && !unique.contains(&id) {
                unique.push(id);
            }
        }
        unique
    };

    if bones.is_empty() {
        return LayerSkin {
            points: vec![WeightPoint::default(); PAINT_GRID * PAINT_GRID],
            vertices: None,
        };
    }
    if bones.len() == 1 {
        return LayerSkin::rigid(bones[0]);
    }
    bones.sort_unstable();

    let [bx, by, bw, bh] = bounds;
    let valid_bounds =
        bounds.iter().all(|v| v.is_finite()) && bw.abs() > 1e-4 && bh.abs() > 1e-4;
    if !valid_bounds {
        return LayerSkin::rigid(bones[0]);
    }

    let mut points = Vec::with_capacity(PAINT_GRID * PAINT_GRID);
    let mut scored: Vec<(usize, f32)> = Vec::with_capacity(bones.len());
    let denom = (PAINT_GRID - 1) as f32;

    for gy in 0..PAINT_GRID {
        let v = gy as f32 / denom;
        let py = by + v * bh;
        for gx in 0..PAINT_GRID {
            let u = gx as f32 / denom;
            let px = bx + u * bw;
            let p = [px, py];

            scored.clear();
            for &bone_idx in &bones {
                let b = &rig.bones[bone_idx];
                let closest = closest_on_segment(p, b.head, b.tail);
                let dist = length(sub(p, closest));
                let bone_len = length(sub(b.tail, b.head)).max(1.0);
                let sigma = (bone_len * 0.35).max(12.0);
                let nd = dist / sigma;
                // Smooth inverse-power falloff: balanced 50/50 at shared joints,
                // cleanly dominated by the closest bone along segment interiors.
                let score = 1.0 / (nd * nd * nd.max(0.5) + 0.04);
                scored.push((bone_idx, score));
            }

            scored.sort_unstable_by(|a, b| b.1.total_cmp(&a.1).then(a.0.cmp(&b.0)));
            let top = &scored[..scored.len().min(4)];
            let sum: f32 = top.iter().map(|(_, s)| *s).sum();

            let mut wp = WeightPoint::default();
            if sum > 0.0 {
                let mut total = 0.0f32;
                for (slot, &(bone_idx, score)) in top.iter().enumerate() {
                    let w = (score / sum).clamp(0.0, 1.0);
                    wp[slot] = Influence {
                        bone: bone_idx,
                        weight: w,
                    };
                    total += w;
                }
                if total > 1.0 {
                    let scale = 1.0 / total;
                    for inf in &mut wp {
                        inf.weight *= scale;
                    }
                }
            }
            points.push(wp);
        }
    }

    LayerSkin { points, vertices: None }
}
