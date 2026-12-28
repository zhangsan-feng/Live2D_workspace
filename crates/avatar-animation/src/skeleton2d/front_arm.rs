//! 2.5D sagittal arm projection. Solve in depth and project only after physical
//! FK/IK and springs have run. No change to authored joint lengths or other limbs.
use avatar_core::live2d::{params::Live2DParams, skeleton2d::*};

#[derive(Clone, Copy, Default)]
struct Joint {
    x: f32,
    y: f32,
    z: f32,
}
impl Joint {
    fn add(self, v: Self) -> Self {
        Self {
            x: self.x + v.x,
            y: self.y + v.y,
            z: self.z + v.z,
        }
    }
    fn scale(self, camera: f32) -> f32 {
        (camera / (camera - self.z).max(camera * 0.6)).clamp(0.85, 1.35)
    }
    fn project(self, shoulder: Point, camera: f32) -> Point {
        add(shoulder, mul([self.x, self.y], self.scale(camera)))
    }
}

fn driver_is(bone: &TreeBone, name: &str) -> bool {
    bone.driver.as_ref().is_some_and(|d| d.param == name)
}
fn child_with_driver(rig: &SkeletonRig, parent: usize, param: &str) -> Option<usize> {
    rig.bones
        .iter()
        .position(|b| b.parent == Some(parent) && driver_is(b, param))
}
fn is_descendant(rig: &SkeletonRig, mut i: usize, root: usize) -> bool {
    for _ in 0..rig.bones.len() {
        if i == root {
            return true;
        }
        let Some(p) = rig.bones[i].parent else {
            return false;
        };
        i = p;
    }
    false
}

/// Rotate a downward segment in the sagittal plane. A small lateral pole keeps
/// the projection non-degenerate at 90 degrees; the limb primarily moves in Z.
fn segment(rest: Point, elevation: f32, x: f32, pole: f32) -> Joint {
    let len = length(rest);
    let lateral = x.clamp(-0.8 * len, 0.8 * len);
    let sagittal = (len * len - lateral * lateral).max(0.0).sqrt();
    let (s, c) = elevation.sin_cos();
    // A tiny oblique view component avoids a perfectly edge-on segment.
    let x = lateral + pole * sagittal * s;
    let direction = if rest[1] < 0.0 { -1.0 } else { 1.0 };
    let y = sagittal * c * direction;
    let z = sagittal * s * direction;
    let norm = (x * x + y * y + z * z).sqrt().max(0.001);
    let k = len / norm;
    Joint {
        x: x * k,
        y: y * k,
        z: z * k,
    }
}

fn projected_bone(
    bone: &TreeBone,
    head: Point,
    tail: Point,
    across: f32,
    depth: f32,
) -> BoneTransform {
    let rest = sub(bone.tail, bone.head);
    let len = length(rest).max(0.001);
    let delta = sub(tail, head);
    BoneTransform {
        rest_head: bone.head,
        head,
        tail,
        angle: angle_between(rest, delta),
        projection: Some(BoneProjection {
            rest_axis: mul(rest, 1.0 / len),
            along_scale: length(delta) / len,
            across_scale: across,
            depth,
        }),
    }
}

fn project_arm(
    rig: &SkeletonRig,
    authored: &[BoneTransform],
    params: &Live2DParams,
    pose: &mut SkeletonPose,
    upper: usize,
    lower: usize,
    hand: usize,
    left: bool,
) {
    let (arm, elbow) = if left {
        ("ParamArmL", "ParamElbowL")
    } else {
        ("ParamArmR", "ParamElbowR")
    };
    let a = params.get(arm).clamp(-1.0, 1.0);
    let e = params.get(elbow).clamp(-1.0, 1.0);
    // Negative shoulder input retains the small authored inward planar swing;
    // positive input lifts in front of the body instead of circling sideways.
    let lift = a.max(0.0);
    let flex = e.max(0.0);
    if lift < 1e-5 && flex < 1e-5 {
        return;
    }
    let side = if left { 1.0 } else { -1.0 };
    let old_upper = pose[upper];
    let old_lower = pose[lower];
    let old_hand = pose[hand];
    let mut base_upper = sub(authored[upper].tail, authored[upper].head);
    if a < 0.0 {
        base_upper = rotate(base_upper, old_upper.angle - authored[upper].angle);
    }
    let base_lower = sub(authored[lower].tail, authored[lower].head);
    let base_hand = sub(authored[hand].tail, authored[hand].head);
    let upper_len = length(base_upper);
    let lower_len = length(base_lower);
    let hand_len = length(base_hand);
    if upper_len < 1.0 || lower_len < 1.0 || hand_len < 1.0 {
        return;
    }
    let shoulder = old_upper.head;
    // In the side view, 0 = hanging, 90 = straight forward, 180 = raised up.
    // Elbow flex raises the forearm relative to the upper arm, not across the chest in 2D.
    let upper_elev = lift * 105.0f32.to_radians();
    let lower_elev =
        (upper_elev + flex * 115.0f32.to_radians() + e.min(0.0) * 25.0f32.to_radians())
            .clamp(0.0, 170.0f32.to_radians());
    let upper_x = base_upper[0] * (1.0 - 0.38 * lift);
    // As the elbow bends, guide the wrist slightly toward the face. Keep this
    // independent of the two-dimensional shoulder swing.
    let lower_x = base_lower[0] * (1.0 - 0.82 * flex) - side * lower_len * 0.25 * flex;
    let upper_3 = segment(base_upper, upper_elev, upper_x, side * 0.11);
    let lower_3 = segment(base_lower, lower_elev, lower_x, -side * 0.10);
    let elbow_3 = upper_3;
    let wrist_3 = elbow_3.add(lower_3);
    let camera = (upper_len + lower_len) * 3.4;
    let elbow_pt = elbow_3.project(shoulder, camera);
    let wrist_pt = wrist_3.project(shoulder, camera);
    let upper_depth = elbow_3.z * 0.5;
    let lower_depth = (elbow_3.z + wrist_3.z) * 0.5;
    pose[upper] = projected_bone(
        &rig.bones[upper],
        shoulder,
        elbow_pt,
        elbow_3.scale(camera),
        upper_depth,
    );
    pose[lower] = projected_bone(
        &rig.bones[lower],
        elbow_pt,
        wrist_pt,
        wrist_3.scale(camera),
        lower_depth,
    );
    // The palm follows the forearm and keeps its own limited wrist rotation.
    // Preserve a readable palm silhouette rather than flattening it to zero at edge-on.
    let lower_dir = sub(wrist_pt, elbow_pt);
    let lower_dir = mul(lower_dir, 1.0 / length(lower_dir).max(0.001));
    let bind_bend = angle_between(base_lower, base_hand);
    let wrist_delta =
        old_hand.angle - old_lower.angle - (authored[hand].angle - authored[lower].angle);
    let hand_angle = (bind_bend + wrist_delta).clamp(-42.0f32.to_radians(), 42.0f32.to_radians());
    let across = wrist_3.scale(camera);
    let hand_size = hand_len * (0.58 + 0.42 * lower_elev.cos().abs()) * across;
    let hand_tip = add(wrist_pt, mul(rotate(lower_dir, hand_angle), hand_size));
    pose[hand] = projected_bone(&rig.bones[hand], wrist_pt, hand_tip, across, wrist_3.z);
    // Attached sleeve pendulums keep their simulated relative joint angle;
    // only their attachment points follow the projected arm. No skirt or hair
    // branch is visited by this traversal.
    let mut ready = [false; MAX_TREE_BONES];
    ready[upper] = true;
    ready[lower] = true;
    ready[hand] = true;
    let mut old = [BoneTransform::default(); MAX_TREE_BONES];
    old[..pose.len()].copy_from_slice(pose);
    old[upper] = old_upper;
    old[lower] = old_lower;
    old[hand] = old_hand;
    for _ in 0..rig.bones.len() {
        let mut progress = false;
        for (i, b) in rig.bones.iter().enumerate() {
            if ready[i] {
                continue;
            }
            let Some(parent) = b.parent else {
                continue;
            };
            if !ready[parent] {
                continue;
            }
            let local = old[i].angle - old[parent].angle;
            let angle = pose[parent].angle + local;
            let head = pose[parent].transform(b.head);
            let tail = add(head, rotate(sub(b.tail, b.head), angle));
            pose[i] = BoneTransform {
                rest_head: b.head,
                head,
                tail,
                angle,
                projection: None,
            };
            ready[i] = true;
            progress = true;
        }
        if !progress {
            break;
        }
    }
}

/// Project live articulated arms after physics. Explicit authored IK targets
/// keep their canvas-space authority. All non-arm transforms remain identical.
pub fn project_front_arms(
    rig: &SkeletonRig,
    authored: &[BoneTransform],
    params: &Live2DParams,
    pose: &mut SkeletonPose,
) {
    if pose.len() != rig.bones.len() || authored.len() != rig.bones.len() {
        return;
    }
    for (left, arm, elbow, wrist) in [
        (true, "ParamArmL", "ParamElbowL", "ParamWristL"),
        (false, "ParamArmR", "ParamElbowR", "ParamWristR"),
    ] {
        let Some(upper) = rig.bones.iter().position(|b| driver_is(b, arm)) else {
            continue;
        };
        let Some(lower) = child_with_driver(rig, upper, elbow) else {
            continue;
        };
        let Some(hand) = child_with_driver(rig, lower, wrist) else {
            continue;
        };
        if rig
            .ik
            .iter()
            .any(|target| is_descendant(rig, target.effector, upper))
        {
            continue;
        }
        if length(sub(rig.bones[upper].tail, rig.bones[lower].head)) > 0.01
            || length(sub(rig.bones[lower].tail, rig.bones[hand].head)) > 0.01
        {
            continue;
        }
        project_arm(rig, authored, params, pose, upper, lower, hand, left);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::skeleton2d::{evaluate_driven_pose, evaluate_ik};
    #[test]
    fn front_lift_retracts_projected_length_and_keeps_other_branches_intact() {
        for (left, side) in [(true, 1.0), (false, -1.0)] {
            let suffix = if left { "L" } else { "R" };
            let mut rig = SkeletonRig::default();
            let mut upper = TreeBone::new("upper".into(), None, [0., 0.], [15. * side, 100.]);
            upper.driver = Some(BoneParamDriver::symmetric(
                format!("ParamArm{suffix}"),
                -side * 1.2,
            ));
            let mut lower = TreeBone::new("lower".into(), Some(0), upper.tail, [30. * side, 200.]);
            lower.driver = Some(BoneParamDriver::symmetric(
                format!("ParamElbow{suffix}"),
                -side * 1.65,
            ));
            let mut hand = TreeBone::new("hand".into(), Some(1), lower.tail, [30. * side, 260.]);
            hand.driver = Some(BoneParamDriver::symmetric(
                format!("ParamWrist{suffix}"),
                -side * 0.6,
            ));
            let mut skirt = TreeBone::new("skirt".into(), None, [100., 150.], [100., 310.]);
            skirt.rotation = 0.17;
            skirt.dynamic = true;
            rig.bones.extend([upper, lower, hand, skirt]);
            let authored = evaluate_ik(&rig);
            let mut params = Live2DParams::default();
            let mut pose = Vec::new();
            for step in 0..=100 {
                let t = step as f32 / 100.0;
                params.set(&format!("ParamArm{suffix}"), t);
                params.set(&format!("ParamElbow{suffix}"), t * 0.8);
                assert!(evaluate_driven_pose(&rig, &authored, &params, &mut pose));
                let skirt = pose[3];
                project_front_arms(&rig, &authored, &params, &mut pose);
                assert_eq!(skirt, pose[3]);
                assert_eq!(pose[0].head, authored[0].head);
                assert_eq!(pose[0].tail, pose[1].head);
                assert_eq!(pose[1].tail, pose[2].head);
                for i in 0..3 {
                    assert!(
                        length(sub(pose[i].transform(rig.bones[i].tail), pose[i].tail)) < 0.002
                    );
                    assert!(pose[i].tail.iter().all(|p| p.is_finite()));
                }
                if step == 85 {
                    let upper = pose[0].projection.unwrap();
                    assert!(
                        upper.along_scale < 0.5,
                        "front lift must foreshorten the upper arm"
                    );
                    assert!(upper.across_scale > 1.0 && upper.depth > 30.0);
                    assert!(
                        pose[0].tail[0].abs() < 35.0,
                        "elbow must not swing sideways"
                    );
                    assert!(
                        pose[2].head[1] < pose[0].head[1],
                        "wrist should lift above shoulder"
                    );
                }
            }
        }
    }
}
