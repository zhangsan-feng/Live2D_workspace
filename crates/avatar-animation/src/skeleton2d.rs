//! Bounded CCD IK and Live2D parameter-driven FK for the shared 2D skeleton tree.
use avatar_core::live2d::{params::Live2DParams, skeleton2d::*};

mod arm_constraints;
mod arm_ik;
mod constraints;
mod front_arm;
mod spring_driver;
pub use front_arm::project_front_arms;
pub use constraints::{solve_stage, solve_stage_with_physics};
pub use spring_driver::SkeletonDriverRuntime;

/// Layers Live2D parameter-driven bone transforms atop an authored FK/IK pose.
/// Returns `true` when `out` was populated (at least one bone has a driver).
pub fn evaluate_driven_pose(
    rig: &SkeletonRig,
    authored: &[BoneTransform],
    params: &Live2DParams,
    out: &mut SkeletonPose,
) -> bool {
    if rig.evaluation.generic() {
        let mut filtered = params.clone();
        return SkeletonDriverRuntime::default().evaluate(
            &std::sync::Arc::new(rig.clone()), authored, params, 0.0, out, &mut filtered,
        );
    }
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
    if rig.evaluation.generic() {
        let params = Live2DParams::default();
        let inputs = RigAnimationInputs::default();
        solve_stage(rig, &params, &inputs, ConstraintStage::BeforePhysics, &mut pose);
        solve_stage(rig, &params, &inputs, ConstraintStage::AfterPhysics, &mut pose);
        return pose;
    }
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
