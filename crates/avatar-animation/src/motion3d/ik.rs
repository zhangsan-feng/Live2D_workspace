//! Bounded CCD solve of PMX IK chains in local joint coordinates.
use avatar_core::{
    motion3d::BoneMotionPose,
    rotation3d as q,
    scene3d::{SceneObject3D, cross, dot, evaluate_skeleton_with_motion, sub, unit},
};
use std::collections::HashMap;
pub(super) fn solve(
    obj: &SceneObject3D,
    pose: &mut HashMap<usize, BoneMotionPose>,
    enabled: impl Fn(usize) -> bool,
) {
    let bones = &obj.model.bones;
    for chain in &obj.model.ik_chains {
        if !enabled(chain.goal) {
            continue;
        }
        if chain.goal >= bones.len() || chain.effector >= bones.len() {
            continue;
        }
        // Bound computation on malformed or huge rigs. Typical PMX chains have two links.
        for _ in 0..chain.iterations.min(24) {
            let mut world = evaluate_skeleton_with_motion(bones, &obj.bone_rotations_deg, pose);
            let delta = sub(world[chain.goal].head, world[chain.effector].head);
            if dot(delta, delta) < 1e-7 {
                break;
            }
            let mut changed = false;
            for link in chain.links.iter().take(32) {
                if link.bone >= bones.len() || link.bone == chain.goal {
                    continue;
                }
                let pivot = world[link.bone].head;
                let a = sub(world[chain.effector].head, pivot);
                let b = sub(world[chain.goal].head, pivot);
                if dot(a, a) < 1e-10 || dot(b, b) < 1e-10 {
                    continue;
                }
                let (a, b) = (unit(a), unit(b));
                let angle = dot(a, b).clamp(-1., 1.).acos().min(chain.angle_limit);
                if angle < 1e-5 {
                    continue;
                }
                let mut axis = cross(a, b);
                if dot(axis, axis) < 1e-10 {
                    axis = cross(
                        a,
                        if a[0].abs() < 0.9 {
                            [1., 0., 0.]
                        } else {
                            [0., 1., 0.]
                        },
                    );
                }
                if let Some(parent) = bones[link.bone].parent.filter(|&p| p < world.len()) {
                    axis = world[parent].world_to_local_direction(axis);
                }
                let manual = q::from_euler_deg(
                    obj.bone_rotations_deg
                        .get(&link.bone)
                        .copied()
                        .unwrap_or_default(),
                );
                let p = pose.entry(link.bone).or_default();
                let old = p.rotation;
                let mut combined = q::mul(q::axis_angle(unit(axis), angle), q::mul(old, manual));
                if let Some((min, max)) = link.limits {
                    let e = q::to_euler_rad(combined);
                    combined = q::from_euler_rad(std::array::from_fn(|i| {
                        e[i].clamp(min[i].min(max[i]), min[i].max(max[i]))
                    }));
                }
                p.rotation = q::mul(combined, q::inverse(manual));
                if old != p.rotation {
                    changed = true;
                    world = evaluate_skeleton_with_motion(bones, &obj.bone_rotations_deg, pose);
                }
            }
            if !changed {
                break;
            }
        }
    }
}
