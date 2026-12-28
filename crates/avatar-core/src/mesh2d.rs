//! 2D deformable artmesh representation and CPU deformer evaluator.

use crate::{lighting::normalize3, params::AvatarParams};

/// Single 2D mesh vertex with UV and pseudo-3D normal for 2D real-time lighting.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Vertex2D {
    pub position: [f32; 2],
    pub uv: [f32; 2],
    pub normal: [f32; 3],
    pub color: [f32; 4],
}

/// Per-vertex deformation weights controlling how parameters and physics warp this vertex.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DeformWeight {
    pub head_follow: f32,
    pub depth_parallax: f32,
    pub breath_scale: f32,
    pub sway_weight: f32,
    pub blink_weight: f32,
    pub mouth_weight: f32,
    pub pivot: [f32; 2],
}

impl Default for DeformWeight {
    fn default() -> Self {
        Self {
            head_follow: 0.0,
            depth_parallax: 0.0,
            breath_scale: 0.0,
            sway_weight: 0.0,
            blink_weight: 0.0,
            mouth_weight: 0.0,
            pivot: [0.0, 0.0],
        }
    }
}

/// Named 2D artmesh layer (analogous to a Live2D ArtMesh drawable).
#[derive(Debug, Clone)]
pub struct MeshLayer2D {
    pub id: String,
    pub z_order: i32,
    pub material_id: u32,
    pub opacity: f32,
    pub visible: bool,
    pub rest_vertices: Vec<Vertex2D>,
    pub weights: Vec<DeformWeight>,
    pub indices: Vec<u16>,
}

/// Contiguous draw range sharing the same material inside a flattened deformed mesh.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DrawBatch2D {
    pub material_id: u32,
    pub index_start: u32,
    pub index_count: u32,
}

/// Z-sorted evaluated mesh ready for GPU upload.
#[derive(Debug, Clone, Default)]
pub struct DeformedMesh2D {
    pub vertices: Vec<Vertex2D>,
    pub indices: Vec<u16>,
    pub batches: Vec<DrawBatch2D>,
}

/// Evaluates all visible 2D layers against `params` (including physics sway).
pub fn evaluate_deformed_mesh(layers: &[MeshLayer2D], params: &AvatarParams) -> DeformedMesh2D {
    let mut order: Vec<usize> = layers
        .iter()
        .enumerate()
        .filter(|(_, layer)| layer.visible && layer.opacity > 0.001)
        .map(|(idx, _)| idx)
        .collect();
    order.sort_by_key(|&idx| layers[idx].z_order);

    let total_verts: usize = order.iter().map(|&i| layers[i].rest_vertices.len()).sum();
    let total_indices: usize = order.iter().map(|&i| layers[i].indices.len()).sum();

    let mut out = DeformedMesh2D {
        vertices: Vec::with_capacity(total_verts),
        indices: Vec::with_capacity(total_indices),
        batches: Vec::with_capacity(order.len()),
    };

    let head_x_norm = params.head_angle_x / 30.0;
    let head_y_norm = params.head_angle_y / 30.0;
    let head_roll_rad = params.head_angle_z.to_radians();
    let (sin_r, cos_r) = head_roll_rad.sin_cos();

    let body_shift_x = (params.body_angle_x / 10.0) * 0.05;
    let breath_offset = (params.breath - 0.5) * 0.035;
    let sway_x = params.hair_sway_x * 0.09;
    let sway_y = params.hair_sway_y * 0.035;

    for idx in order {
        let layer = &layers[idx];
        let base_vertex = out.vertices.len() as u16;
        let index_start = out.indices.len() as u32;

        for (v, w) in layer.rest_vertices.iter().zip(layer.weights.iter()) {
            let mut x = v.position[0];
            let mut y = v.position[1];
            let mut normal = v.normal;

            if w.blink_weight.abs() > f32::EPSILON {
                let open = if w.blink_weight > 0.0 {
                    params.eye_l_open
                } else {
                    params.eye_r_open
                };
                let scale_y = 0.08 + 0.92 * open;
                y = w.pivot[1] + (y - w.pivot[1]) * scale_y;
            }

            if w.mouth_weight.abs() > f32::EPSILON {
                y += w.mouth_weight * params.mouth_open_y * 0.065;
            }

            if w.breath_scale.abs() > f32::EPSILON {
                y += breath_offset * w.breath_scale;
                x *= 1.0 + breath_offset * 0.35 * w.breath_scale;
            }

            if w.sway_weight.abs() > f32::EPSILON {
                x += sway_x * w.sway_weight;
                y += sway_y * w.sway_weight - sway_x.abs() * 0.18 * w.sway_weight;
            }

            if w.head_follow.abs() > f32::EPSILON {
                let px = w.pivot[0];
                let py = w.pivot[1];
                let dx = x - px;
                let dy = y - py;
                let rx = dx * cos_r - dy * sin_r;
                let ry = dx * sin_r + dy * cos_r;
                x = px + rx * w.head_follow + dx * (1.0 - w.head_follow);
                y = py + ry * w.head_follow + dy * (1.0 - w.head_follow);

                let parallax = 0.095 * w.head_follow + 0.065 * w.depth_parallax;
                x += head_x_norm * parallax;
                y += head_y_norm * (0.065 * w.head_follow + 0.035 * w.depth_parallax);

                // Tilt vertex normals subtly with head orientation so 2D lighting reacts dynamically.
                let nx = normal[0] * cos_r - normal[1] * sin_r + head_x_norm * 0.35 * w.head_follow;
                let ny = normal[0] * sin_r + normal[1] * cos_r + head_y_norm * 0.25 * w.head_follow;
                normal = normalize3([nx, ny, normal[2]]);
            }

            x += body_shift_x;

            let mut color = v.color;
            color[3] *= layer.opacity;

            out.vertices.push(Vertex2D {
                position: [x, y],
                uv: v.uv,
                normal,
                color,
            });
        }

        for &index in &layer.indices {
            out.indices.push(base_vertex + index);
        }

        let index_count = layer.indices.len() as u32;
        if let Some(last) = out.batches.last_mut()
            && last.material_id == layer.material_id
        {
            last.index_count += index_count;
        } else {
            out.batches.push(DrawBatch2D {
                material_id: layer.material_id,
                index_start,
                index_count,
            });
        }
    }

    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rig::build_prototype_scene;

    #[test]
    fn evaluates_prototype_mesh_with_valid_batches() {
        let proto = build_prototype_scene();
        let mesh = evaluate_deformed_mesh(&proto.layers, &AvatarParams::default());

        assert!(!mesh.vertices.is_empty());
        assert!(!mesh.batches.is_empty());
        assert_eq!(mesh.indices.len() % 3, 0);
        let batched: u32 = mesh.batches.iter().map(|b| b.index_count).sum();
        assert_eq!(batched as usize, mesh.indices.len());
    }

    #[test]
    fn physics_hair_sway_deforms_hair_vertices() {
        let proto = build_prototype_scene();
        let neutral = evaluate_deformed_mesh(&proto.layers, &AvatarParams::default());

        let mut swayed_params = AvatarParams::default();
        swayed_params.hair_sway_x = 0.85;
        let swayed = evaluate_deformed_mesh(&proto.layers, &swayed_params);

        let moved = neutral
            .vertices
            .iter()
            .zip(swayed.vertices.iter())
            .any(|(a, b)| (a.position[0] - b.position[0]).abs() > 0.03);
        assert!(moved, "expected hair_sway_x to deform weighted mesh layers");
    }
}
