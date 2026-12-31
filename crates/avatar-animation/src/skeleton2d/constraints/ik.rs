//! Analytical 1-bone and 2-bone IK with bend direction, softness, stretch/compress,
//! and volume-preserving scale (ported from `zipzi-eval/src/constraints.rs`),
//! plus CCD fallback for chains longer than 2 bones.
use super::LocalPose;
use avatar_core::live2d::skeleton2d::*;

fn apply_stretch(scale: &mut Point, factor: f32, mode: ScaleYMode) {
    let f = factor.clamp(0.25, 3.0);
    scale[0] *= f;
    match mode {
        ScaleYMode::None => {}
        ScaleYMode::Uniform => scale[1] *= f,
        ScaleYMode::Volume => {
            scale[1] /= if f < 0.7 {
                0.25 + 0.642857 * f
            } else {
                f
            };
        }
    }
}

/// Analytical 1-bone IK (aim + optional stretch/compress with `ScaleYMode`).
pub(super) fn ik_one(
    local: &mut LocalPose,
    rig: &SkeletonRig,
    pose: &mut SkeletonPose,
    bone: usize,
    goal: Point,
    mix: f32,
    stretch: bool,
    compress: bool,
    scale_y: ScaleYMode,
) {
    let p = pose[bone];
    let from = sub(p.tail, p.head);
    let to = sub(goal, p.head);
    let parent = rig.bones[bone].parent.map(|pi| pose[pi]);
    let from_local = parent.map_or(from, |par| par.inverse_vector(from));
    let to_local = parent.map_or(to, |par| par.inverse_vector(to));
    if length(from_local) <= 1e-4 || length(to_local) <= 1e-4 {
        return;
    }
    let delta = angle_between(from_local, to_local) * mix;
    local.angles[bone] = rig.bones[bone].clamp(local.angles[bone] + delta);

    let rest_len = length(sub(rig.bones[bone].tail, rig.bones[bone].head)).max(1e-4);
    let current_len = rest_len * local.scales[bone][0].abs();
    let dist = length(to_local);
    if current_len > 1e-4 && ((dist > current_len && stretch) || (dist < current_len && compress)) {
        let factor = 1.0 + (dist / current_len - 1.0) * mix;
        apply_stretch(&mut local.scales[bone], factor, scale_y);
    }
    local.publish(rig, pose);
}

/// Analytical 2-bone IK with bend direction, softness cushion, and stretch (ported from `zipzi-eval`).
#[allow(clippy::too_many_arguments)]
pub(super) fn ik_two(
    local: &mut LocalPose,
    rig: &SkeletonRig,
    pose: &mut SkeletonPose,
    upper: usize,
    lower: usize,
    goal: Point,
    mix: f32,
    bend_positive: bool,
    softness: f32,
    stretch: bool,
    scale_y: ScaleYMode,
) {
    let grandparent = rig.bones[upper].parent.map(|pi| pose[pi]);
    let inv_gp = |v: Point| grandparent.map_or(v, |gp| gp.inverse_vector(v));

    let origin = pose[upper].head;
    let elbow = pose[lower].head;
    let tip = pose[lower].tail;

    let upper_vec = inv_gp(sub(elbow, origin));
    let lower_vec = inv_gp(sub(tip, elbow));
    let target_vec = inv_gp(sub(goal, origin));

    let l1 = length(upper_vec);
    let l2 = length(lower_vec);
    if l1 <= 1e-4 {
        ik_one(local, rig, pose, upper, goal, mix, stretch, false, ScaleYMode::None);
        return;
    }
    if l2 <= 1e-4 {
        ik_one(local, rig, pose, upper, goal, mix, stretch, false, scale_y);
        return;
    }

    let mut r = length(target_vec);
    if r <= 1e-4 {
        return;
    }

    // Softness cushions approach to full extension without sudden snapping (exact zipzi-eval formula).
    let soft = softness.max(0.0);
    if soft > 0.0 {
        let excess = r - l1 - l2 + soft;
        if excess > 0.0 {
            let t = (excess / (2.0 * soft)).min(1.0);
            r -= excess - soft * (1.0 - (1.0 - t) * (1.0 - t));
        }
    }

    if stretch && r > l1 + l2 {
        let factor = 1.0 + mix * (r / (l1 + l2) - 1.0);
        apply_stretch(&mut local.scales[upper], factor, scale_y);
    }

    let denom = (2.0 * l1 * l2).max(1e-6);
    let cos_bend = ((r * r - l1 * l1 - l2 * l2) / denom).clamp(-1.0, 1.0);
    let bend_sign = if bend_positive { 1.0 } else { -1.0 };
    let desired_bend = bend_sign * cos_bend.acos();

    // Angle from upper_vec to desired upper direction in grandparent space.
    let target_ang = target_vec[1].atan2(target_vec[0]);
    let upper_cur_ang = upper_vec[1].atan2(upper_vec[0]);
    let alpha = (l2 * desired_bend.sin()).atan2(l1 + l2 * desired_bend.cos());
    let desired_upper_ang = target_ang - alpha;
    let d_upper = wrap_rad(desired_upper_ang - upper_cur_ang);

    // Current bend angle between upper_vec and lower_vec in grandparent space.
    let lower_cur_ang = lower_vec[1].atan2(lower_vec[0]);
    let cur_bend = wrap_rad(lower_cur_ang - upper_cur_ang);
    let d_lower = wrap_rad(desired_bend - cur_bend);

    local.angles[upper] = rig.bones[upper].clamp(local.angles[upper] + d_upper * mix);
    local.angles[lower] = rig.bones[lower].clamp(local.angles[lower] + d_lower * mix);
    local.publish(rig, pose);
}

/// CCD fallback for multi-bone IK chains with `chain > 2`.
pub(super) fn ik_ccd(
    local: &mut LocalPose,
    rig: &SkeletonRig,
    pose: &mut SkeletonPose,
    effector: usize,
    goal: Point,
    chain: usize,
    mix: f32,
) {
    let prior = local.angles.clone();
    for iteration in 0..16 {
        if length(sub(pose[effector].tail, goal)) < 0.25 {
            break;
        }
        if iteration == 0 && chain > 1 {
            let p = pose[effector];
            let from = sub(p.tail, p.head);
            let to = sub(goal, p.head);
            if length(to) < length(from) && angle_between(from, to).abs() < 1e-5 {
                let bone = &rig.bones[effector];
                let old = local.angles[effector];
                let bend = bone.clamp(old + 0.12);
                local.angles[effector] = if bend == old {
                    bone.clamp(old - 0.12)
                } else {
                    bend
                };
                local.publish(rig, pose);
            }
        }
        let mut current = Some(effector);
        for _ in 0..chain {
            let Some(i) = current else {
                break;
            };
            let origin = pose[i].head;
            local.turn_toward(
                rig,
                pose,
                i,
                sub(pose[effector].tail, origin),
                sub(goal, origin),
                1.0,
            );
            current = rig.bones[i].parent;
        }
    }
    for (i, previous) in prior.into_iter().enumerate() {
        local.angles[i] = rig.bones[i].clamp(previous + (local.angles[i] - previous) * mix);
    }
    local.publish(rig, pose);
}
