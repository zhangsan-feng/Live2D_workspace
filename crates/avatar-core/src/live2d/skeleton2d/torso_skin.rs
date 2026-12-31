//! Rebind the original two-bone torso field to the inserted waist joint.
use super::core::*;
use crate::live2d::{
    manifest::PartMeta,
    math::smoothstep01,
    roles::{PartRole, resolve_role},
};

pub(super) fn bind_waist_skin(
    rig: &mut SkeletonRig,
    parts: &[PartMeta],
    root: usize,
    waist: usize,
    chest: usize,
) {
    let hip_y = rig.bones[root].head[1];
    let waist_y = rig.bones[waist].head[1];
    let chest_y = rig.bones[chest].head[1];
    if !(chest_y < waist_y && waist_y < hip_y) {
        return;
    }
    for part in parts {
        let role = resolve_role(
            &part.id,
            &part.group,
            part.role.as_deref(),
            part.side.as_deref(),
            part.role_as.as_deref(),
        )
        .role;
        if !matches!(
            role,
            PartRole::BodyInner
                | PartRole::BodyGeneric
                | PartRole::JacketTorso
                | PartRole::Strap
                | PartRole::HipPouch
                | PartRole::FallbackBody
        ) {
            continue;
        }
        let Some(skin) = rig.layers.get_mut(&part.id) else {
            continue;
        };
        // Only upgrade a legacy complete root/chest blend, not independently
        // painted clothing, partial weights or rigid accessories.
        if !skin.points.iter().all(|pt| {
            pt.iter()
                .filter(|w| w.weight > 1e-5)
                .all(|w| w.bone == root || w.bone == chest)
                && (pt.iter().map(|w| w.weight).sum::<f32>() - 1.0).abs() < 1e-3
        }) || !skin
            .points
            .iter()
            .any(|pt| pt.iter().any(|w| w.bone == chest && w.weight > 1e-5))
        {
            continue;
        }
        for (i, pt) in skin.points.iter_mut().enumerate() {
            let y =
                part.bounds.y + part.bounds.h * (i / PAINT_GRID) as f32 / (PAINT_GRID - 1) as f32;
            let (a, b, t) = if y <= waist_y {
                (chest, waist, smoothstep01(chest_y, waist_y, y))
            } else {
                (waist, root, smoothstep01(waist_y, hip_y, y))
            };
            *pt = WeightPoint::default();
            pt[0] = Influence {
                bone: a,
                weight: 1.0 - t,
            };
            pt[1] = Influence { bone: b, weight: t };
        }
    }
    // Garment chains starting at the waist follow that joint, rather than
    // rotating around the lower pelvis. Hair and leg branches are unaffected.
    for bone in &mut rig.bones {
        if bone.parent == Some(root)
            && bone.dynamic
            && bone.head[1] < waist_y + (hip_y - waist_y) * 0.35
        {
            bone.parent = Some(waist);
        }
    }
}
