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

#[cfg(test)]
mod tests {
    use super::*;
    use avatar_core::live2d::skeleton2d::{BoneParamDriver, TreeBone};

    #[test]
    fn limits_include_bind_orientation_and_mirror_bend_direction() {
        for (side, sign) in [("R", 1.0), ("L", -1.0)] {
            let mut rig = SkeletonRig::default();
            let upper = TreeBone::new("upper".into(), None, [0., 0.], [0., 100.]);
            let mut lower =
                TreeBone::new("forearm".into(), Some(0), [0., 100.], [-15. * sign, 200.]);
            lower.driver = Some(BoneParamDriver::new(
                format!("ParamElbow{side}"),
                2.0 * sign,
                -1.4 * sign,
            ));
            let mut hand = TreeBone::new("hand".into(), Some(1), lower.tail, [10. * sign, 250.]);
            hand.driver = Some(BoneParamDriver::symmetric(format!("ParamWrist{side}"), 1.0));
            rig.bones.extend([upper, lower, hand]);
            let rest_elbow = angle_between(
                sub(rig.bones[0].tail, rig.bones[0].head),
                sub(rig.bones[1].tail, rig.bones[1].head),
            );
            let extended = constrain_driver(&rig, 1, 0.0, -1.4 * sign);
            assert!(((rest_elbow + extended) * sign + 5.0f32.to_radians()).abs() < 1e-5);
            let rest_wrist = angle_between(
                sub(rig.bones[1].tail, rig.bones[1].head),
                sub(rig.bones[2].tail, rig.bones[2].head),
            );
            let bent = constrain_driver(&rig, 2, 0.0, -sign);
            assert!((rest_wrist + bent).abs() <= 42.0f32.to_radians() + 1e-5);
            assert_eq!(constrain_driver(&rig, 2, 0.2, 0.0), 0.2);
        }
    }
}
