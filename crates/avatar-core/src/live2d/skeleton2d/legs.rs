//! Automatic anatomical leg-bone builder (`左/右大腿`, `左/右小腿`, `左/右脚`) for full-body 2D rigs.
use super::{core::*, template_parts::valid_anchor, weights::auto_skin_for_bones};
use crate::live2d::{
    manifest::{PartBounds, PartMeta},
    roles::{PartRole, resolve_role},
};

/// Returns true when a bone name identifies a lower-limb bone (thigh, shin/calf, or foot).
pub fn is_leg_bone_name(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    name.contains("大腿")
        || name.contains("小腿")
        || name.contains("脚")
        || name.contains("腿")
        || lower.contains("thigh")
        || lower.contains("shin")
        || lower.contains("calf")
        || lower.contains("foot")
        || lower.contains("leg")
}

fn is_foot_part(id: &str) -> bool {
    let lower = id.to_ascii_lowercase();
    lower.contains("boot")
        || lower.contains("shoe")
        || lower.contains("foot")
        || lower.contains("heel")
        || lower.contains("sock")
}

fn is_leg_part(part: &PartMeta, role: PartRole) -> bool {
    if role != PartRole::LowerBody {
        return false;
    }
    let lower = part.id.to_ascii_lowercase();
    !lower.contains("waist")
        && !lower.contains("belt")
        && !lower.contains("skirt")
        && !lower.contains("ribbon")
}

fn union_rect(a: Option<PartBounds>, b: PartBounds) -> Option<PartBounds> {
    if b.w <= 0.0 || b.h <= 0.0 || !b.x.is_finite() || !b.y.is_finite() {
        return a;
    }
    Some(match a {
        None => b,
        Some(prev) => {
            let x0 = prev.x.min(b.x);
            let y0 = prev.y.min(b.y);
            let x1 = (prev.x + prev.w).max(b.x + b.w);
            let y1 = (prev.y + prev.h).max(b.y + b.h);
            PartBounds {
                x: x0,
                y: y0,
                w: (x1 - x0).max(1.0),
                h: (y1 - y0).max(1.0),
            }
        }
    })
}

/// Use the proximal leg piece (not a shoe, skirt or downstream shin piece).
/// A valid upper-leg pivot carries more anatomical information than its rectangle.
fn upper_leg_anchor(parts: &[PartMeta], center: f32, left: bool) -> Option<Point> {
    parts
        .iter()
        .filter_map(|p| {
            let r = resolve_role(
                &p.id,
                &p.group,
                p.role.as_deref(),
                p.side.as_deref(),
                p.role_as.as_deref(),
            );
            let b = p.bounds;
            let cx = b.x + b.w * 0.5;
            let side = if r.side != 0 {
                r.side > 0
            } else {
                cx >= center
            };
            if !is_leg_part(p, r.role)
                || is_foot_part(&p.id)
                || side != left
                || b.w <= 0.0
                || b.h <= 0.0
            {
                return None;
            }
            let pivot = p.pivot;
            let point = if valid_point(pivot)
                && (b.x..=b.x + b.w).contains(&pivot[0])
                && (b.y..=b.y + b.h * 0.28).contains(&pivot[1])
            {
                pivot
            } else {
                [cx, b.y + b.h * 0.07]
            };
            Some((b.y, point))
        })
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .map(|(_, p)| p)
}

fn push_leg_bone(
    rig: &mut SkeletonRig,
    name: String,
    parent: usize,
    head: Point,
    tail: Point,
    limit: f32,
    radius: f32,
) -> Option<usize> {
    if rig.bones.len() >= MAX_TREE_BONES || !valid_point(head) || !valid_point(tail) {
        return None;
    }
    let mut bone = TreeBone::new(name, Some(parent), head, tail);
    bone.min_angle = -limit;
    bone.max_angle = limit;
    bone.dynamic = false;
    bone.radius = radius.clamp(2.0, 48.0);
    let idx = rig.bones.len();
    rig.bones.push(bone);
    Some(idx)
}

/// Ensures full-body humanoid rigs (containing `根骨` and lower-body leg parts) have
/// anatomical left/right leg chains (`左/右大腿`, `左/右小腿`, `左/右脚`) parented to `根骨`.
/// Existing rigs that already define leg bones or arm-only rigs are left untouched.
pub fn ensure_leg_bones(rig: &mut SkeletonRig, parts: &[PartMeta]) {
    if rig.bones.is_empty() || rig.bones.iter().any(|b| is_leg_bone_name(&b.name)) {
        return;
    }
    let Some(root) = super::find_body_root(rig) else {
        return;
    };
    // The skirt top is the waist, not the hip. Locate the anatomical pelvis
    // from upper-leg artwork pivots before building the leg branches.
    let hips: Vec<Point> = [true, false]
        .into_iter()
        .filter_map(|left| upper_leg_anchor(parts, rig.bones[root].head[0], left))
        .collect();
    if hips.len() == 2 {
        let pelvis = mul(add(hips[0], hips[1]), 0.5);
        let old = rig.bones[root].head;
        // Only correct a root above the actual hip region; retain close authored roots.
        if pelvis[1] > old[1] + length(sub(old, rig.bones[root].tail)) * 0.35 {
            rig.bones[root].head = pelvis;
        }
    }
    let root_head = rig.bones[root].head;
    let root_tail = rig.bones[root].tail;
    let torso_span = length(sub(root_head, root_tail)).max(40.0);
    let bone_r = (rig.bones[root].radius * 0.85).clamp(4.0, 24.0);

    // Estimate canvas extent from parts so anchors stay safely inside bounds.
    let mut max_x = root_head[0] * 2.0;
    let mut max_y = root_head[1] + torso_span * 2.0;
    for p in parts {
        if p.bounds.w > 0.0 && p.bounds.h > 0.0 {
            max_x = max_x.max(p.bounds.x + p.bounds.w);
            max_y = max_y.max(p.bounds.y + p.bounds.h);
        }
    }

    for is_left in [true, false] {
        let mut all_bounds: Option<PartBounds> = None;
        let mut foot_bounds: Option<PartBounds> = None;
        let mut side_parts: Vec<(&PartMeta, PartBounds)> = Vec::new();
        for part in parts {
            let res = resolve_role(
                &part.id,
                &part.group,
                part.role.as_deref(),
                part.side.as_deref(),
                part.role_as.as_deref(),
            );
            if !is_leg_part(part, res.role) {
                continue;
            }
            let matches_side = if res.side != 0 {
                (res.side > 0) == is_left
            } else {
                let cx = part.bounds.x + part.bounds.w * 0.5;
                (cx >= root_head[0]) == is_left
            };
            if !matches_side {
                continue;
            }
            all_bounds = union_rect(all_bounds, part.bounds);
            if is_foot_part(&part.id) {
                foot_bounds = union_rect(foot_bounds, part.bounds);
            }
            side_parts.push((part, part.bounds));
        }

        let Some(lb) = all_bounds else {
            continue;
        };
        let foot_bottom = (lb.y + lb.h - 10.0).min(max_y - 4.0);
        let hip_anchor = upper_leg_anchor(parts, root_head[0], is_left);
        let hip_y = hip_anchor.map_or(lb.y + lb.h * 0.06, |p| p[1]);
        let span = foot_bottom - hip_y;
        if span < 90.0 {
            continue;
        }

        let sign = if is_left { 1.0f32 } else { -1.0f32 };
        let leg_cx = lb.x + lb.w * 0.5;
        let min_hip_offset = (torso_span * 0.26).clamp(24.0, 95.0);
        let hip_x = hip_anchor.map_or_else(
            || {
                if (leg_cx - root_head[0]) * sign < min_hip_offset {
                    root_head[0] + sign * min_hip_offset
                } else {
                    leg_cx
                }
            },
            |p| p[0],
        );

        let (ankle_x, ankle_y) = if let Some(fb) = foot_bounds {
            let ax = fb.x + fb.w * 0.5;
            let ay = (fb.y + fb.h * 0.55).clamp(hip_y + span * 0.65, hip_y + span * 0.93);
            (ax, ay)
        } else {
            (leg_cx, hip_y + span * 0.88)
        };
        let knee_x = (hip_x + ankle_x) * 0.5;
        let knee_y = hip_y + (ankle_y - hip_y) * 0.50;
        let toe_x = (ankle_x + sign * (lb.w * 0.08).clamp(6.0, 18.0)).clamp(4.0, max_x - 4.0);

        let hip = [hip_x.clamp(4.0, max_x - 4.0), hip_y];
        let knee = [knee_x.clamp(4.0, max_x - 4.0), knee_y];
        let ankle = [ankle_x.clamp(4.0, max_x - 4.0), ankle_y];
        let toe = [toe_x, foot_bottom];
        if !valid_anchor(hip, max_x, max_y) || !valid_anchor(toe, max_x, max_y) {
            continue;
        }

        let prefix = if is_left { "左" } else { "右" };
        let Some(thigh) =
            push_leg_bone(rig, format!("{prefix}大腿"), root, hip, knee, 0.85, bone_r)
        else {
            continue;
        };
        let Some(shin) = push_leg_bone(
            rig,
            format!("{prefix}小腿"),
            thigh,
            knee,
            ankle,
            1.10,
            bone_r * 0.9,
        ) else {
            continue;
        };
        let foot = push_leg_bone(
            rig,
            format!("{prefix}脚"),
            shin,
            ankle,
            toe,
            0.55,
            bone_r * 0.8,
        );

        let mut chain = vec![thigh, shin];
        if let Some(f) = foot {
            chain.push(f);
        }
        for (part, b) in side_parts {
            // Only replace missing or default rigid-root bindings so manual weight paints stay intact.
            let should_bind = match rig.layers.get(&part.id) {
                None => true,
                Some(skin) => skin
                    .points
                    .iter()
                    .all(|pt| pt.iter().all(|w| w.weight == 0.0 || w.bone == root)),
            };
            if should_bind {
                let skin = auto_skin_for_bones(rig, [b.x, b.y, b.w, b.h], &chain);
                rig.layers.insert(part.id.clone(), skin);
            }
        }
    }
}
