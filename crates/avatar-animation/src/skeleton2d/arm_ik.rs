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

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn mirrored_wrist_targets_keep_the_same_bend_side_and_lengths() {
        for (side, sign) in [("L", -1.0), ("R", 1.0)] {
            let mut rig = SkeletonRig::default();
            let mut upper = TreeBone::new("upper".into(), None, [0., 0.], [0., 80.]);
            upper.driver = Some(BoneParamDriver::symmetric(
                format!("ParamArm{side}"),
                1.5 * sign,
            ));
            let mut lower = TreeBone::new("forearm".into(), Some(0), [0., 80.], [0., 150.]);
            lower.driver = Some(BoneParamDriver::new(
                format!("ParamElbow{side}"),
                1.8 * sign,
                -0.8 * sign,
            ));
            rig.bones.extend([upper, lower]);
            let mut angles = [0.0; 2];
            let mut pose = Vec::new();
            forward(&rig, &angles, &mut pose);
            for goal in [[-50. * sign, 90.], [-100. * sign, 70.], [-110. * sign, 20.]] {
                let target = IkTarget {
                    effector: 1,
                    target: goal,
                    chain_len: 2,
                };
                assert!(solve_wrist(&rig, &target, &mut angles, &mut pose));
                assert!(length(sub(pose[1].tail, goal)) < 0.01);
                assert!(angles[1] * sign >= 0.0);
                assert!((length(sub(pose[0].tail, pose[0].head)) - 80.).abs() < 0.001);
                assert!((length(sub(pose[1].tail, pose[1].head)) - 70.).abs() < 0.001);
            }
            // Motion channels may still animate the rest of the character,
            // but an explicit wrist IK target must stay in place.
            rig.ik.push(IkTarget {
                effector: 1,
                target: [-70. * sign, 80.],
                chain_len: 2,
            });
            let authored = super::super::evaluate_ik(&rig);
            let mut params = avatar_core::live2d::params::Live2DParams::default();
            params.set(&format!("ParamArm{side}"), 0.8);
            params.set(&format!("ParamElbow{side}"), -0.8);
            assert!(super::super::evaluate_driven_pose(
                &rig, &authored, &params, &mut pose
            ));
            assert!(length(sub(pose[1].tail, rig.ik[0].target)) < 0.01);
            let unreachable = IkTarget {
                effector: 1,
                target: [-500. * sign, 0.],
                chain_len: 2,
            };
            assert!(solve_wrist(&rig, &unreachable, &mut angles, &mut pose));
            assert!(length(sub(pose[1].tail, pose[0].head)) <= 150.001);
        }
    }
}
