//! Constant-time two-link wrist IK for connected, parameter-driven arm chains.
//! The bend side is anatomical, not selected by a CCD starting angle.
use super::arm_constraints::constrain_driver;
use avatar_core::live2d::skeleton2d::*;

/// Returns false for generic chains so the existing bounded CCD can handle them.
pub(super) fn solve_wrist(
    rig: &SkeletonRig,
    target: &IkTarget,
    angles: &mut [f32],
    pose: &mut SkeletonPose,
) -> bool {
    if target.chain_len != 2 {
        return false;
    }
    let lower_id = target.effector;
    let lower = &rig.bones[lower_id];
    let Some(upper_id) = lower.parent else {
        return false;
    };
    let upper = &rig.bones[upper_id];
    let Some(elbow_driver) = &lower.driver else {
        return false;
    };
    let Some(shoulder_driver) = &upper.driver else {
        return false;
    };
    if !matches!(
        (shoulder_driver.param.as_str(), elbow_driver.param.as_str()),
        ("ParamArmL", "ParamElbowL") | ("ParamArmR", "ParamElbowR")
    ) || length(sub(upper.tail, lower.head)) > 0.01
    {
        return false;
    }
    let upper_rest = sub(upper.tail, upper.head);
    let lower_rest = sub(lower.tail, lower.head);
    let (a, b) = (length(upper_rest), length(lower_rest));
    if a < 0.01 || b < 0.01 {
        return false;
    }
    let to_target = sub(target.target, pose[upper_id].head);
    let dist = length(to_target);
    let reach = dist.clamp((a - b).abs(), a + b);
    let bind_bend = angle_between(upper_rest, lower_rest);
    let expected_bend = ((reach * reach - a * a - b * b) / (2.0 * a * b))
        .clamp(-1.0, 1.0)
        .acos()
        * elbow_driver.positive_rad.signum();
    // Clamp the actual elbow bend, including the bend already present in the drawing.
    let elbow = constrain_driver(rig, lower_id, 0.0, expected_bend - bind_bend);
    let bend = bind_bend + elbow;
    let bearing = if dist > 0.001 {
        to_target[1].atan2(to_target[0])
    } else {
        // The target is exactly on the shoulder: retain the existing reach direction.
        let v = sub(pose[lower_id].tail, pose[upper_id].head);
        v[1].atan2(v[0])
    };
    let global =
        bearing - (b * bend.sin()).atan2(a + b * bend.cos()) - upper_rest[1].atan2(upper_rest[0]);
    let parent_angle = upper.parent.map_or(0.0, |p| pose[p].angle);
    let raw = global - parent_angle;
    let difference = raw - angles[upper_id];
    let shoulder = upper.clamp(angles[upper_id] + difference.sin().atan2(difference.cos()));
    if (shoulder - angles[upper_id]).abs() > 1e-6 || (elbow - angles[lower_id]).abs() > 1e-6 {
        angles[upper_id] = shoulder;
        angles[lower_id] = elbow;
        forward(rig, angles, pose);
    }
    true
}
