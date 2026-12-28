//! Forward kinematics and CPU linear blend skinning for 3D skeletal models.

use std::collections::HashMap;

use crate::scene3d::{Bone3D, MeshVertex3D, Model3D, Vec3, add, cross, dot, scale, sub, unit};

#[derive(Debug, Clone, Copy)]
struct Mat3 {
    cols: [Vec3; 3],
}

impl Mat3 {
    const IDENTITY: Self = Self {
        cols: [[1., 0., 0.], [0., 1., 0.], [0., 0., 1.]],
    };

    fn from_euler_xyz_deg(deg: [f32; 3]) -> Self {
        let (sx, cx) = deg[0].to_radians().sin_cos();
        let (sy, cy) = deg[1].to_radians().sin_cos();
        let (sz, cz) = deg[2].to_radians().sin_cos();
        let rx = Self {
            cols: [[1., 0., 0.], [0., cx, sx], [0., -sx, cx]],
        };
        let ry = Self {
            cols: [[cy, 0., -sy], [0., 1., 0.], [sy, 0., cy]],
        };
        let rz = Self {
            cols: [[cz, sz, 0.], [-sz, cz, 0.], [0., 0., 1.]],
        };
        rz.mul(ry).mul(rx)
    }

    fn from_quaternion([x, y, z, w]: [f32; 4]) -> Self {
        Self {
            cols: [
                [
                    1. - 2. * (y * y + z * z),
                    2. * (x * y + w * z),
                    2. * (x * z - w * y),
                ],
                [
                    2. * (x * y - w * z),
                    1. - 2. * (x * x + z * z),
                    2. * (y * z + w * x),
                ],
                [
                    2. * (x * z + w * y),
                    2. * (y * z - w * x),
                    1. - 2. * (x * x + y * y),
                ],
            ],
        }
    }
    fn mul_vec(self, v: Vec3) -> Vec3 {
        [
            self.cols[0][0] * v[0] + self.cols[1][0] * v[1] + self.cols[2][0] * v[2],
            self.cols[0][1] * v[0] + self.cols[1][1] * v[1] + self.cols[2][1] * v[2],
            self.cols[0][2] * v[0] + self.cols[1][2] * v[1] + self.cols[2][2] * v[2],
        ]
    }

    fn mul(self, rhs: Self) -> Self {
        Self {
            cols: [
                self.mul_vec(rhs.cols[0]),
                self.mul_vec(rhs.cols[1]),
                self.mul_vec(rhs.cols[2]),
            ],
        }
    }
}

/// World-space transform for one evaluated bone relative to bind pose.
#[derive(Debug, Clone, Copy)]
pub struct EvaluatedBone {
    pub head: Vec3,
    pub tail: Vec3,
    rot: Mat3,
    bind_head: Vec3,
}

impl EvaluatedBone {
    pub fn world_to_local_direction(&self, v: Vec3) -> Vec3 {
        self.rot.cols.map(|c| dot(c, v))
    }
    fn transform_point(&self, p: Vec3) -> Vec3 {
        add(self.head, self.rot.mul_vec(sub(p, self.bind_head)))
    }

    fn transform_normal(&self, n: Vec3) -> Vec3 {
        self.rot.mul_vec(n)
    }
}

/// Evaluates world-space bone poses via topological forward kinematics.
pub fn evaluate_skeleton(
    bones: &[Bone3D],
    rotations_deg: &HashMap<usize, [f32; 3]>,
) -> Vec<EvaluatedBone> {
    evaluate_skeleton_with_motion(bones, rotations_deg, &HashMap::new())
}

pub fn evaluate_skeleton_with_motion(
    bones: &[Bone3D],
    rotations_deg: &HashMap<usize, [f32; 3]>,
    motion: &HashMap<usize, crate::motion3d::BoneMotionPose>,
) -> Vec<EvaluatedBone> {
    let n = bones.len();
    let mut out = vec![
        EvaluatedBone {
            head: [0.; 3],
            tail: [0.; 3],
            rot: Mat3::IDENTITY,
            bind_head: [0.; 3],
        };
        n
    ];
    let mut visited = vec![false; n];

    fn eval_idx(
        idx: usize,
        bones: &[Bone3D],
        rotations_deg: &HashMap<usize, [f32; 3]>,
        motion: &HashMap<usize, crate::motion3d::BoneMotionPose>,
        out: &mut [EvaluatedBone],
        visited: &mut [bool],
        depth: usize,
    ) {
        if visited[idx] || depth > 128 {
            return;
        }
        visited[idx] = true;
        let bone = &bones[idx];
        let manual_rot = rotations_deg
            .get(&idx)
            .copied()
            .map(Mat3::from_euler_xyz_deg)
            .unwrap_or(Mat3::IDENTITY);
        let pose = motion.get(&idx).copied().unwrap_or_default();
        let local_rot = Mat3::from_quaternion(pose.rotation).mul(manual_rot);
        let (world_rot, world_head) = match bone.parent {
            Some(p) if p < bones.len() && p != idx => {
                eval_idx(p, bones, rotations_deg, motion, out, visited, depth + 1);
                let parent = out[p];
                let offset = add(sub(bone.head, bones[p].head), pose.translation);
                (
                    parent.rot.mul(local_rot),
                    add(parent.head, parent.rot.mul_vec(offset)),
                )
            }
            _ => (local_rot, add(bone.head, pose.translation)),
        };
        let tail_offset = sub(bone.tail, bone.head);
        let world_tail = add(world_head, world_rot.mul_vec(tail_offset));
        out[idx] = EvaluatedBone {
            head: world_head,
            tail: world_tail,
            rot: world_rot,
            bind_head: bone.head,
        };
    }

    for i in 0..n {
        eval_idx(i, bones, rotations_deg, motion, &mut out, &mut visited, 0);
    }
    out
}

/// Applies linear blend skinning to a model's vertices using evaluated bone transforms.
pub fn skin_model_vertices(model: &Model3D, posed: &[EvaluatedBone]) -> Vec<MeshVertex3D> {
    skin_model_vertices_with_morphs(model, posed, &HashMap::new())
}
pub fn skin_model_vertices_with_morphs(
    model: &Model3D,
    posed: &[EvaluatedBone],
    morphs: &HashMap<usize, f32>,
) -> Vec<MeshVertex3D> {
    use crate::rig3d::MorphEffect3D;
    let mut morphed = (!morphs.is_empty()).then(|| model.vertices.clone());
    for (&i, &weight) in morphs {
        if let Some(m) = model.morphs.get(i)
            && let MorphEffect3D::Vertex(offsets) = &m.effect
        {
            for &(index, delta) in offsets {
                if let Some(v) = morphed.as_mut().and_then(|v| v.get_mut(index as usize)) {
                    v.position = add(v.position, scale(delta, weight));
                }
            }
        }
    }
    let vertices = morphed.as_deref().unwrap_or(&model.vertices);
    if posed.is_empty() || model.skin_weights.len() != vertices.len() {
        return morphed.unwrap_or_else(|| model.vertices.clone());
    }
    vertices
        .iter()
        .zip(model.skin_weights.iter())
        .map(|(v, sw)| {
            let mut pos = [0.0f32; 3];
            let mut nrm = [0.0f32; 3];
            let mut total_w = 0.0f32;
            for lane in 0..4 {
                let w = sw.weights[lane];
                if w <= 1e-5 {
                    continue;
                }
                let idx = sw.joints[lane] as usize;
                if let Some(bone) = posed.get(idx) {
                    let tp = bone.transform_point(v.position);
                    let tn = bone.transform_normal(v.normal);
                    pos = add(pos, scale(tp, w));
                    nrm = add(nrm, scale(tn, w));
                    total_w += w;
                }
            }
            if total_w <= 1e-4 {
                *v
            } else {
                let inv = 1.0 / total_w;
                MeshVertex3D {
                    position: scale(pos, inv),
                    normal: unit(nrm),
                    color: v.color,
                    uv: v.uv,
                }
            }
        })
        .collect()
}

/// Builds bone display line segments (each pair is `[a, b]` plus `is_selected`).
pub fn bone_display_segments(
    bones: &[Bone3D],
    posed: &[EvaluatedBone],
    selected: Option<usize>,
) -> Vec<(Vec3, Vec3, bool)> {
    let mut segments = Vec::with_capacity(bones.len());
    for (idx, bone) in bones.iter().enumerate() {
        let Some(ev) = posed.get(idx) else { continue };
        let len_sq = dot(sub(ev.tail, ev.head), sub(ev.tail, ev.head));
        let (a, b) = if len_sq > 1e-7 {
            (ev.head, ev.tail)
        } else if let Some(pi) = bone.parent
            && let Some(p) = posed.get(pi)
        {
            let plen_sq = dot(sub(ev.head, p.head), sub(ev.head, p.head));
            // Skip long fallback rays from floating helper/IK bones straight down to root bone 0.
            if plen_sq > 1e-7 && (pi != 0 || plen_sq < 0.36) {
                (p.head, ev.head)
            } else {
                continue;
            }
        } else {
            continue;
        };
        let sel = selected == Some(idx);
        let _ = cross;
        segments.push((a, b, sel));
    }
    segments
}

/// Generates Blender-style 3D wireframe gizmos for the directional key light (Sun) and point lights.
pub fn light_gizmo_segments(
    enabled: bool,
    key_dir: Vec3,
    key_color: [f32; 3],
    point_lights: &[(Vec3, [f32; 3])],
    scene_center: Vec3,
    scene_radius: f32,
) -> Vec<(Vec3, Vec3, [f32; 3])> {
    let mut out = Vec::with_capacity(96 + point_lights.len() * 48);
    let radius = scene_radius.clamp(0.6, 8.0);
    let boost_color = |c: [f32; 3]| -> [f32; 3] {
        if enabled {
            [
                (c[0] * 0.75 + 0.25).clamp(0.0, 1.0),
                (c[1] * 0.75 + 0.25).clamp(0.0, 1.0),
                (c[2] * 0.75 + 0.25).clamp(0.0, 1.0),
            ]
        } else {
            [0.42, 0.43, 0.46]
        }
    };
    let push_ring = |out: &mut Vec<(Vec3, Vec3, [f32; 3])>,
                     center: Vec3,
                     u: Vec3,
                     v: Vec3,
                     r: f32,
                     steps: usize,
                     col: [f32; 3]| {
        for i in 0..steps {
            let a0 = std::f32::consts::TAU * (i as f32) / (steps as f32);
            let a1 = std::f32::consts::TAU * ((i + 1) as f32) / (steps as f32);
            let p0 = add(center, add(scale(u, a0.cos() * r), scale(v, a0.sin() * r)));
            let p1 = add(center, add(scale(u, a1.cos() * r), scale(v, a1.sin() * r)));
            out.push((p0, p1, col));
        }
    };
    let push_ground_drop =
        |out: &mut Vec<(Vec3, Vec3, [f32; 3])>, pos: Vec3, tick: f32, col: [f32; 3]| {
            let g = [pos[0], pos[1], 0.0];
            let drop_col = [col[0] * 0.55, col[1] * 0.55, col[2] * 0.55];
            out.push((pos, g, drop_col));
            out.push(([g[0] - tick, g[1], 0.0], [g[0] + tick, g[1], 0.0], drop_col));
            out.push(([g[0], g[1] - tick, 0.0], [g[0], g[1] + tick, 0.0], drop_col));
        };

    // 1. Directional Key Light (Sun gizmo positioned along key_dir from scene center)
    let klen = dot(key_dir, key_dir).sqrt();
    if klen > 1e-5 {
        let dir = scale(key_dir, 1.0 / klen);
        let up_ref = if dir[2].abs() < 0.92 {
            [0.0, 0.0, 1.0]
        } else {
            [1.0, 0.0, 0.0]
        };
        let u_raw = cross(up_ref, dir);
        let u_len = dot(u_raw, u_raw).sqrt().max(1e-5);
        let u = scale(u_raw, 1.0 / u_len);
        let v = cross(dir, u);

        let sun_dist = (radius * 1.55).clamp(1.35, 6.0);
        let sun_pos = add(scene_center, scale(dir, sun_dist));
        let sun_r = (radius * 0.11).clamp(0.08, 0.24);
        let sun_col = if enabled {
            [
                (key_color[0] * 0.85 + 0.15).clamp(0.0, 1.0),
                (key_color[1] * 0.80 + 0.12).clamp(0.0, 1.0),
                (key_color[2] * 0.35 + 0.05).clamp(0.0, 1.0),
            ]
        } else {
            [0.42, 0.43, 0.46]
        };
        let ray_col = if enabled {
            [1.0, 0.92, 0.42]
        } else {
            [0.38, 0.39, 0.42]
        };

        // Inner & outer sun rings
        push_ring(&mut out, sun_pos, u, v, sun_r * 0.55, 10, sun_col);
        push_ring(&mut out, sun_pos, u, v, sun_r, 14, sun_col);
        // 8 sunburst ticks around the sun disc
        for i in 0..8 {
            let a = std::f32::consts::TAU * (i as f32) / 8.0;
            let radial = add(scale(u, a.cos()), scale(v, a.sin()));
            out.push((
                add(sun_pos, scale(radial, sun_r * 1.25)),
                add(sun_pos, scale(radial, sun_r * 1.85)),
                ray_col,
            ));
        }
        // Directional light beam from sun toward character center + arrowhead
        let tip = add(scene_center, scale(dir, radius * 0.48));
        out.push((sun_pos, tip, ray_col));
        let head_base = add(tip, scale(dir, sun_r * 1.1));
        for side in [
            scale(u, sun_r * 0.45),
            scale(u, -sun_r * 0.45),
            scale(v, sun_r * 0.45),
            scale(v, -sun_r * 0.45),
        ] {
            out.push((tip, add(head_base, side), ray_col));
        }
        push_ground_drop(&mut out, sun_pos, sun_r * 0.85, sun_col);
    }

    // 2. Point Lights (Blender-style wireframe bulb + outer halo + vertical ground line)
    let bulb_r = (radius * 0.075).clamp(0.06, 0.18);
    for &(pos, color) in point_lights {
        let col = boost_color(color);
        push_ring(&mut out, pos, [1., 0., 0.], [0., 1., 0.], bulb_r, 12, col);
        push_ring(&mut out, pos, [1., 0., 0.], [0., 0., 1.], bulb_r, 12, col);
        push_ring(&mut out, pos, [0., 1., 0.], [0., 0., 1.], bulb_r, 12, col);
        // Outer dashed-style 6-ray halo
        for axis in [
            [1., 0., 0.],
            [-1., 0., 0.],
            [0., 1., 0.],
            [0., -1., 0.],
            [0., 0., 1.],
            [0., 0., -1.],
        ] {
            out.push((
                add(pos, scale(axis, bulb_r * 1.35)),
                add(pos, scale(axis, bulb_r * 2.05)),
                col,
            ));
        }
        push_ground_drop(&mut out, pos, bulb_r * 0.95, col);
    }

    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scene3d::{MeshMaterial3D, SkinWeight3D};

    #[test]
    fn fk_and_skinning_rotate_child_bone_and_vertices() {
        let bones = vec![
            Bone3D {
                name: "root".into(),
                name_en: "root".into(),
                parent: None,
                head: [0., 0., 0.],
                tail: [0., 0., 1.],
            },
            Bone3D {
                name: "head".into(),
                name_en: "head".into(),
                parent: Some(0),
                head: [0., 0., 1.],
                tail: [0., 0., 2.],
            },
        ];
        let mut rots = HashMap::new();
        rots.insert(0, [90.0, 0.0, 0.0]);
        let posed = evaluate_skeleton(&bones, &rots);
        assert!((posed[1].head[1] + 1.0).abs() < 1e-4);
        assert!(posed[1].head[2].abs() < 1e-4);

        let verts = vec![
            MeshVertex3D {
                position: [0., 0., 2.],
                normal: [0., -1., 0.],
                color: [1.; 3],
                uv: [0.; 2],
            };
            3
        ];
        let weights = vec![
            SkinWeight3D {
                joints: [1, 0, 0, 0],
                weights: [1., 0., 0., 0.],
            };
            3
        ];
        let mut model = Model3D::with_materials(
            "test".into(),
            verts,
            vec![MeshMaterial3D {
                name: "default".into(),
                vertices: 0..3,
                albedo: None,
                diffuse: [1.; 4],
            }],
        )
        .unwrap();
        model.bones = bones;
        model.skin_weights = weights;
        let skinned = skin_model_vertices(&model, &posed);
        assert!((skinned[0].position[1] + 2.0).abs() < 1e-4);
    }
}
