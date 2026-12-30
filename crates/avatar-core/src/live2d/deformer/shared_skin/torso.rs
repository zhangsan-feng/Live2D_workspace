//! Torso/hip skeleton skinning helpers: FFD double-sway suppression, exact body-space
//! anchor conjugation for head/neck bones, and planted-feet lower-body shear.
use super::{AnchorFrame, Live2DVertex};
use crate::live2d::{
    math::smoothstep01,
    params::Live2DParams,
    skeleton2d::{BoneAnchor, BoneTransform, Point, SkeletonRig, add, rotate, sub},
};

/// Zeroes body-angle FFD inputs when the shared 2D skeleton actively drives hip/waist
/// sway so legacy `eval_body_point` does not double-sway atop the driven torso bones.
pub(crate) fn suppress_body_angle_params(params: &Live2DParams) -> Live2DParams {
    let mut out = params.clone();
    for id in ["ParamBodyAngleX", "ParamBodyAngleY", "ParamBodyAngleZ"] {
        out.set(id, 0.0);
    }
    out
}

/// For each bone whose effective anchor is `Head` or `Neck`, returns the highest
/// ancestor bone sharing that same anchor (e.g. `头部` for head & all hair/earring
/// descendants), enabling exact conjugation of parent trunk motion into body space.
pub(super) fn anchor_root_bones(rig: &SkeletonRig, anchors: &[BoneAnchor]) -> Vec<Option<usize>> {
    (0..rig.bones.len())
        .map(|i| {
            let anchor = anchors.get(i).copied().unwrap_or(BoneAnchor::None);
            if !matches!(anchor, BoneAnchor::Head | BoneAnchor::Neck) {
                return None;
            }
            let mut cur = i;
            for _ in 0..rig.bones.len() {
                let Some(parent) = rig.bones[cur].parent else {
                    break;
                };
                if anchors.get(parent).copied() == Some(anchor) {
                    cur = parent;
                } else {
                    break;
                }
            }
            Some(cur)
        })
        .collect()
}

/// Maps a bone's posed `head` into the live FFD frame without rotating parent trunk
/// translations by the head's own local roll (`ParamAngleZ`).
#[inline]
pub(super) fn resolve_live_head(
    b: BoneTransform,
    pose: &[BoneTransform],
    anchor: BoneAnchor,
    anchor_root: Option<usize>,
    frame: AnchorFrame,
    body_frame: AnchorFrame,
) -> Point {
    if matches!(anchor, BoneAnchor::Head | BoneAnchor::Neck)
        && let Some(a) = anchor_root
        && let Some(&ab) = pose.get(a)
    {
        let trunk_shift = rotate(sub(ab.head, ab.rest_head), body_frame.roll);
        let anchor_live = add(frame.transform(ab.rest_head), trunk_shift);
        return add(anchor_live, rotate(sub(b.head, ab.head), frame.roll));
    }
    frame.transform(b.head)
}

/// Returns true when any leg bone (`左/右大腿`, `小腿`, `脚`) is actively posed by FK rotation or IK,
/// so lower-body meshes switch from planted-feet hip shear to full leg-bone LBS skinning.
pub(super) fn leg_bones_active(rig: &SkeletonRig) -> bool {
    let any_fk = rig.bones.iter().any(|b| {
        crate::live2d::skeleton2d::is_leg_bone_name(&b.name) && b.rotation.abs() > 1e-4
    });
    if any_fk {
        return true;
    }
    rig.ik.iter().any(|ik| {
        rig.bones
            .get(ik.effector)
            .is_some_and(|b| crate::live2d::skeleton2d::is_leg_bone_name(&b.name))
    })
}

/// Applies hip/pelvis bone displacement smoothly to lower-body meshes (`leg_*`,
/// `boot_*`, `shoe_*`): follows the hip bone 100% at/above `hip_y` while keeping
/// the soles planted at `foot_y` so feet never skate or kick sideways off the floor.
pub(super) fn skin_lower_body_planted(
    root_matrix: [f32; 6],
    hip_y: f32,
    foot_y: f32,
    rest_positions: &[f32],
    vertices: &mut [Live2DVertex],
) {
    let [xx, xy, yx, yy, tx, ty] = root_matrix;
    let floor_y = foot_y.max(hip_y + 120.0);
    for (vertex, rest) in vertices.iter_mut().zip(rest_positions.chunks_exact(2)) {
        let rest_y = rest[1];
        let w = 1.0 - smoothstep01(hip_y, floor_y, rest_y);
        if w <= 0.0 {
            continue;
        }
        let [x, y] = vertex.position;
        let sample_y = y.min(hip_y);
        let dx = xx * x + xy * sample_y + tx;
        let dy = yx * x + yy * sample_y + ty;
        vertex.position = [x + dx * w, y + dy * w];
    }
}
