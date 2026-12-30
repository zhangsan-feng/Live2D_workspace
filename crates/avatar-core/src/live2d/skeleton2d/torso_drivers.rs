//! Automatic hip/pelvis (`根骨`) and waist/chest (`胸椎`) Live2D parameter drivers
//! for natural 2D skeleton body swaying and S-curve weight shift.
use super::{core::*, spring::BoneParamDriver};

pub const BODY_DRIVER_PARAMS: [&str; 3] = [
    "ParamBodyAngleX",
    "ParamBodyAngleY",
    "ParamBodyAngleZ",
];

/// Returns whether a parameter id belongs to the body-angle driver family.
#[inline]
pub fn is_body_driver_param(param: &str) -> bool {
    BODY_DRIVER_PARAMS.contains(&param)
}

/// Returns `true` when any bone in `rig` actively drives torso/hip motion from
/// `ParamBodyAngleX/Y/Z`, so the deformer can avoid double-swaying in legacy FFD.
pub fn rig_drives_body(rig: &SkeletonRig) -> bool {
    rig.bones
        .iter()
        .any(|b| b.iter_drivers().any(|d| is_body_driver_param(&d.param)))
}

/// Locates the root pelvis/body bone (`parent == None`, `anchor == BoneAnchor::Body`)
/// of a shared 2D skeleton, if present.
pub fn find_body_root(rig: &SkeletonRig) -> Option<usize> {
    rig.bones
        .iter()
        .position(|b| b.parent.is_none() && b.anchor == BoneAnchor::Body)
}

/// Locates the `(root_hip, spine_chest)` bone pair topologically by walking up
/// from the `Head`/`Neck` chain toward the `Body` root, independent of bone names.
fn find_torso_pair(rig: &SkeletonRig) -> Option<(usize, usize)> {
    let root = find_body_root(rig)?;
    if rig.bones[root].dynamic || rig.bones[root].has_any_driver() {
        return None;
    }
    // Prefer the ancestor of the Head/Neck bone that directly attaches to `root`.
    let anchor_tip = rig
        .bones
        .iter()
        .position(|b| b.anchor == BoneAnchor::Neck)
        .or_else(|| rig.bones.iter().position(|b| b.anchor == BoneAnchor::Head));
    if let Some(mut cur) = anchor_tip {
        for _ in 0..rig.bones.len() {
            let Some(p) = rig.bones[cur].parent else {
                break;
            };
            if p == root {
                let b = &rig.bones[cur];
                if !b.dynamic && !b.has_any_driver() && b.tail[1] < b.head[1] {
                    return Some((root, cur));
                }
                break;
            }
            cur = p;
        }
    }
    // Fallback: any non-dynamic upward child directly under `root`.
    let spine = rig.bones.iter().enumerate().position(|(i, b)| {
        i != root && b.parent == Some(root) && !b.dynamic && !b.has_any_driver() && b.tail[1] < b.head[1]
    })?;
    Some((root, spine))
}

/// Installs anatomical hip-sway (`root`) and waist/chest S-curve (`spine`) parameter
/// drivers on a generated or bundled 2D skeleton unless the skeleton already authors
/// explicit `ParamBodyAngle*` drivers.
pub fn bind_torso_drivers(rig: &mut SkeletonRig) {
    if rig_drives_body(rig) {
        return;
    }
    let Some((root, spine)) = find_torso_pair(rig) else {
        return;
    };
    let torso_h = (rig.bones[root].head[1] - rig.bones[spine].tail[1])
        .abs()
        .clamp(120.0, 700.0);

    // 1. Pelvis / Hip (`root`): subtle tilt + counter hip-shift on roll (`ParamBodyAngleZ`),
    //    smooth lateral hip sway on body yaw (`ParamBodyAngleX`), vertical bob on pitch (`ParamBodyAngleY`).
    rig.bones[root].driver = Some(
        BoneParamDriver::symmetric("ParamBodyAngleZ", 0.055)
            .with_translation(-0.042 * torso_h, 0.0),
    );
    rig.bones[root].extra_drivers = vec![
        BoneParamDriver::symmetric("ParamBodyAngleX", 0.032)
            .with_translation(0.045 * torso_h, 0.0),
        BoneParamDriver::translation("ParamBodyAngleY", 0.0, -0.020 * torso_h),
    ];

    // 2. Waist / Chest (`spine`): main upper-body lean & S-curve follow-through atop the hip,
    //    carrying shoulders, arms, neck, and head cohesively.
    rig.bones[spine].driver = Some(BoneParamDriver::symmetric("ParamBodyAngleZ", 0.115));
    rig.bones[spine].extra_drivers = vec![
        BoneParamDriver::symmetric("ParamBodyAngleX", 0.052)
            .with_translation(0.022 * torso_h, 0.0),
        BoneParamDriver::translation("ParamBodyAngleY", 0.0, -0.022 * torso_h)
            .with_scale(0.025, -0.012),
    ];
}
