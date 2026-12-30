//! Bounded CCD IK and Live2D parameter-driven FK for the shared 2D skeleton tree.
use avatar_core::live2d::{params::Live2DParams, skeleton2d::*};

mod arm_constraints;
mod arm_ik;
mod front_arm;
mod spring_driver;
pub use front_arm::project_front_arms;
pub use spring_driver::SkeletonDriverRuntime;

/// Layers Live2D parameter-driven bone transforms atop an authored FK/IK pose.
/// Returns `true` when `out` was populated (at least one bone has a driver).
pub fn evaluate_driven_pose(
    rig: &SkeletonRig,
    authored: &[BoneTransform],
    params: &Live2DParams,
    out: &mut SkeletonPose,
) -> bool {
    if !rig.has_param_drivers() || authored.len() != rig.bones.len() {
        return false;
    }
    let n = rig.bones.len();
    let mut angles = [0.0f32; MAX_TREE_BONES];
    let mut translations = [[0.0f32; 2]; MAX_TREE_BONES];
    let mut scales = [[1.0f32; 2]; MAX_TREE_BONES];
    for (i, bone) in rig.bones.iter().enumerate() {
        let base = authored[i].angle - bone.parent.map_or(0.0, |p| authored[p].angle);
        let mut delta = 0.0f32;
        let mut tr = bone.translation;
        let mut sc = bone.scale;
        if let Some(d) = &bone.driver {
            let v = driver_value(bone, d, params);
            let dt = d.eval_translation(v);
            let ds = d.eval_scale(v);
            delta += d.eval(v) + finger_spread(rig, bone, params);
            tr = add(tr, dt);
            sc = [sc[0] * ds[0], sc[1] * ds[1]];
        }
        for d in &bone.extra_drivers {
            let v = driver_value(bone, d, params);
            let dt = d.eval_translation(v);
            let ds = d.eval_scale(v);
            delta += d.eval(v);
            tr = add(tr, dt);
            sc = [sc[0] * ds[0], sc[1] * ds[1]];
        }
        angles[i] = arm_constraints::constrain_driver(rig, i, base, delta);
        translations[i] = tr;
        scales[i] = sc;
    }
    let angles = &mut angles[..n];
    forward_extended(rig, angles, &translations[..n], &scales[..n], out);
    // An explicit wrist target owns the wrist; motion parameters cannot pull it away.
    for target in &rig.ik {
        arm_ik::solve_wrist(rig, target, angles, out);
    }
    true
}

pub fn evaluate_ik(rig: &SkeletonRig) -> SkeletonPose {
    let mut angles: Vec<_> = rig.bones.iter().map(|b| b.rotation).collect();
    let mut pose = Vec::with_capacity(rig.bones.len());
    forward(rig, &angles, &mut pose);
    // Iterate all targets together so a shared ancestor is not permanently owned by one target.
    for iteration in 0..20 {
        let mut largest: f32 = 0.0;
        for target in &rig.ik {
            let tip = target.effector;
            let error = length(sub(pose[tip].tail, target.target));
            largest = largest.max(error);
            if error <= 0.25 {
                continue;
            }
            if arm_ik::solve_wrist(rig, target, &mut angles, &mut pose) {
                continue;
            }
            let mut id = Some(tip);
            for depth in 0..target.chain_len {
                let Some(i) = id else {
                    break;
                };
                let from = sub(pose[tip].tail, pose[i].head);
                let to = sub(target.target, pose[i].head);
                if length(from) > 0.001 {
                    let mut delta = if length(to) > 0.001 {
                        angle_between(from, to)
                    } else {
                        0.0
                    };
                    // A straight chain targeting an interior point has a zero CCD gradient.
                    // Seed a small deterministic bend to leave that singularity.
                    if iteration == 0 && depth == 0 && target.chain_len > 1 && delta.abs() < 1e-5 {
                        delta = 0.18;
                    }
                    let next = arm_constraints::constrain_driver(rig, i, angles[i], delta);
                    if (next - angles[i]).abs() > 1e-6 {
                        angles[i] = next;
                        forward(rig, &angles, &mut pose);
                    }
                }
                id = rig.bones[i].parent;
            }
        }
        if largest <= 0.25 {
            break;
        }
    }
    pose
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn ik_hits_reachable_goal_and_preserves_lengths() {
        let mut rig = SkeletonRig::default();
        rig.bones
            .push(TreeBone::new("upper".into(), None, [0., 0.], [0., 50.]));
        rig.bones.push(TreeBone::new(
            "lower".into(),
            Some(0),
            [0., 50.],
            [0., 100.],
        ));
        rig.ik.push(IkTarget {
            effector: 1,
            target: [50., 50.],
            chain_len: 2,
        });
        let pose = evaluate_ik(&rig);
        assert!(length(sub(pose[1].tail, [50., 50.])) < 1.0);
        for b in &pose {
            assert!((length(sub(b.tail, b.head)) - 50.).abs() < 0.001);
        }
        rig.ik[0].target = [0., 50.];
        let pose = evaluate_ik(&rig);
        assert!(length(sub(pose[1].tail, [0., 50.])) < 1.0);
        rig.bones[0].min_angle = 0.;
        rig.bones[0].max_angle = 0.;
        assert!(evaluate_ik(&rig)[0].angle.abs() < 1e-5);
    }

    #[test]
    fn parameter_drivers_articulate_parent_child_arm_chain() {
        let mut rig = SkeletonRig::default();
        let mut upper = TreeBone::new("右上臂".into(), None, [100., 100.], [100., 200.]);
        upper.driver = Some(BoneParamDriver::new("ParamArmR", 1.2, -0.4));
        let mut forearm = TreeBone::new("右前臂".into(), Some(0), [100., 200.], [100., 300.]);
        forearm.driver = Some(BoneParamDriver::new("ParamElbowR", 1.6, -1.2));
        let mut hand = TreeBone::new("右手".into(), Some(1), [100., 300.], [100., 360.]);
        hand.driver = Some(BoneParamDriver::symmetric("ParamWristR", 0.6));
        rig.bones.extend([upper, forearm, hand]);

        let authored = evaluate_ik(&rig);
        let mut params = Live2DParams::default();
        params.set("ParamArmR", 0.5);
        params.set("ParamElbowR", 0.5);
        params.set("ParamWristR", 0.5);
        let mut pose = Vec::new();
        assert!(evaluate_driven_pose(&rig, &authored, &params, &mut pose));
        assert!((pose[0].angle - 0.6).abs() < 1e-4);
        assert!((pose[1].angle - 1.4).abs() < 1e-4);
        assert!((pose[2].angle - 1.7).abs() < 1e-4);
        assert!(length(sub(pose[1].head, pose[0].tail)) < 1e-4);
        assert!(length(sub(pose[2].head, pose[1].tail)) < 1e-4);
    }
}
