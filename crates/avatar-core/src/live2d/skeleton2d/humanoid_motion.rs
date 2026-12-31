//! Default, serializable humanoid limb follow-through drivers.
use super::{core::*, spring::BoneParamDriver, torso_drivers::find_body_root};

fn add_driver(bone: &mut TreeBone, driver: BoneParamDriver) {
    if bone.iter_drivers().any(|d| d.param == driver.param) {
        return;
    }
    if bone.driver.is_none() {
        bone.driver = Some(driver);
    } else if bone.extra_drivers.len() < 4 {
        bone.extra_drivers.push(driver);
    }
}

fn sway(param: &str, angle: f32, hz: f32) -> BoneParamDriver {
    BoneParamDriver::symmetric(param, angle).with_spring(hz, 0.84, 0.0)
}

/// Configures missing channels only. Authored channels and FK/IK edits remain intact.
/// All gains, spring constants and perspective scales live in the serialized bone drivers.
pub fn bind_humanoid_motion(rig: &mut SkeletonRig) {
    if find_body_root(rig).is_none() || !super::rig_drives_body(rig) {
        return;
    }
    for (side, sign, arm, elbow, wrist, leg, knee) in [
        (
            "左",
            1.0,
            "ParamArmL",
            "ParamElbowL",
            "ParamWristL",
            "ParamLegL",
            "ParamKneeL",
        ),
        (
            "右",
            -1.0,
            "ParamArmR",
            "ParamElbowR",
            "ParamWristR",
            "ParamLegR",
            "ParamKneeR",
        ),
    ] {
        for bone in &mut rig.bones {
            let primary = bone.driver.as_ref().map(|d| d.param.as_str());
            let arm_gain = match primary {
                Some(p) if p == arm => Some((-0.085, 2.4)),
                Some(p) if p == elbow => Some((-0.055, 1.9)),
                Some(p) if p == wrist => Some((-0.035, 1.6)),
                _ => None,
            };
            if let Some((gain, hz)) = arm_gain {
                add_driver(bone, sway("ParamBodyAngleX", gain, hz));
                add_driver(bone, sway("ParamBodyAngleZ", gain, hz));
                continue;
            }
            if bone.name == format!("{side}大腿") {
                add_driver(
                    bone,
                    BoneParamDriver::symmetric(leg, sign * 0.34).with_spring(4.0, 0.9, 0.3),
                );
                // Counter-shift below the pelvis; lateral scale represents near/far
                // perspective without shrinking the length of the thigh.
                add_driver(
                    bone,
                    sway("ParamBodyAngleX", 0.075, 2.8).with_scale(sign * 0.018, sign * 0.12),
                );
                add_driver(bone, sway("ParamBodyAngleZ", 0.11, 3.1));
            } else if bone.name == format!("{side}小腿") {
                add_driver(
                    bone,
                    BoneParamDriver::symmetric(knee, sign * 0.48).with_spring(4.0, 0.9, 0.3),
                );
                add_driver(
                    bone,
                    sway("ParamBodyAngleX", -0.025, 2.5).with_scale(sign * 0.012, sign * 0.085),
                );
                add_driver(bone, sway("ParamBodyAngleZ", -0.035, 2.7));
            } else if bone.name == format!("{side}脚") {
                add_driver(
                    bone,
                    sway("ParamBodyAngleX", 0.015, 2.2).with_scale(0.0, sign * 0.055),
                );
                add_driver(bone, sway("ParamBodyAngleZ", -0.015, 2.4));
            } else if bone.name == format!("{side}髋") {
                add_driver(
                    bone,
                    sway("ParamBodyAngleX", sign * 0.025, 3.0).with_scale(sign * 0.07, 0.0),
                );
            }
        }
    }
}
