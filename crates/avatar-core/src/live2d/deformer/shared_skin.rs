//! Shared-tree LBS applied to the existing evaluated 2D frame on the render thread.
use super::{Live2DVertex, kinematics::FrameKinematics};
use crate::live2d::{
    params::Live2DParams,
    skeleton2d::{BoneAnchor, BoneTransform, Influence, LayerSkin, Point, SkeletonRig},
};
use std::sync::Arc;

#[derive(Clone, Copy, Default)]
pub(super) struct VertexWeights {
    indices: [u16; 4],
    weights: [f32; 4],
}

/// Rigid 2D frame mapping rest canvas points into the live FFD anchor pose.
#[derive(Debug, Clone, Copy, Default)]
pub(super) struct AnchorFrame {
    pub rest: Point,
    pub live: Point,
    pub roll: f32,
}

impl AnchorFrame {
    #[inline]
    pub fn transform(self, p: Point) -> Point {
        if self.roll.abs() < 1e-7 {
            return [
                p[0] + (self.live[0] - self.rest[0]),
                p[1] + (self.live[1] - self.rest[1]),
            ];
        }
        let (s, c) = self.roll.sin_cos();
        let dx = p[0] - self.rest[0];
        let dy = p[1] - self.rest[1];
        [
            self.live[0] + c * dx - s * dy,
            self.live[1] + s * dx + c * dy,
        ]
    }
}

/// Per-frame live FFD anchor transforms extracted once from `FrameKinematics`.
#[derive(Debug, Clone, Copy, Default)]
pub(super) struct SkeletonAnchorFrames {
    pub head: AnchorFrame,
    pub neck: AnchorFrame,
    pub body: AnchorFrame,
}

impl SkeletonAnchorFrames {
    pub fn from_kinematics(kin: &FrameKinematics) -> Self {
        let body_rest = [
            kin.body_pivot_x,
            kin.neck_base_y + (kin.body_pivot_y - kin.neck_base_y) * 0.35,
        ];
        let body_live = kin.eval_body_point(body_rest[0], body_rest[1], 1.0, true);
        let uw = ((kin.body_pivot_y - body_rest[1]) / kin.upper_span).clamp(0.0, 1.05);
        let body_roll = kin.bz_rad * 0.52 * (0.32 + 0.68 * uw).min(1.0);
        Self {
            head: AnchorFrame {
                rest: [kin.head_base_x, kin.head_base_y],
                live: [kin.live_head_x, kin.live_head_y],
                roll: kin.head_own_roll + kin.body_roll_at_head,
            },
            neck: AnchorFrame {
                rest: [kin.neck_base_x, kin.neck_base_y],
                live: [kin.live_neck_x, kin.live_neck_y],
                roll: kin.neck_roll + kin.live_body_roll_at_neck,
            },
            body: AnchorFrame {
                rest: body_rest,
                live: body_live,
                roll: body_roll,
            },
        }
    }

    #[inline]
    fn frame_for(&self, anchor: BoneAnchor) -> AnchorFrame {
        match anchor {
            BoneAnchor::None => AnchorFrame::default(),
            BoneAnchor::Head => self.head,
            BoneAnchor::Neck => self.neck,
            BoneAnchor::Body => self.body,
        }
    }
}

#[derive(Default)]
pub(super) struct SkinCache {
    pub rig: Arc<SkeletonRig>,
    pub parts: Vec<Option<Vec<VertexWeights>>>,
    pub bone_anchors: Vec<BoneAnchor>,
    pub part_suppresses_physics3: Vec<bool>,
    pub any_suppressed: bool,
}

pub(super) fn skin_uses_dynamic_bone(binding: &LayerSkin, rig: &SkeletonRig) -> bool {
    binding.points.iter().any(|pt| {
        pt.iter().any(|inf| {
            inf.weight > 1e-4 && rig.bones.get(inf.bone).is_some_and(|b| b.dynamic)
        })
    })
}

/// Zeroes secondary-motion Physics3 sway parameters for parts already driven by
/// dynamic shared-skeleton bones, preventing double-swinging while preserving
/// primary head/body/breath/expression motion.
pub(super) fn suppress_physics3_sway_params(params: &Live2DParams) -> Live2DParams {
    let mut out = params.clone();
    for id in [
        "ParamHairFront",
        "ParamHairSide1",
        "ParamHairSide2",
        "ParamHairBack1",
        "ParamHairBack2",
        "ParamAhoge",
        "ParamHeadPendant",
        "ParamSkirtSway",
        "ParamSkirtSway2",
        "ParamRibbonSway",
        "ParamTailSway",
    ] {
        out.set(id, 0.0);
    }
    out
}

fn weights_at(binding: &LayerSkin, uv: Point) -> VertexWeights {
    let mut merged = [Influence::default(); 16];
    let mut n = 0;
    for (point, blend) in binding.samples(uv) {
        if blend <= 0.0 {
            continue;
        }
        for influence in point {
            if influence.weight <= 0.0 {
                continue;
            }
            let w = influence.weight * blend;
            if let Some(existing) = merged[..n].iter_mut().find(|x| x.bone == influence.bone) {
                existing.weight += w;
            } else {
                merged[n] = Influence {
                    bone: influence.bone,
                    weight: w,
                };
                n += 1;
            }
        }
    }
    let mut result = VertexWeights::default();
    if n == 0 {
        return result;
    }
    let total = merged[..n].iter().map(|w| w.weight).sum::<f32>().min(1.0);
    merged[..n].sort_unstable_by(|a, b| b.weight.total_cmp(&a.weight).then(a.bone.cmp(&b.bone)));
    let best = &merged[..n.min(4)];
    let scale = total / best.iter().map(|w| w.weight).sum::<f32>();
    for (i, w) in best.iter().enumerate() {
        result.indices[i] = w.bone as u16;
        result.weights[i] = w.weight * scale;
    }
    result
}

pub(super) fn compile(binding: &LayerSkin, uvs: &[f32]) -> Vec<VertexWeights> {
    uvs.chunks_exact(2)
        .map(|uv| weights_at(binding, [uv[0], uv[1]]))
        .collect()
}

/// Affine displacement matrices, once per bone per frame (never sin/cos per vertex).
/// When a bone follows a live FFD anchor (`Head`/`Neck`/`Body`), its rest & posed pivots
/// are mapped into the anchor's live frame so rotations never drift during head turn or breath.
pub(super) fn matrices(
    pose: &[BoneTransform],
    bone_anchors: &[BoneAnchor],
    frames: &SkeletonAnchorFrames,
) -> Vec<[f32; 4]> {
    pose.iter()
        .enumerate()
        .map(|(i, b)| {
            let anchor = bone_anchors.get(i).copied().unwrap_or(BoneAnchor::None);
            let frame = frames.frame_for(anchor);
            let rest_head = frame.transform(b.rest_head);
            let head = frame.transform(b.head);
            let (s, c) = b.angle.sin_cos();
            [
                c - 1.0,
                s,
                head[0] - c * rest_head[0] + s * rest_head[1],
                head[1] - s * rest_head[0] - c * rest_head[1],
            ]
        })
        .collect()
}

pub(super) fn skin(
    weights: &[VertexWeights],
    matrices: &[[f32; 4]],
    vertices: &mut [Live2DVertex],
) {
    for (vertex, weights) in vertices.iter_mut().zip(weights) {
        let [x, y] = vertex.position;
        let [mut dx, mut dy] = [0.0, 0.0];
        for (&id, &w) in weights.indices.iter().zip(&weights.weights) {
            if w <= 0.0 {
                continue;
            }
            let Some(&[c, s, tx, ty]) = matrices.get(id as usize) else {
                continue;
            };
            dx += w * (c * x - s * y + tx);
            dy += w * (s * x + c * y + ty);
        }
        vertex.position = [x + dx, y + dy];
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::live2d::skeleton2d::*;
    #[test]
    fn shared_transform_keeps_two_layer_seam_together() {
        let binding = LayerSkin::rigid(0);
        let pose = [BoneTransform {
            rest_head: [0., 0.],
            head: [2., 3.],
            tail: [2., 13.],
            angle: 0.2,
        }];
        let mut a = [Live2DVertex {
            position: [10., 10.],
            uv: [0., 1.],
        }];
        let mut b = [Live2DVertex {
            position: [10., 10.],
            uv: [1., 0.],
        }];
        let matrices = matrices(&pose, &[BoneAnchor::None], &SkeletonAnchorFrames::default());
        skin(&compile(&binding, &[0., 1.]), &matrices, &mut a);
        skin(&compile(&binding, &[1., 0.]), &matrices, &mut b);
        assert_eq!(a[0].position, b[0].position);
        assert_eq!(a[0].uv, [0., 1.]);
        assert_ne!(a[0].position, [10., 10.]);
    }
    #[test]
    fn head_anchor_tracks_ffd_shift_without_lever_drift() {
        let binding = LayerSkin::rigid(0);
        let frames = SkeletonAnchorFrames {
            head: AnchorFrame {
                rest: [100., 100.],
                live: [140., 115.],
                roll: 0.0,
            },
            ..Default::default()
        };
        // Rest bone (angle=0, head==rest_head) must add zero displacement even under large FFD shift.
        let rest_pose = [BoneTransform {
            rest_head: [100., 100.],
            head: [100., 100.],
            tail: [100., 150.],
            angle: 0.0,
        }];
        let mut v_rest = [Live2DVertex {
            position: [140., 165.],
            uv: [0.5, 0.5],
        }];
        let m_rest = matrices(&rest_pose, &[BoneAnchor::Head], &frames);
        skin(&compile(&binding, &[0.5, 0.5]), &m_rest, &mut v_rest);
        assert!((v_rest[0].position[0] - 140.).abs() < 1e-4);
        assert!((v_rest[0].position[1] - 165.).abs() < 1e-4);

        // 90-degree rotation around live head pivot [140, 115] maps [140, 165] -> [90, 115].
        let rot_pose = [BoneTransform {
            rest_head: [100., 100.],
            head: [100., 100.],
            tail: [50., 100.],
            angle: std::f32::consts::FRAC_PI_2,
        }];
        let mut v_rot = [Live2DVertex {
            position: [140., 165.],
            uv: [0.5, 0.5],
        }];
        let m_rot = matrices(&rot_pose, &[BoneAnchor::Head], &frames);
        skin(&compile(&binding, &[0.5, 0.5]), &m_rot, &mut v_rot);
        assert!((v_rot[0].position[0] - 90.).abs() < 1e-3);
        assert!((v_rot[0].position[1] - 115.).abs() < 1e-3);
    }
    #[test]
    fn interpolated_mesh_weights_are_limited_to_four_and_preserve_total() {
        let mut b = LayerSkin::rigid(0);
        for (n, i) in [0, 1, PAINT_GRID, PAINT_GRID + 1].into_iter().enumerate() {
            for (j, w) in b.points[i].iter_mut().enumerate() {
                *w = Influence {
                    bone: n * 4 + j,
                    weight: 0.125,
                };
            }
        }
        let w = weights_at(&b, [0.5 / (PAINT_GRID - 1) as f32; 2]);
        assert_eq!(w.weights.iter().filter(|w| **w > 0.0).count(), 4);
        assert!((w.weights.iter().sum::<f32>() - 0.5).abs() < 1e-5);
    }
}
