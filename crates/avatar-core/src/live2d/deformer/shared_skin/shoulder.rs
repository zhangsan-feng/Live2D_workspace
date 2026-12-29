//! Blend the upper-arm cap into the torso so sagittal projection does not tear
//! the shoulder seam. Elbow, wrist and all distal layers retain full skinning.
use super::{AnchorFrame, Live2DVertex};
use crate::live2d::{
    math::smoothstep01,
    skeleton2d::{BoneTransform, LayerSkin, Point, SkeletonRig, dot, length, mul, sub},
};

#[derive(Debug, Clone, Copy)]
pub(in crate::live2d::deformer) struct ShoulderAttachment {
    head: Point,
    axis: Point,
    transition: f32,
}

impl ShoulderAttachment {
    pub(super) fn new(rig: &SkeletonRig, root: usize, positions: &[f32]) -> Option<Self> {
        let bone = &rig.bones[root];
        let delta = sub(bone.tail, bone.head);
        let len = length(delta);
        if len < 1.0 {
            return None;
        }
        let attachment = Self {
            head: bone.head,
            axis: mul(delta, 1.0 / len),
            transition: len * 0.22,
        };
        positions
            .chunks_exact(2)
            .any(|p| attachment.motion_weight([p[0], p[1]]) < 0.999)
            .then_some(attachment)
    }

    pub(in crate::live2d::deformer) fn motion_weight(self, p: Point) -> f32 {
        smoothstep01(0.0, self.transition, dot(sub(p, self.head), self.axis))
    }
}

/// Custom, partially painted weights are not replaced by automatic cap blending.
pub(super) fn rigid_to_root(binding: &LayerSkin, root: usize) -> bool {
    binding.points.iter().all(|p| {
        p.iter()
            .filter(|inf| inf.weight > 1e-5)
            .all(|inf| inf.bone == root)
            && (p
                .iter()
                .filter(|inf| inf.bone == root)
                .map(|inf| inf.weight)
                .sum::<f32>()
                - 1.0)
                .abs()
                < 1e-3
    })
}

/// Parent motion about the live shoulder; no relative upper-arm rotation or
/// foreshortening is applied to the pinned cap.
pub(super) fn parent_matrix(
    pose: &[BoneTransform],
    rig: &SkeletonRig,
    root: usize,
    frame: AnchorFrame,
) -> [f32; 6] {
    let bone = pose[root];
    let angle = rig.bones[root].parent.map_or(0.0, |p| pose[p].angle);
    super::rigid_matrix(
        frame.transform(bone.rest_head),
        frame.transform(bone.head),
        angle,
    )
}

pub(super) fn skin_shoulder(
    attachment: ShoulderAttachment,
    rest_positions: &[f32],
    pinned: [f32; 6],
    arm: [f32; 6],
    vertices: &mut [Live2DVertex],
) {
    for (vertex, rest) in vertices.iter_mut().zip(rest_positions.chunks_exact(2)) {
        let weight = attachment.motion_weight([rest[0], rest[1]]);
        let [x, y] = vertex.position;
        let displacement =
            |[xx, xy, yx, yy, tx, ty]: [f32; 6]| [xx * x + xy * y + tx, yx * x + yy * y + ty];
        let a = displacement(pinned);
        let b = displacement(arm);
        vertex.position = [
            x + a[0] + (b[0] - a[0]) * weight,
            y + a[1] + (b[1] - a[1]) * weight,
        ];
    }
}
