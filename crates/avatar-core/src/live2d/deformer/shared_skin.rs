//! Shared-tree LBS applied to the existing evaluated 2D frame on the render thread.
use super::{Live2DFrameOutput, Live2DVertex, kinematics::FrameKinematics};
use crate::live2d::{
    math::BodyShift,
    params::Live2DParams,
    skeleton2d::{
        BoneAnchor, BoneTransform, Influence, LayerSkin, MAX_TREE_BONES, Point, SkeletonPose,
        SkeletonRig, length, sub,
    },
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
#[derive(Debug, Clone, Default)]
pub(super) struct SkeletonAnchorFrames {
    pub head: AnchorFrame,
    pub neck: AnchorFrame,
    pub body: AnchorFrame,
    pub arms: Vec<AnchorFrame>,
    pub body_shift: BodyShift,
}

impl SkeletonAnchorFrames {
    pub fn update(
        &mut self,
        kin: &FrameKinematics,
        rig: &SkeletonRig,
        arm_roots: &[Option<usize>],
    ) {
        let body_rest = [
            kin.body_pivot_x,
            kin.neck_base_y + (kin.body_pivot_y - kin.neck_base_y) * 0.35,
        ];
        let body_live = kin.eval_body_point(body_rest[0], body_rest[1], 1.0, true);
        let uw = ((kin.body_pivot_y - body_rest[1]) / kin.upper_span).clamp(0.0, 1.05);
        let body_roll = kin.bz_rad * 0.52 * (0.32 + 0.68 * uw).min(1.0);
        self.head = AnchorFrame {
            rest: [kin.head_base_x, kin.head_base_y],
            live: [kin.live_head_x, kin.live_head_y],
            roll: kin.head_own_roll + kin.body_roll_at_head,
        };
        self.neck = AnchorFrame {
            rest: [kin.neck_base_x, kin.neck_base_y],
            live: [kin.live_neck_x, kin.live_neck_y],
            roll: kin.neck_roll + kin.live_body_roll_at_neck,
        };
        self.body = AnchorFrame {
            rest: body_rest,
            live: body_live,
            roll: body_roll,
        };
        self.body_shift = kin.body_shift;
        self.arms.resize(rig.bones.len(), AnchorFrame::default());
        for (i, bone) in rig.bones.iter().enumerate() {
            if arm_roots.get(i).copied().flatten() != Some(i) {
                continue;
            }
            let rest = bone.head;
            let upper = ((kin.body_pivot_y - rest[1]) / kin.upper_span).clamp(0.0, 1.0);
            self.arms[i] = AnchorFrame {
                rest,
                live: kin.eval_body_point(rest[0], rest[1], 1.0, true),
                roll: kin.bz_rad * 0.52 * (0.32 + 0.68 * upper),
            };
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
    pub bone_arm_roots: Vec<Option<usize>>,
    pub part_arm_roots: Vec<Option<usize>>,
    pub part_suppresses_physics3: Vec<bool>,
    pub part_uses_authored_cloth: Vec<bool>,
    pub any_authored_cloth: bool,
    pub part_suppresses_arm_ffd: Vec<bool>,
    pub any_suppressed: bool,
}

/// Resolve the shoulder owning an arm branch. All descendants (including sleeve
/// physics and hand variants) must use this same rigid coordinate frame.
pub(super) fn arm_root(rig: &SkeletonRig, mut id: usize) -> Option<usize> {
    for _ in 0..rig.bones.len() {
        let bone = rig.bones.get(id)?;
        if bone
            .driver
            .as_ref()
            .is_some_and(|d| matches!(d.param.as_str(), "ParamArmL" | "ParamArmR"))
        {
            return Some(id);
        }
        id = bone.parent?;
    }
    None
}

/// Only fully weighted, single-arm layers can bypass the legacy arm FFD. Mixed
/// or partial weights still retain their authored underlying deformation.
pub(super) fn single_arm_root(binding: &LayerSkin, roots: &[Option<usize>]) -> Option<usize> {
    let mut root = None;
    for point in &binding.points {
        let mut total = 0.0;
        for inf in point.iter().filter(|w| w.weight > 1e-5) {
            let id = roots.get(inf.bone).copied().flatten()?;
            if root.is_some_and(|r| r != id) {
                return None;
            }
            root = Some(id);
            total += inf.weight;
        }
        if (total - 1.0f32).abs() > 1e-3 {
            return None;
        }
    }
    root
}

pub(super) fn skin_uses_dynamic_bone(binding: &LayerSkin, rig: &SkeletonRig) -> bool {
    binding.points.iter().any(|pt| {
        pt.iter()
            .any(|inf| inf.weight > 1e-4 && rig.bones.get(inf.bone).is_some_and(|b| b.dynamic))
    })
}

/// Returns true when any bone influencing `binding` (or one of its ancestors) is
/// driven by `ParamArmL` or `ParamArmR`, so FFD skips whole-arm rotation to avoid
/// double-rotating with the articulated 2D skeleton.
pub(super) fn skin_driven_by_arm_param(binding: &LayerSkin, rig: &SkeletonRig) -> bool {
    binding.points.iter().any(|pt| {
        pt.iter().any(|inf| {
            inf.weight > 1e-4
                && (rig.bone_or_ancestor_driven_by(inf.bone, "ParamArmL")
                    || rig.bone_or_ancestor_driven_by(inf.bone, "ParamArmR"))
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
    arm_roots: &[Option<usize>],
    frames: &SkeletonAnchorFrames,
) -> Vec<[f32; 6]> {
    pose.iter()
        .enumerate()
        .map(|(i, b)| {
            let anchor = bone_anchors.get(i).copied().unwrap_or(BoneAnchor::None);
            let frame = arm_roots
                .get(i)
                .copied()
                .flatten()
                .and_then(|root| frames.arms.get(root).copied())
                .unwrap_or_else(|| frames.frame_for(anchor));
            let rest_head = frame.transform(b.rest_head);
            let head = frame.transform(b.head);
            if b.projection.is_some() {
                // Conjugate the limb's nonuniform projection by the common
                // shoulder frame, so the wrist and sleeve still meet exactly.
                use crate::live2d::skeleton2d::rotate;
                let x = rotate(
                    b.transform_vector(rotate([1.0, 0.0], -frame.roll)),
                    frame.roll,
                );
                let y = rotate(
                    b.transform_vector(rotate([0.0, 1.0], -frame.roll)),
                    frame.roll,
                );
                [
                    x[0] - 1.0,
                    y[0],
                    x[1],
                    y[1] - 1.0,
                    head[0] - x[0] * rest_head[0] - y[0] * rest_head[1],
                    head[1] - x[1] * rest_head[0] - y[1] * rest_head[1],
                ]
            } else {
                // Preserve the existing rigid transform for hair, skirt, and
                // every other non-projected bone.
                let (s, c) = b.angle.sin_cos();
                [
                    c - 1.0,
                    -s,
                    s,
                    c - 1.0,
                    head[0] - c * rest_head[0] + s * rest_head[1],
                    head[1] - s * rest_head[0] - c * rest_head[1],
                ]
            }
        })
        .collect()
}

pub(super) fn skin(
    weights: &[VertexWeights],
    matrices: &[[f32; 6]],
    vertices: &mut [Live2DVertex],
) {
    for (vertex, weights) in vertices.iter_mut().zip(weights) {
        let [x, y] = vertex.position;
        let [mut dx, mut dy] = [0.0, 0.0];
        for (&id, &w) in weights.indices.iter().zip(&weights.weights) {
            if w <= 0.0 {
                continue;
            }
            let Some(&[xx, xy, yx, yy, tx, ty]) = matrices.get(id as usize) else {
                continue;
            };
            dx += w * (xx * x + xy * y + tx);
            dy += w * (yx * x + yy * y + ty);
        }
        vertex.position = [x + dx, y + dy];
    }
}

impl super::Live2DDeformState {
    /// Compiles and caches shared-skeleton vertex weights, effective FFD anchors,
    /// and per-part Physics3 double-swing suppression flags when the rig revision changes.
    pub fn sync_shared_skeleton(&mut self, rig: &Arc<SkeletonRig>) {
        let cache = &mut self.shared_skin_cache;
        if std::sync::Arc::ptr_eq(&cache.rig, rig) {
            return;
        }
        cache.parts.resize_with(self.parts.len(), || None);
        cache
            .part_suppresses_physics3
            .resize(self.parts.len(), false);
        cache
            .part_suppresses_arm_ffd
            .resize(self.parts.len(), false);
        cache.bone_arm_roots = (0..rig.bones.len()).map(|i| arm_root(rig, i)).collect();
        cache.part_arm_roots.resize(self.parts.len(), None);
        cache
            .part_uses_authored_cloth
            .resize(self.parts.len(), false);
        cache.any_authored_cloth = false;
        let has_cloth_physics = self.manifest.physics.as_ref().is_some_and(|chains| {
            chains.iter().any(|chain| {
                chain
                    .outputs
                    .iter()
                    .any(|out| matches!(out.param.as_str(), "ParamSkirtSway" | "ParamSkirtSway2"))
            })
        });
        let mut any_suppressed = false;
        for (i, part) in self.parts.iter().enumerate() {
            let binding = rig.layers.get(&part.meta.id);
            if binding != cache.rig.layers.get(&part.meta.id) {
                cache.parts[i] = binding.map(|b| compile(b, &part.uvs));
            }
            let overlapping = rig.suppress_overlapping_physics3
                && binding.is_some_and(|b| skin_uses_dynamic_bone(b, rig));
            // A model with a dedicated skirt Physics3 chain owns the skirt's
            // deformation. Keep its authored FK/IK but do not stack a generic
            // spring on top or zero the model's skirt parameters.
            let authored_cloth = overlapping
                && has_cloth_physics
                && matches!(
                    part.role,
                    super::PartRole::SkirtPleated | super::PartRole::ClothSway
                );
            cache.part_uses_authored_cloth[i] = authored_cloth;
            cache.any_authored_cloth |= authored_cloth;
            let suppress = overlapping && !authored_cloth;
            cache.part_suppresses_physics3[i] = suppress;
            cache.part_suppresses_arm_ffd[i] =
                binding.is_some_and(|b| skin_driven_by_arm_param(b, rig));
            cache.part_arm_roots[i] = if matches!(
                part.role,
                super::PartRole::ArmLimb | super::PartRole::PropHand
            ) {
                binding.and_then(|b| single_arm_root(b, &cache.bone_arm_roots))
            } else {
                None
            };
            any_suppressed |= suppress;
        }
        cache.bone_anchors = (0..rig.bones.len())
            .map(|i| rig.effective_anchor(i))
            .collect();
        cache.any_suppressed = any_suppressed;
        cache.rig = rig.clone();
    }

    pub fn apply_shared_skeleton(
        &mut self,
        rig: &Arc<SkeletonRig>,
        pose: &SkeletonPose,
        out: &mut Live2DFrameOutput,
    ) {
        self.apply_shared_skeleton_with_authored(rig, pose, pose, out);
    }

    /// Author-provided cloth Physics3 takes priority over overlapping runtime
    /// springs, without discarding the authored skeleton edits.
    pub fn apply_shared_skeleton_with_authored(
        &mut self,
        rig: &Arc<SkeletonRig>,
        pose: &SkeletonPose,
        authored: &SkeletonPose,
        out: &mut Live2DFrameOutput,
    ) {
        self.sync_shared_skeleton(rig);
        let cache = &self.shared_skin_cache;
        let valid_pose = !rig.layers.is_empty() && pose.len() == rig.bones.len();
        let transforms = if valid_pose {
            matrices(
                pose,
                &cache.bone_anchors,
                &cache.bone_arm_roots,
                &self.last_anchor_frames,
            )
        } else {
            Vec::new()
        };
        let authored_transforms = if cache.any_authored_cloth && authored.len() == rig.bones.len() {
            matrices(
                authored,
                &cache.bone_anchors,
                &cache.bone_arm_roots,
                &self.last_anchor_frames,
            )
        } else {
            Vec::new()
        };
        let has_pose = transforms.iter().flatten().any(|v| v.abs() >= 1e-7);
        let has_authored = authored_transforms
            .iter()
            .flatten()
            .any(|v| v.abs() >= 1e-7);
        let body_shift = self.last_anchor_frames.body_shift;
        if valid_pose {
            // Mark a projected arm group as front-facing when any segment
            // enters foreground depth. Preserve all authored intra-group order.
            let mut front_roots = [false; MAX_TREE_BONES];
            for (i, bone) in pose.iter().enumerate() {
                if let (Some(root), Some(p)) = (cache.bone_arm_roots[i], bone.projection) {
                    let size = length(sub(rig.bones[root].tail, rig.bones[root].head));
                    front_roots[root] |= p.depth > size * 0.05;
                }
            }
            let front = |part: usize| {
                cache
                    .part_arm_roots
                    .get(part)
                    .copied()
                    .flatten()
                    .is_some_and(|root| front_roots[root])
            };
            if out.draw_items.iter().any(|d| front(d.part_index)) {
                out.draw_items.sort_by_key(|d| front(d.part_index));
            }
        }
        if !has_pose && !has_authored && !body_shift.active {
            return;
        }
        for (i, (part, weights)) in self.parts.iter().zip(&cache.parts).enumerate() {
            let start = part.base_vertex_offset as usize;
            let end = start + part.base_positions.len() / 2;
            let vertices = &mut out.vertices[start..end];
            if let Some(weights) = weights {
                if cache.part_uses_authored_cloth[i] && !authored_transforms.is_empty() {
                    if has_authored {
                        skin(weights, &authored_transforms, vertices);
                    }
                } else if has_pose {
                    skin(weights, &transforms, vertices);
                }
            }
            // Project the already posed arm, not its rest vertices. The common
            // wrist/forearm joint stays coincident even with a body lean or zoom.
            if body_shift.active && cache.part_arm_roots[i].is_some() {
                for vertex in vertices {
                    vertex.position = body_shift
                        .project(vertex.position[0], vertex.position[1], 1.0)
                        .0;
                }
            }
        }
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
            projection: None,
        }];
        let mut a = [Live2DVertex {
            position: [10., 10.],
            uv: [0., 1.],
        }];
        let mut b = [Live2DVertex {
            position: [10., 10.],
            uv: [1., 0.],
        }];
        let matrices = matrices(
            &pose,
            &[BoneAnchor::None],
            &[],
            &SkeletonAnchorFrames::default(),
        );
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
            projection: None,
        }];
        let mut v_rest = [Live2DVertex {
            position: [140., 165.],
            uv: [0.5, 0.5],
        }];
        let m_rest = matrices(&rest_pose, &[BoneAnchor::Head], &[], &frames);
        skin(&compile(&binding, &[0.5, 0.5]), &m_rest, &mut v_rest);
        assert!((v_rest[0].position[0] - 140.).abs() < 1e-4);
        assert!((v_rest[0].position[1] - 165.).abs() < 1e-4);

        // 90-degree rotation around live head pivot [140, 115] maps [140, 165] -> [90, 115].
        let rot_pose = [BoneTransform {
            rest_head: [100., 100.],
            head: [100., 100.],
            tail: [50., 100.],
            angle: std::f32::consts::FRAC_PI_2,
            projection: None,
        }];
        let mut v_rot = [Live2DVertex {
            position: [140., 165.],
            uv: [0.5, 0.5],
        }];
        let m_rot = matrices(&rot_pose, &[BoneAnchor::Head], &[], &frames);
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
