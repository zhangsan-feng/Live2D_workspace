//! 2.5D oblique-sagittal forward arm projection with trapezoidal camera perspective.
//! Upper arm stays below horizontal (`<= 48 deg` forward pitch, subtle `<= 24 deg` rib clearance)
//! so it never crushes at 90 deg; forearm hinges forward-and-upward in 3D space with genuine
//! mid-lift foreshortening and perspective taper instead of sweeping sideways like a 2D windmill.
use avatar_core::live2d::{params::Live2DParams, skeleton2d::*};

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

fn projected_bone(
    bone: &TreeBone,
    head: Point,
    tail: Point,
    across: f32,
    across_taper: f32,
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
        rest_axis: mul(rest, 1.0 / len),
        scale: [1.0, 1.0],
        projection: Some(BoneProjection {
            rest_axis: mul(rest, 1.0 / len),
            along_scale: length(delta) / len,
            across_scale: across,
            across_taper,
            depth,
        }),
        linear: None,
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
    let (arm, elbow, sway_id) = if left {
        ("ParamArmL", "ParamElbowL", "ParamForearmSwayL")
    } else {
        ("ParamArmR", "ParamElbowR", "ParamForearmSwayR")
    };
    let a = params.get(arm).clamp(-1.0, 1.0);
    let e = params.get(elbow).clamp(-1.0, 1.0);
    let sway = params.get(sway_id).clamp(-1.0, 1.0);
    // Negative shoulder input retains the small authored inward planar swing;
    // positive input lifts in front of the body instead of circling sideways.
    let lift = a.max(0.0);
    let flex = e.max(0.0);
    let heart = params.get("ParamChestHeart").clamp(0., 1.);
    if lift < 1e-5 && flex < 1e-5 && heart < 1e-5 {
        return;
    }
    let side = if left { 1.0 } else { -1.0 };
    let old_upper = pose[upper];
    let old_lower = pose[lower];
    let old_hand = pose[hand];
    let mut base_upper = sub(authored[upper].tail, authored[upper].head);
    if a < 0.0 {
        base_upper = rotate(base_upper, rig.bones[upper].driver.as_ref().map_or(0.0, |d| d.eval(a)));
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
    let smooth = |t: f32| {
        let s = t.clamp(0.0, 1.0);
        s * s * (3.0 - 2.0 * s)
    };
    let lift_s = smooth(lift);
    let flex_s = smooth(flex);

    // 1. Upper arm: genuine forward tilt (`<= 48 deg` -> `cos >= 0.67`, NEVER crosses 90 deg)
    //    with only a gentle natural rib clearance (`<= 24 deg`, NOT a 62 deg sideways wing!).
    let outward_sign = -side;
    let sway_gate = smooth(lift.max(flex) / 0.30) * (1.0 - smooth(heart));
    let upper_abduct = outward_sign * (lift * 18.0 + lift_s * 6.0).to_radians()
        + outward_sign * (sway * 3.5 * sway_gate).to_radians();
    let upper_pitch = (lift * 38.0 + lift_s * 10.0).to_radians();
    let upper_dir_2d = rotate(mul(base_upper, 1.0 / upper_len), upper_abduct);
    let upper_xy = upper_len * upper_pitch.cos();
    let elbow_3 = [
        upper_dir_2d[0] * upper_xy,
        upper_dir_2d[1] * upper_xy,
        upper_len * upper_pitch.sin(),
    ];

    // Pinhole camera model for natural near-is-wider 2.5D perspective.
    let camera = (upper_len + lower_len) * 3.4;
    let persp = |z: f32| (camera / (camera - z).max(camera * 0.58)).clamp(0.95, 1.28);
    let elbow_persp = persp(elbow_3[2]);
    let elbow_pt = add(shoulder, mul([elbow_3[0], elbow_3[1]], elbow_persp));
    let upper_across = (1.0 + (elbow_persp - 1.0) * 0.55).clamp(1.0, 1.12);
    let upper_taper = ((elbow_persp - 1.0) * 1.15).clamp(0.0, 0.16);

    // 2. Forearm: oblique-sagittal 3D forward flexion!
    //    Swings FORWARD toward camera (`+Z`) through horizontal (`elev ≈ 90 deg`, cleanly
    //    foreshortened to `~0.52..0.58` with an oblique `~24 deg` azimuth to avoid 0-length collapse),
    //    then rises cleanly UP in front of the shoulder/chest — never circling out wide to the side.
    let rest_lower_u = mul(base_lower, 1.0 / lower_len);
    // Keep elevation linear in `flex` (avoiding double S-curve velocity spike on top of
    // MotionEase::Smooth right as the forearm passes horizontal `elev ≈ 90 deg`).
    let elev = (upper_pitch * 0.56
        + (flex * 144.0 + e.min(0.0) * 20.0)
            .clamp(-20.0, 152.0)
            .to_radians())
    .clamp(-20.0f32.to_radians(), 160.0f32.to_radians());
    let (s_el, c_el) = elev.sin_cos();

    // Gentle oblique outward bias during forward transit keeps elbow/forearm visually legible
    // and keeps wrist-tip angular velocity buttery-smooth across `elev = 90 deg`.
    let active_t = smooth(lift.max(flex) / 0.28);
    let lat_x = rest_lower_u[0] * (1.0 - 0.68 * active_t)
        + side * s_el * (0.48 - 0.10 * lift_s)
        - side * 0.08 * flex_s * (1.0 - c_el.max(0.0));
    let fwd_y =
        rest_lower_u[1].signum().max(0.0) * c_el + (1.0 - active_t) * (rest_lower_u[1] - c_el);
    let fwd_z = s_el * 0.92;
    // Ergonomic raised forearm sway: pivot the lifted forearm laterally around the elbow
    // so forearm and hand wave together instead of snapping only the wrist joint.
    let sway_rad = (sway * 20.0 * sway_gate).to_radians();
    let [sway_x, sway_y] = if sway_rad.abs() > 1e-5 {
        rotate([lat_x, fwd_y], sway_rad)
    } else {
        [lat_x, fwd_y]
    };
    let d_len = (sway_x * sway_x + sway_y * sway_y + fwd_z * fwd_z)
        .sqrt()
        .max(1e-4);
    let lower_3 = [
        lower_len * sway_x / d_len,
        lower_len * sway_y / d_len,
        lower_len * fwd_z / d_len,
    ];
    let wrist_3 = [
        elbow_3[0] + lower_3[0],
        elbow_3[1] + lower_3[1],
        elbow_3[2] + lower_3[2],
    ];
    let wrist_persp = persp(wrist_3[2]);
    let wrist_pt = add(shoulder, mul([wrist_3[0], wrist_3[1]], wrist_persp));
    let lower_across = (1.0 + ((elbow_persp + wrist_persp) * 0.5 - 1.0) * 0.65).clamp(1.0, 1.15);
    let lower_taper = ((wrist_persp / elbow_persp - 1.0) * 1.45).clamp(-0.08, 0.22);

    // 3. Chest heart (`ParamChestHeart`): lift straight FORWARD & UPWARD along a 3D `+Z` arc
    //    toward the chest center instead of sweeping sideways in a flat 2D XY circle, while
    //    landing on the exact mirrored heart target at `heart = 1.0`.
    let mut elbow_pt = elbow_pt;
    let mut wrist_pt = wrist_pt;
    let mut wrist_z = wrist_3[2];
    let mut lower_taper = lower_taper;
    if heart > 0.0 {
        let other = if left { "ParamArmR" } else { "ParamArmL" };
        if let Some(peer) = rig.bones.iter().position(|b| driver_is(b, other)) {
            let center = mul(add(shoulder, pose[peer].head), 0.5);
            let target = add(center, [side * hand_len * 0.36, upper_len * 0.52]);
            let pole = add(shoulder, [side * upper_len * 0.36, upper_len * 0.90]);
            let hs = smooth(heart);
            // Swing the forearm in a polar arc around the elbow rather than linearly
            // interpolating opposite vectors (which collapsed forearm & hand length at heart=0.5).
            let start_vec = sub(wrist_pt, elbow_pt);
            let end_vec = sub(target, pole);
            let start_len = length(start_vec).max(1.0);
            let end_len = length(end_vec).max(1.0);
            let swing = angle_between(start_vec, end_vec);
            let arc_sin = (heart * std::f32::consts::PI).sin();
            let arc_len = (start_len + (end_len - start_len) * hs) * (1.0 - 0.12 * arc_sin);
            let cur_dir = rotate(mul(start_vec, 1.0 / start_len), swing * hs);
            elbow_pt = add(elbow_pt, mul(sub(pole, elbow_pt), hs));
            wrist_pt = add(elbow_pt, mul(cur_dir, arc_len));
            // Smooth forward +Z arc for natural near-camera perspective without crushing length.
            let arc_z = arc_sin * lower_len * 0.36;
            let chest_z = upper_len * 0.72 * hs + arc_z;
            wrist_z = wrist_z + (chest_z - wrist_z) * hs;
            let heart_persp = persp(wrist_z);
            lower_taper = lower_taper
                .max(((heart_persp / elbow_persp - 1.0) * 1.40).clamp(0.0, 0.22) * hs);
        }
    }
    let upper_z = elbow_3[2];
    let upper_depth = upper_z * 0.5;
    let lower_depth = (upper_z + wrist_z) * 0.5;
    pose[upper] = projected_bone(
        &rig.bones[upper],
        shoulder,
        elbow_pt,
        upper_across,
        upper_taper,
        upper_depth,
    );
    pose[lower] = projected_bone(
        &rig.bones[lower],
        elbow_pt,
        wrist_pt,
        lower_across,
        lower_taper,
        lower_depth,
    );

    // Project the palm in the same 3D space as the forearm (rather than normalizing the
    // foreshortened 2D forearm vector, which amplified angular velocity near `elev = 90 deg`).
    // This gives true 2.5D hand foreshortening during forward transit and buttery-smooth motion.
    let bind_bend = angle_between(base_lower, base_hand);
    let wrist_delta =
        old_hand.angle - old_lower.angle - (authored[hand].angle - authored[lower].angle);
    let hand_angle = (bind_bend + wrist_delta).clamp(-30.0f32.to_radians(), 30.0f32.to_radians());
    let hand_persp = (1.0 + (persp(wrist_z) - 1.0) * 0.65).clamp(1.0, 1.16);
    // Keep chest-heart fingertip meeting scale neutral (`1.0`) so left and right thumbs/index tips
    // touch accurately at the chest centerline.
    let heart_across = 1.00f32;
    let hand_across = hand_persp + (heart_across - hand_persp) * smooth(heart);
    let lower_2d_vec = sub(wrist_pt, elbow_pt);
    let lower_2d_len = length(lower_2d_vec).max(0.001);
    let lower_dir = mul(lower_2d_vec, 1.0 / lower_2d_len);
    // True 3D hand projection (no 2D renormalization across `elev = 90 deg` so tip velocity
    // stays completely smooth and foreshortens naturally alongside the forearm).
    let hand_3d_xy = rotate([lower_3[0] / lower_len, lower_3[1] / lower_len], hand_angle);
    let mut hand_offset = mul(hand_3d_xy, hand_len * hand_across);
    if heart > 0.0 {
        let hs = smooth(heart);
        let h_palm = rotate(lower_dir, hand_angle);
        // Rotate the palm in polar space (never vector-lerp down to up!) so the hand
        // preserves full organic length throughout the lift and converges cleanly at center.
        let target_v = [-side * 0.44, -1.];
        let target_dir = mul(target_v, 1.0 / length(target_v));
        let turn = angle_between(h_palm, target_dir);
        let start_len = length(hand_offset).max(1.0);
        let cur_len = start_len + (hand_len * hand_across - start_len) * hs;
        hand_offset = mul(rotate(h_palm, turn * hs), cur_len);
    }
    let hand_tip = add(wrist_pt, hand_offset);
    pose[hand] = projected_bone(
        &rig.bones[hand],
        wrist_pt,
        hand_tip,
        hand_across,
        0.0,
        wrist_z,
    );
    // The sagittal projection owns only the arm/elbow lift channels. Carry the
    // already solved torso, clavicle and secondary sway into the projected pose.
    let arm_delta = rig.bones[upper].driver.as_ref().map_or(0.0, |d| d.eval(a));
    let elbow_delta = rig.bones[lower].driver.as_ref().map_or(0.0, |d| d.eval(e));
    let follow = (old_upper.angle - authored[upper].angle - arm_delta) * (1.0-heart);
    let elbow_follow = (old_lower.angle - old_upper.angle
        - authored[lower].angle + authored[upper].angle - elbow_delta) * (1.0-heart);
    let turn_about = |b: &mut BoneTransform, pivot: Point, angle: f32| {
        b.head = add(pivot, rotate(sub(b.head, pivot), angle));
        b.tail = add(pivot, rotate(sub(b.tail, pivot), angle));
        b.angle += angle;
    };
    for id in [upper, lower, hand] {
        turn_about(&mut pose[id], shoulder, follow);
    }
    let elbow_pivot = pose[lower].head;
    for id in [lower, hand] {
        turn_about(&mut pose[id], elbow_pivot, elbow_follow);
    }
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
            let rest_vec = sub(b.tail, b.head);
            let rest_len = length(rest_vec).max(1e-4);
            let sc = old[i].scale;
            let tail = add(head, rotate(mul(rest_vec, sc[0]), angle));
            pose[i] = BoneTransform {
                rest_head: b.head,
                head,
                tail,
                angle,
                rest_axis: mul(rest_vec, 1.0 / rest_len),
                scale: sc,
                projection: None,
                linear: None,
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
