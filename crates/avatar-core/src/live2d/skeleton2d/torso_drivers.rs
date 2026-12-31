//! Automatic hip/pelvis (`根骨`) and waist/chest (`胸椎`) Live2D parameter drivers
//! for natural 2D skeleton body swaying and S-curve weight shift.
use super::{core::*, spring::BoneParamDriver};

pub const BODY_DRIVER_PARAMS: [&str; 3] = ["ParamBodyAngleX", "ParamBodyAngleY", "ParamBodyAngleZ"];

/// Returns whether a parameter id belongs to the body-angle driver family.
#[inline]
pub fn is_body_driver_param(param: &str) -> bool {
    BODY_DRIVER_PARAMS.contains(&param)
}

/// Returns `true` when any bone in `rig` actively drives torso/hip motion from
/// `ParamBodyAngleX/Y/Z`, so the deformer can avoid double-swaying in legacy FFD.
pub fn rig_drives_body(rig: &SkeletonRig) -> bool {
    let Some(root) = find_body_root(rig) else {
        return false;
    };
    // A limb can react to body parameters without owning the torso FFD.
    if rig.bones[root]
        .iter_drivers()
        .any(|d| is_body_driver_param(&d.param))
    {
        return true;
    }
    let mut cur = rig
        .bones
        .iter()
        .position(|b| b.anchor == BoneAnchor::Neck)
        .or_else(|| rig.bones.iter().position(|b| b.anchor == BoneAnchor::Head));
    for _ in 0..rig.bones.len() {
        let Some(i) = cur else {
            break;
        };
        if rig.bones[i]
            .iter_drivers()
            .any(|d| is_body_driver_param(&d.param))
        {
            return true;
        }
        cur = rig.bones[i].parent;
    }
    false
}

/// Locates the root pelvis/body bone (`parent == None`, `anchor == BoneAnchor::Body`)
/// of a shared 2D skeleton, if present.
pub fn find_body_root(rig: &SkeletonRig) -> Option<usize> {
    rig.bones
        .iter()
        .position(|b| b.parent.is_none() && b.anchor == BoneAnchor::Body)
}

/// Locates the `(root_hip, optional_waist, spine_chest)` spine chain topologically
/// by walking up from the `Head`/`Neck` chain toward the `Body` root.
fn find_torso_chain(rig: &SkeletonRig) -> Option<(usize, Option<usize>, usize)> {
    let root = find_body_root(rig)?;
    if rig.bones[root].dynamic || rig.bones[root].has_any_driver() {
        return None;
    }
    let anchor_tip = rig
        .bones
        .iter()
        .position(|b| b.anchor == BoneAnchor::Neck)
        .or_else(|| rig.bones.iter().position(|b| b.anchor == BoneAnchor::Head));
    if let Some(mut cur) = anchor_tip {
        let mut chain: Vec<usize> = Vec::new();
        for _ in 0..rig.bones.len() {
            let Some(p) = rig.bones[cur].parent else {
                break;
            };
            if p == root {
                if chain.is_empty() {
                    let b = &rig.bones[cur];
                    if !b.dynamic && !b.has_any_driver() && b.tail[1] < b.head[1] {
                        return Some((root, None, cur));
                    }
                } else {
                    let waist = cur;
                    let chest = chain[0];
                    if !rig.bones[waist].dynamic
                        && !rig.bones[waist].has_any_driver()
                        && !rig.bones[chest].dynamic
                        && !rig.bones[chest].has_any_driver()
                    {
                        return Some((root, Some(waist), chest));
                    }
                }
                break;
            }
            if rig.bones[cur].anchor == BoneAnchor::None {
                chain.push(cur);
            }
            cur = p;
        }
    }
    let spine = rig.bones.iter().enumerate().position(|(i, b)| {
        i != root
            && b.parent == Some(root)
            && !b.dynamic
            && !b.has_any_driver()
            && b.tail[1] < b.head[1]
    })?;
    Some((root, None, spine))
}

/// Installs anatomical hip-sway (`root`), mid-waist (`waist`), and chest S-curve (`spine`)
/// parameter drivers on a generated or bundled 2D skeleton unless explicit drivers exist.
pub fn bind_torso_drivers(rig: &mut SkeletonRig) {
    if rig_drives_body(rig) {
        return;
    }
    let Some((root, waist, spine)) = find_torso_chain(rig) else {
        return;
    };
    let torso_h = (rig.bones[root].head[1] - rig.bones[spine].tail[1])
        .abs()
        .clamp(120.0, 700.0);

    // Local counter-rotation: pelvis and chest oppose the mid-waist.
    // Different spring frequencies provide follow-through on direction changes.
    rig.bones[root].driver = Some(
        BoneParamDriver::symmetric("ParamBodyAngleZ", -0.075)
            .with_translation(-0.045 * torso_h, 0.0)
            .with_spring(3.4, 0.83, 0.2),
    );
    rig.bones[root].extra_drivers = vec![
        BoneParamDriver::symmetric("ParamBodyAngleX", -0.065)
            .with_translation(0.065 * torso_h, 0.0)
            .with_spring(3.1, 0.86, 0.2),
        BoneParamDriver::translation("ParamBodyAngleY", 0.0, -0.020 * torso_h),
    ];

    if let Some(w) = waist {
        rig.bones[w].driver =
            Some(BoneParamDriver::symmetric("ParamBodyAngleZ", 0.24).with_spring(2.4, 0.82, 0.0));
        rig.bones[w].extra_drivers =
            vec![BoneParamDriver::symmetric("ParamBodyAngleX", 0.17).with_spring(2.5, 0.82, 0.0)];
        rig.bones[spine].driver =
            Some(BoneParamDriver::symmetric("ParamBodyAngleZ", -0.09).with_spring(1.9, 0.87, 0.0));
        rig.bones[spine].extra_drivers =
            vec![BoneParamDriver::symmetric("ParamBodyAngleX", -0.055).with_spring(2.0, 0.85, 0.0)];
    } else {
        rig.bones[spine].driver =
            Some(BoneParamDriver::symmetric("ParamBodyAngleZ", 0.16).with_spring(2.3, 0.84, 0.0));
        rig.bones[spine].extra_drivers =
            vec![BoneParamDriver::symmetric("ParamBodyAngleX", 0.12).with_spring(2.3, 0.84, 0.0)];
    }
}
