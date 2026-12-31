//! Independent cloth branches in the anatomical skeleton template.
//! Each branch binds the associated artwork, not the visible body bones.
use super::{core::*, spring::*, template_extra::apply_chain_springs, template_parts::*};
use crate::live2d::manifest::{PartMeta, RigManifest};

pub(super) fn is_skirt_lining(part: &PartMeta) -> bool {
    let id = part.id.to_ascii_lowercase();
    id.contains("underskirt")
        || id.contains("petticoat")
        || (id.contains("skirt") && (id.contains("lining") || id.contains("inner")))
}

/// Build an independent long inner skirt instead of attaching it to the
/// short outer skirt's hem. The wide hem has three cascading cloth chains;
/// the roots are narrower so all chains follow the waist without stretching.
pub(super) fn build_lining(
    b: &mut RigBuilder,
    manifest: &RigManifest,
    root: usize,
    head_h: f32,
    bone_r: f32,
) -> Option<Vec<usize>> {
    let bounds = union_bounds_matching(manifest, |p, _, _| is_skirt_lining(p))?;
    let segments = (bounds.h / head_h.max(1.0) * 0.7).ceil().clamp(2.0, 4.0) as usize;
    let wide = bounds.w > head_h;
    let branches: &[(&str, f32, f32)] = if wide {
        &[
            ("内裙左", 0.40, 0.19),
            ("内裙中", 0.50, 0.50),
            ("内裙右", 0.60, 0.81),
        ]
    } else {
        &[("内裙", 0.50, 0.50)]
    };
    // Leave capacity for fingers and the lower-limb template.
    if b.rig.bones.len() + branches.len() * segments > MAX_TREE_BONES.saturating_sub(36) {
        return None;
    }
    let mut all = Vec::new();
    for &(label, tx, bx) in branches {
        let start = [bounds.x + bounds.w * tx, bounds.y + bounds.h * 0.025];
        let end = [bounds.x + bounds.w * bx, bounds.y + bounds.h * 0.96];
        let ids = b.add_chain(label, Some(root), start, end, segments, 0.28, true, bone_r);
        apply_chain_springs(&mut b.rig, &ids, |t| BoneSpringParams::cloth(t, 7.0));
        all.extend(ids);
    }
    (!all.is_empty()).then_some(all)
}
