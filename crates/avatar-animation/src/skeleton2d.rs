//! Bounded CCD IK for the shared 2D tree, evaluated when authored commands change.
use avatar_core::live2d::skeleton2d::*;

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
                    let next = rig.bones[i].clamp(angles[i] + delta);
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
}
