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

mod arm_shadow;
mod elbow_bend;
mod hand3d_attach;
mod physics_ownership;
mod shoulder;
pub(super) mod torso;
pub(super) use shoulder::ShoulderAttachment;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(super) enum ArmSegmentKind {
    #[default]
    None,
    Upper { root: usize, lower: usize },
    Forearm { root: usize, lower: usize },
}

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
    pub bone_anchor_roots: Vec<Option<usize>>,
    pub bone_arm_roots: Vec<Option<usize>>,
    pub bone_arm_forearms: Vec<Option<usize>>,
    /// `(hand_bone_idx, arm_root_idx)` for `[Right, Left]` when articulated hands exist.
    pub bone_hand_sides: [Option<(usize, usize)>; 2],
    pub rig_drives_body: bool,
    pub body_root_bone: Option<usize>,
    pub lower_body_foot_y: f32,
    pub part_arm_roots: Vec<Option<usize>>,
    pub part_upper_only: Vec<bool>,
    pub part_arm_segment: Vec<ArmSegmentKind>,
    pub part_shoulder_attachments: Vec<Option<ShoulderAttachment>>,
    pub part_suppresses_physics3: Vec<bool>,
    pub part_uses_authored_physics: Vec<bool>,
    pub any_authored_physics: bool,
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

#[cfg(test)]
pub(super) fn matrices(
    pose: &[BoneTransform],
    bone_anchors: &[BoneAnchor],
    arm_roots: &[Option<usize>],
    frames: &SkeletonAnchorFrames,
) -> Vec<[f32; 6]> {
    matrices_with_roots(pose, bone_anchors, &[], arm_roots, frames)
}

/// Affine displacement matrices, once per bone per frame (never sin/cos per vertex).
/// When a bone follows a live FFD anchor (`Head`/`Neck`/`Body`), its rest & posed pivots
/// are mapped into the anchor's live frame so rotations never drift during head turn or breath.
pub(super) fn matrices_with_roots(
    pose: &[BoneTransform],
    bone_anchors: &[BoneAnchor],
    bone_anchor_roots: &[Option<usize>],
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
            let anchor_root = bone_anchor_roots.get(i).copied().flatten();
            let head = torso::resolve_live_head(
                *b,
                pose,
                anchor,
                anchor_root,
                frame,
                frames.body,
            );
            if b.projection.is_some() || !b.is_unit_scale() {
                // Conjugate the limb's nonuniform projection or axial squash/stretch
                // by the live anchor frame so joints and child chains meet exactly.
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
                // Preserve the existing rigid transform fast path.
                rigid_matrix(rest_head, head, b.angle)
            }
        })
        .collect()
}

fn rigid_matrix(rest_head: Point, head: Point, angle: f32) -> [f32; 6] {
    let (s, c) = angle.sin_cos();
    [c - 1.0, -s, s, c - 1.0,
     head[0] - c * rest_head[0] + s * rest_head[1],
     head[1] - s * rest_head[0] - c * rest_head[1]]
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
        cache.bone_hand_sides = [None, None];
        for (i, b) in rig.bones.iter().enumerate() {
            let Some(root) = cache.bone_arm_roots[i] else {
                continue;
            };
            if let Some(d) = &b.driver {
                if d.param == "ParamWristR" {
                    cache.bone_hand_sides[0] = Some((i, root));
                } else if d.param == "ParamWristL" {
                    cache.bone_hand_sides[1] = Some((i, root));
                }
            }
        }
        cache.bone_arm_forearms = (0..rig.bones.len())
            .map(|root| {
                if cache.bone_arm_roots[root] != Some(root) {
                    return None;
                }
                rig.bones.iter().position(|b| {
                    b.parent == Some(root)
                        && b.driver.as_ref().is_some_and(|d| {
                            matches!(d.param.as_str(), "ParamElbowL" | "ParamElbowR")
                        })
                })
            })
            .collect();
        cache.part_arm_roots.resize(self.parts.len(), None);
        cache
            .part_uses_authored_physics
            .resize(self.parts.len(), false);
        cache.any_authored_physics = false;
        cache.part_upper_only.resize(self.parts.len(), false);
        cache.part_arm_segment.resize(self.parts.len(), ArmSegmentKind::None);
        cache.part_shoulder_attachments.resize(self.parts.len(), None);
        let mut any_suppressed = false;
        for (i, part) in self.parts.iter().enumerate() {
            let binding = rig.layers.get(&part.meta.id);
            if binding != cache.rig.layers.get(&part.meta.id) {
                cache.parts[i] = binding.map(|b| compile(b, &part.uvs));
            }
            let overlapping = rig.suppress_overlapping_physics3
                && binding.is_some_and(|b| skin_uses_dynamic_bone(b, rig));
            // Authored Physics3 owns the model's original hair, head accessories
            // and skirt when present. Keep authored FK/IK, but don't let generic
            // collisions or springs displace those carefully painted layers.
            let authored_physics = overlapping && physics_ownership::owns_secondary_motion(
                self.manifest.physics.as_deref(), part.role,
            );
            cache.part_uses_authored_physics[i] = authored_physics;
            cache.any_authored_physics |= authored_physics;
            let suppress = overlapping && !authored_physics;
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
            cache.part_upper_only[i] = cache.part_arm_roots[i].is_some_and(|root| {
                binding.is_some_and(|b| shoulder::rigid_to_root(b, root))
            });
            cache.part_arm_segment[i] = cache.part_arm_roots[i]
                .and_then(|root| {
                    let lower = cache.bone_arm_forearms.get(root).copied().flatten()?;
                    let is_accessory =
                        part.meta.id.contains("_cuff") || part.meta.id.contains("_charm");
                    if is_accessory {
                        return None;
                    }
                    if cache.part_upper_only[i] {
                        Some(ArmSegmentKind::Upper { root, lower })
                    } else if binding.is_some_and(|b| shoulder::rigid_to_root(b, lower)) {
                        Some(ArmSegmentKind::Forearm { root, lower })
                    } else {
                        None
                    }
                })
                .unwrap_or(ArmSegmentKind::None);
            cache.part_shoulder_attachments[i] = cache.part_arm_roots[i]
                .filter(|_| cache.part_upper_only[i])
                .and_then(|root| ShoulderAttachment::new(rig, root, &part.base_positions));
            any_suppressed |= suppress;
        }
        cache.bone_anchors = (0..rig.bones.len())
            .map(|i| rig.effective_anchor(i))
            .collect();
        cache.bone_anchor_roots = torso::anchor_root_bones(rig, &cache.bone_anchors);
        cache.rig_drives_body = crate::live2d::skeleton2d::rig_drives_body(rig);
        cache.body_root_bone = crate::live2d::skeleton2d::find_body_root(rig);
        cache.lower_body_foot_y = self
            .parts
            .iter()
            .filter(|p| p.role == super::PartRole::LowerBody)
            .map(|p| p.meta.bounds.y + p.meta.bounds.h)
            .fold(0.0f32, f32::max);
        cache.any_suppressed = any_suppressed;
        cache.rig = rig.clone();
        self.hands.sync_skin(rig, &self.parts);
    }

    pub fn apply_shared_skeleton(
        &mut self,
        rig: &Arc<SkeletonRig>,
        pose: &SkeletonPose,
        out: &mut Live2DFrameOutput,
    ) {
        self.apply_shared_skeleton_with_authored(rig, pose, pose, out);
    }

    /// Author-provided secondary-motion Physics3 takes priority over overlapping runtime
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
            matrices_with_roots(
                pose,
                &cache.bone_anchors,
                &cache.bone_anchor_roots,
                &cache.bone_arm_roots,
                &self.last_anchor_frames,
            )
        } else {
            Vec::new()
        };
        let authored_transforms = if cache.any_authored_physics && authored.len() == rig.bones.len() {
            matrices_with_roots(
                authored,
                &cache.bone_anchors,
                &cache.bone_anchor_roots,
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
            // Don't move the whole shoulder group in front of the torso and
            // shoulder decorations just because an elbow bends during idle.
            // Only genuinely forward segments get foreground ordering, with
            // attached shoulder caps retaining the authored layer order.
            let mut front_roots = [false; MAX_TREE_BONES];
            let mut front_upper = [false; MAX_TREE_BONES];
            for (i, bone) in pose.iter().enumerate() {
                if let (Some(root), Some(p)) = (cache.bone_arm_roots[i], bone.projection) {
                    let size = length(sub(rig.bones[root].tail, rig.bones[root].head));
                    if i == root {
                        front_upper[root] = p.depth > size * 0.18;
                    } else {
                        front_roots[root] |= p.depth > size * 0.45;
                    }
                }
            }
            let front = |part: usize| {
                cache.part_arm_roots[part].is_some_and(|root| {
                    if cache.part_shoulder_attachments[part].is_some() {
                        false
                    } else if cache.part_upper_only[part] {
                        front_upper[root]
                    } else {
                        front_roots[root] || front_upper[root]
                    }
                })
            };
            if out.draw_items.iter().any(|d| front(d.part_index)) {
                out.draw_items.sort_by_key(|d| front(d.part_index));
            }
        }
        if !has_pose && !has_authored && !body_shift.active {
            if valid_pose {
                self.finish_hands(rig, pose, out);
            }
            return;
        }
        // Precompute smooth cubic-arc ElbowBend curves and non-uniform foreshortening
        // profiles once per arm root (at most 2 arms), never per vertex.
        let mut elbow_curves = [None; MAX_TREE_BONES];
        let mut upper_folds = [None; MAX_TREE_BONES];
        let mut lower_folds = [None; MAX_TREE_BONES];
        if valid_pose && has_pose {
            for (root, &maybe_lower) in cache.bone_arm_forearms.iter().enumerate() {
                let Some(lower) = maybe_lower else {
                    continue;
                };
                let frame = self.last_anchor_frames.arms[root];
                elbow_curves[root] =
                    elbow_bend::compute_elbow_curve(rig, pose, root, lower, frame);
                upper_folds[root] =
                    elbow_bend::compute_fold_profile(rig, pose, root, true, frame);
                lower_folds[root] =
                    elbow_bend::compute_fold_profile(rig, pose, lower, false, frame);
            }
        }
        for (i, (part, weights)) in self.parts.iter().zip(&cache.parts).enumerate() {
            let start = part.base_vertex_offset as usize;
            let end = start + part.base_positions.len() / 2;
            let vertices = &mut out.vertices[start..end];
            if let Some(weights) = weights {
                if cache.part_uses_authored_physics[i] && !authored_transforms.is_empty() {
                    if has_authored {
                        skin(weights, &authored_transforms, vertices);
                    }
                } else if has_pose {
                    if cache.rig_drives_body
                        && part.role == super::PartRole::LowerBody
                        && !torso::leg_bones_active(rig)
                        && let Some(root) = cache.body_root_bone
                        && let Some(&root_mat) = transforms.get(root)
                    {
                        let hip_y = rig.bones[root].head[1];
                        torso::skin_lower_body_planted(
                            root_mat,
                            hip_y,
                            cache.lower_body_foot_y,
                            &part.base_positions,
                            vertices,
                        );
                    } else if let (Some(attachment), Some(root)) = (
                        cache.part_shoulder_attachments[i], cache.part_arm_roots[i],
                    ) {
                        let pinned = shoulder::parent_matrix(pose, rig, root, self.last_anchor_frames.arms[root]);
                        shoulder::skin_shoulder(attachment, &part.base_positions, pinned, transforms[root], vertices);
                    } else {
                        skin(weights, &transforms, vertices);
                    }
                    match cache.part_arm_segment[i] {
                        ArmSegmentKind::Upper { root, .. } => {
                            elbow_bend::refine_arm_vertices(
                                vertices,
                                true,
                                upper_folds[root].as_ref(),
                                elbow_curves[root].as_ref(),
                                cache.part_shoulder_attachments[i],
                                &part.base_positions,
                            );
                        }
                        ArmSegmentKind::Forearm { root, .. } => {
                            elbow_bend::refine_arm_vertices(
                                vertices,
                                false,
                                lower_folds[root].as_ref(),
                                elbow_curves[root].as_ref(),
                                None,
                                &part.base_positions,
                            );
                        }
                        ArmSegmentKind::None => {}
                    }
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
        if valid_pose {
            self.finish_hands(rig, pose, out);
        }
    }

}

#[cfg(test)]
mod tests;
