//! Anatomical limits in the actual bind canvas, rather than independent Euler limits.
use avatar_core::live2d::skeleton2d::{SkeletonRig, angle_between, sub};

/// Limit only parameter-driven movement; an authored pose remains intact when
/// the parameter is neutral. The measured bend includes the original drawing's
/// angle between segments, which differs across models and between the two arms.
pub(super) fn constrain_driver(rig: &SkeletonRig, i: usize, base: f32, delta: f32) -> f32 {
    let bone = &rig.bones[i];
    let Some(driver) = &bone.driver else {
        return bone.clamp(base + delta);
    };
    let Some(parent) = bone.parent.map(|p| &rig.bones[p]) else {
        return bone.clamp(base + delta);
    };
    if delta.abs() < 1e-6 {
        return bone.clamp(base);
    }
    let bind_bend = angle_between(sub(parent.tail, parent.head), sub(bone.tail, bone.head));
    let (min_bend, max_bend) = match driver.param.as_str() {
        "ParamElbowL" | "ParamElbowR" => {
            // Positive driver motion bends toward the same side of the hinge.
            // Negative input straightens, but cannot flip through the elbow.
            let sign = driver.positive_rad.signum();
            let straight = -5.0f32.to_radians();
            let folded = 135.0f32.to_radians();
            if sign >= 0.0 {
                (straight, folded)
            } else {
                (-folded, -straight)
            }
        }
        "ParamWristL" | "ParamWristR" => {
            // The hand follows the forearm, with a bounded relative bend.
            let max = 42.0f32.to_radians();
            (-max, max)
        }
        _ => return bone.clamp(base + delta),
    };
    let authored_bend = bind_bend + base;
    let min = min_bend.min(authored_bend) - bind_bend;
    let max = max_bend.max(authored_bend) - bind_bend;
    bone.clamp((base + delta).clamp(min, max))
}
