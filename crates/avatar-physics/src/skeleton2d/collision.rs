//! Circle-capsule collision projection for dynamic 2D skeleton bones.
use avatar_core::live2d::skeleton2d::*;

fn descendant(rig: &SkeletonRig, mut child: usize, ancestor: usize) -> bool {
    for _ in 0..=rig.bones.len() {
        if child == ancestor {
            return true;
        }
        let Some(next) = rig.bones[child].parent else {
            return false;
        };
        child = next;
    }
    false
}

/// Project a capsule segment away from authored circles by adjusting its joint angle.
/// Preserves bone lengths and respects joint limits.
pub fn project_collisions(
    rig: &SkeletonRig,
    angles: &mut [f32],
    translations: &[Point],
    scales: &[Point],
    pose: &mut SkeletonPose,
) {
    if rig.colliders.is_empty() {
        return;
    }
    for _ in 0..3 {
        let mut changed = false;
        for (i, b) in rig.bones.iter().enumerate().filter(|(_, b)| b.dynamic) {
            for collider in &rig.colliders {
                if collider.bone.is_some_and(|id| descendant(rig, id, i)) {
                    continue;
                }
                let center = collider
                    .bone
                    .map_or(collider.center, |id| pose[id].transform(collider.center));
                let p = pose[i];
                let closest = closest_on_segment(center, p.head, p.tail);
                let away = sub(closest, center);
                let distance = length(away);
                let radius = collider.radius + b.radius;
                let lever = sub(closest, p.head);
                let arm = length(lever);
                if distance >= radius || arm < 0.01 {
                    continue;
                }
                let tangent = [-lever[1] / arm, lever[0] / arm];
                let direction = if dot(tangent, away) < 0.0 { -1.0 } else { 1.0 };
                let correction = direction * ((radius - distance) / arm).clamp(0., 1.).asin();
                let next = b.clamp(angles[i] + correction);
                if (next - angles[i]).abs() > 1e-6 {
                    angles[i] = next;
                    forward_extended(rig, angles, translations, scales, pose);
                    changed = true;
                }
            }
        }
        if !changed {
            break;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn collision_pushes_dynamic_bone_out_without_changing_length() {
        let mut rig = SkeletonRig::default();
        let mut bone = TreeBone::new("hair".into(), None, [0., 0.], [0., 100.]);
        bone.dynamic = true;
        bone.radius = 2.;
        rig.bones.push(bone);
        rig.colliders.push(CircleCollider {
            bone: None,
            center: [0., 60.],
            radius: 10.,
        });
        let mut pose = vec![];
        let mut angles = [0.];
        forward(&rig, &angles, &mut pose);
        project_collisions(&rig, &mut angles, &[], &[], &mut pose);
        assert!(
            length(sub(
                closest_on_segment([0., 60.], pose[0].head, pose[0].tail),
                [0., 60.]
            )) >= 11.9
        );
        assert!((length(sub(pose[0].tail, pose[0].head)) - 100.).abs() < 0.001);
    }
}
