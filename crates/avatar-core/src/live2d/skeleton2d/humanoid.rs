//! Enriches a 2D humanoid shared skeleton with full anatomical Spine 2D joints:
//! `根骨(骨盆) -> 腰椎 -> 胸椎 -> 颈部 -> 头部 -> 头顶`,
//! `胸椎 -> 左/右锁骨 -> 左/右上臂 -> 前臂 -> 手 -> 指尖`,
//! `根骨 -> 左/右髋 -> 左/右大腿 -> 小腿 -> 脚 -> 脚尖`.
//!
//! All newly inserted joints are appended without renumbering existing bone indices,
//! preserving every authored `LayerSkin` weight table and parent index cleanly.
use super::{core::*, legs::is_leg_bone_name, spring::BoneParamDriver};
use crate::live2d::{
    manifest::PartMeta,
    roles::{PartRole, resolve_role},
};

/// Returns true when a bone belongs to the core anatomical humanoid skeleton
/// (spine, head, clavicles, arms, hands, hips, legs, feet).
pub fn is_humanoid_bone_name(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    is_leg_bone_name(name)
        || name.contains("根骨")
        || name.contains("骨盆")
        || name.contains("腰椎")
        || name.contains("胸椎")
        || name.contains("颈")
        || name.contains("头")
        || name.contains("锁骨")
        || name.contains("肩")
        || name.contains("髋")
        || name.contains("臂")
        || name.contains("手")
        || name.contains("指")
        || lower.contains("pelvis")
        || lower.contains("waist")
        || lower.contains("spine")
        || lower.contains("chest")
        || lower.contains("neck")
        || lower.contains("head")
        || lower.contains("clavicle")
        || lower.contains("shoulder")
        || lower.contains("hip")
        || lower.contains("arm")
        || lower.contains("hand")
        || lower.contains("toe")
}

fn has_bone_named(rig: &SkeletonRig, needle: &str) -> bool {
    rig.bones.iter().any(|b| b.name == needle)
}

fn find_bone_by_driver(rig: &SkeletonRig, param: &str) -> Option<usize> {
    rig.bones
        .iter()
        .position(|b| b.driver.as_ref().is_some_and(|d| d.param == param))
}

fn push_joint(
    rig: &mut SkeletonRig,
    name: &str,
    parent: usize,
    head: Point,
    tail: Point,
    limit: f32,
    radius: f32,
) -> Option<usize> {
    if rig.bones.len() >= MAX_TREE_BONES
        || !valid_point(head)
        || !valid_point(tail)
        || length(sub(tail, head)) < 1.5
    {
        return None;
    }
    let mut bone = TreeBone::new(name.to_owned(), Some(parent), head, tail);
    bone.min_angle = -limit;
    bone.max_angle = limit;
    bone.dynamic = false;
    bone.radius = radius.clamp(2.0, 36.0);
    let idx = rig.bones.len();
    rig.bones.push(bone);
    Some(idx)
}

/// Inserts missing anatomical joints (waist, head crown, left/right clavicles,
/// left/right hip connectors, fingertips, and toe tips) into any full-body 2D rig.
/// Safe and idempotent to call on both newly generated and legacy bundled rigs.
pub fn enrich_humanoid_bones(rig: &mut SkeletonRig, parts: &[PartMeta]) {
    let Some(root) = super::find_body_root(rig) else {
        return;
    };
    let base_r = rig.bones[root].radius.clamp(3.0, 20.0);

    // 1. Insert mid-waist (`腰椎`) between `根骨` and `胸椎` so the spine forms a 3-bone S-curve.
    let spine_idx = rig.bones.iter().position(|b| {
        b.parent == Some(root) && !b.dynamic && (b.name == "胸椎" || b.tail[1] < b.head[1])
    });
    if let Some(spine) = spine_idx
        && !has_bone_named(rig, "腰椎")
    {
        let root_head = rig.bones[root].head;
        let spine_head = rig.bones[spine].head;
        let mut mid = add(root_head, mul(sub(spine_head, root_head), 0.48));
        // On clothed full-body art the skirt waistband is a useful waist
        // landmark; never confuse it with the actual lower hip joint.
        let span = root_head[1] - spine_head[1];
        if span > 16.0 {
            if let Some(y) = parts
                .iter()
                .filter_map(|p| {
                    let role = resolve_role(
                        &p.id,
                        &p.group,
                        p.role.as_deref(),
                        p.side.as_deref(),
                        p.role_as.as_deref(),
                    )
                    .role;
                    (role == PartRole::SkirtPleated
                        && p.bounds.h > 0.0
                        && p.bounds.y > spine_head[1] + span * 0.15
                        && p.bounds.y < root_head[1] - span * 0.15)
                        .then_some(p.bounds.y)
                })
                .min_by(|a, b| a.total_cmp(b))
            {
                let t = (root_head[1] - y) / span;
                mid = add(root_head, mul(sub(spine_head, root_head), t));
            }
        }
        if length(sub(mid, root_head)) >= 8.0 && length(sub(spine_head, mid)) >= 8.0 {
            if let Some(waist) = push_joint(rig, "腰椎", root, mid, spine_head, 0.55, base_r * 0.95)
            {
                rig.bones[root].tail = mid;
                rig.bones[spine].parent = Some(waist);
                super::torso_skin::bind_waist_skin(rig, parts, root, waist, spine);
            }
        }
    }

    // Resolve upper chest bone (`胸椎`) for clavicles.
    let chest_idx = rig
        .bones
        .iter()
        .position(|b| b.name == "胸椎")
        .or(spine_idx);

    // 2. Add crown node (`头顶`) atop `头部` for clear head-top orientation.
    if let Some(head_idx) = rig
        .bones
        .iter()
        .position(|b| b.anchor == BoneAnchor::Head || b.name == "头部")
        && !has_bone_named(rig, "头顶")
    {
        let h = rig.bones[head_idx].head;
        let t = rig.bones[head_idx].tail;
        let mid = add(h, mul(sub(t, h), 0.58));
        if length(sub(t, mid)) >= 12.0 {
            rig.bones[head_idx].tail = mid;
            let _ = push_joint(rig, "头顶", head_idx, mid, t, 0.35, base_r * 0.72);
        }
    }

    // 3. Insert left/right clavicles (`左锁骨`, `右锁骨`) connecting upper chest to shoulders,
    //    with subtle breathing shoulder lift.
    if let Some(chest) = chest_idx {
        let chest_head = rig.bones[chest].head;
        let chest_tail = rig.bones[chest].tail;
        let torso_h = (rig.bones[root].head[1] - chest_tail[1])
            .abs()
            .clamp(120.0, 700.0);
        for (side_zh, param, sign) in [("左", "ParamArmL", 1.0f32), ("右", "ParamArmR", -1.0f32)]
        {
            let clav_name = format!("{side_zh}锁骨");
            if has_bone_named(rig, &clav_name) {
                continue;
            }
            let Some(upper) = find_bone_by_driver(rig, param) else {
                continue;
            };
            let shoulder = rig.bones[upper].head;
            let sternal_y = shoulder[1].clamp(chest_tail[1], chest_head[1]);
            let sternal = [chest_tail[0], sternal_y];
            if let Some(clav) = push_joint(
                rig,
                &clav_name,
                chest,
                sternal,
                shoulder,
                0.32,
                base_r * 0.78,
            ) {
                rig.bones[clav].driver = Some(
                    BoneParamDriver::symmetric("ParamBreath", -0.022 * sign)
                        .with_translation(0.0, -0.012 * torso_h),
                );
                rig.bones[upper].parent = Some(clav);
            }
        }
    }

    // 4. Add fingertip extension (`左指尖`, `右指尖`) if the hand bone has no finger children.
    for (side_zh, wrist_param) in [("左", "ParamWristL"), ("右", "ParamWristR")] {
        let tip_name = format!("{side_zh}指尖");
        if has_bone_named(rig, &tip_name) {
            continue;
        }
        let Some(hand) = find_bone_by_driver(rig, wrist_param) else {
            continue;
        };
        let has_child = rig.bones.iter().any(|b| b.parent == Some(hand));
        if has_child {
            continue;
        }
        let h = rig.bones[hand].head;
        let t = rig.bones[hand].tail;
        let mid = add(h, mul(sub(t, h), 0.56));
        if length(sub(t, mid)) >= 10.0 {
            rig.bones[hand].tail = mid;
            let _ = push_joint(rig, &tip_name, hand, mid, t, 0.75, base_r * 0.55);
        }
    }

    // 5. Insert left/right hip connectors (`左髋`, `右髋`) between `根骨` and `左/右大腿`,
    //    and toe extensions (`左脚尖`, `右脚尖`) on `左/右脚`.
    let root_head = rig.bones[root].head;
    for side_zh in ["左", "右"] {
        let hip_name = format!("{side_zh}髋");
        let thigh_name = format!("{side_zh}大腿");
        if !has_bone_named(rig, &hip_name)
            && let Some(thigh) = rig.bones.iter().position(|b| b.name == thigh_name)
        {
            let thigh_head = rig.bones[thigh].head;
            if let Some(hip) = push_joint(
                rig,
                &hip_name,
                root,
                root_head,
                thigh_head,
                0.28,
                base_r * 0.80,
            ) {
                rig.bones[thigh].parent = Some(hip);
            }
        }

        let toe_name = format!("{side_zh}脚尖");
        let foot_name = format!("{side_zh}脚");
        if !has_bone_named(rig, &toe_name)
            && let Some(foot) = rig.bones.iter().position(|b| b.name == foot_name)
        {
            let fh = rig.bones[foot].head;
            let ft = rig.bones[foot].tail;
            let mid = add(fh, mul(sub(ft, fh), 0.58));
            if length(sub(ft, mid)) >= 10.0 {
                rig.bones[foot].tail = mid;
                let _ = push_joint(rig, &toe_name, foot, mid, ft, 0.45, base_r * 0.62);
            }
        }
    }
}
