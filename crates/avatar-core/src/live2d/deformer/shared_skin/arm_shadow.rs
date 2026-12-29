use super::{ArmSegmentKind, Live2DFrameOutput, SkeletonPose};
use crate::live2d::deformer::Live2DDeformState;

impl Live2DDeformState {
    pub(in crate::live2d::deformer) fn update_arm_shadow(
        &self,
        pose: &SkeletonPose,
        out: &mut Live2DFrameOutput,
    ) {
        out.arm_shadow = Default::default();
        // Populate dynamic 2.5D forearm-over-upper-arm depth shadows when forearms lift forward.
        let cache = &self.shared_skin_cache;
        let mut active_shadow_roots = [None::<usize>; 2];
        for side_idx in 0..2 {
            let Some((_, root)) = cache.bone_hand_sides[side_idx] else {
                continue;
            };
            let Some(lower) = cache.bone_arm_forearms.get(root).copied().flatten() else {
                continue;
            };
            let upper_z = pose
                .get(root)
                .and_then(|b| b.projection)
                .map_or(0.0, |p| p.depth);
            let lower_z = pose
                .get(lower)
                .and_then(|b| b.projection)
                .map_or(0.0, |p| p.depth);
            let dz = (lower_z - upper_z).max(0.0);
            let t = ((dz - 14.0) / 75.0).clamp(0.0, 1.0);
            let t = t * t * (3.0 - 2.0 * t);
            if t > 0.02 {
                let side_sign = if side_idx == 0 { 1.0f32 } else { -1.0f32 };
                out.arm_shadow.alpha[side_idx] = 0.22 * t;
                out.arm_shadow.offset[side_idx] = [side_sign * (3.0 + 5.0 * t), 5.0 + 7.0 * t];
                active_shadow_roots[side_idx] = Some(root);
            }
        }
        if active_shadow_roots.iter().any(Option::is_some) {
            for d in &mut out.draw_items {
                let Some(seg) = cache.part_arm_segment.get(d.part_index).copied() else {
                    continue;
                };
                match seg {
                    ArmSegmentKind::Upper { root, .. } => {
                        if active_shadow_roots[0] == Some(root) {
                            d.arm_shadow_role = 1;
                        } else if active_shadow_roots[1] == Some(root) {
                            d.arm_shadow_role = 2;
                        }
                    }
                    ArmSegmentKind::Forearm { root, .. } => {
                        if active_shadow_roots[0] == Some(root) {
                            d.arm_shadow_role = 3;
                        } else if active_shadow_roots[1] == Some(root) {
                            d.arm_shadow_role = 4;
                        }
                    }
                    ArmSegmentKind::None => {}
                }
            }
        }
    }
}
