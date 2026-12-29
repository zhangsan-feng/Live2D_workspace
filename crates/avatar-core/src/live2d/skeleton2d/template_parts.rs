//! Part-specific 2D skeleton template builders (articulated arms, pendants, ribbons).
use std::f32::consts::PI;

use super::{core::*, spring::*};
use crate::live2d::{
    manifest::{PartBounds, PartMeta, RigManifest},
    roles::{PartRole, resolve_role},
};

pub(super) struct RigBuilder {
    pub rig: SkeletonRig,
    pub cw: f32,
    pub ch: f32,
}

impl RigBuilder {
    pub fn new(cw: f32, ch: f32) -> Self {
        Self {
            rig: SkeletonRig::default(),
            cw: cw.max(64.0),
            ch: ch.max(64.0),
        }
    }

    pub fn clamp_pt(&self, p: Point) -> Point {
        [
            if p[0].is_finite() {
                p[0].clamp(0.0, self.cw)
            } else {
                self.cw * 0.5
            },
            if p[1].is_finite() {
                p[1].clamp(0.0, self.ch)
            } else {
                self.ch * 0.5
            },
        ]
    }

    #[allow(clippy::too_many_arguments)]
    pub fn add_bone(
        &mut self,
        name: &str,
        parent: Option<usize>,
        head: Point,
        tail: Point,
        limit: f32,
        dynamic: bool,
        radius: f32,
    ) -> Option<usize> {
        if self.rig.bones.len() >= MAX_TREE_BONES {
            return None;
        }
        let h = self.clamp_pt(head);
        let mut t = self.clamp_pt(tail);
        if length(sub(t, h)) < 1.0 {
            let dy = if h[1] + 6.0 <= self.ch { 6.0 } else { -6.0 };
            t = [h[0], (h[1] + dy).clamp(0.0, self.ch)];
        }
        let lim = limit.clamp(0.05, PI);
        let mut bone = TreeBone::new(name.to_owned(), parent, h, t);
        bone.min_angle = -lim;
        bone.max_angle = lim;
        bone.dynamic = dynamic;
        bone.radius = radius.clamp(1.0, 200.0);
        let idx = self.rig.bones.len();
        self.rig.bones.push(bone);
        Some(idx)
    }

    #[allow(clippy::too_many_arguments)]
    pub fn add_chain(
        &mut self,
        base_name: &str,
        parent: Option<usize>,
        start: Point,
        end: Point,
        segments: usize,
        limit: f32,
        dynamic: bool,
        radius: f32,
    ) -> Vec<usize> {
        let segs = segments.max(1);
        let s = self.clamp_pt(start);
        let e = self.clamp_pt(end);
        let mut ids = Vec::with_capacity(segs);
        let mut cur_parent = parent;
        for i in 0..segs {
            let t0 = i as f32 / segs as f32;
            let t1 = (i + 1) as f32 / segs as f32;
            let p0 = add(s, mul(sub(e, s), t0));
            let p1 = add(s, mul(sub(e, s), t1));
            let label = if segs == 1 {
                base_name.to_owned()
            } else {
                format!("{base_name}{}", i + 1)
            };
            let Some(id) = self.add_bone(&label, cur_parent, p0, p1, limit, dynamic, radius) else {
                break;
            };
            ids.push(id);
            cur_parent = Some(id);
        }
        ids
    }

    pub fn add_collider(&mut self, bone: Option<usize>, center: Point, radius: f32) {
        if self.rig.colliders.len() >= MAX_COLLIDERS {
            return;
        }
        self.rig.colliders.push(CircleCollider {
            bone,
            center: self.clamp_pt(center),
            radius: radius.clamp(2.0, self.cw.min(self.ch) * 0.4),
        });
    }
}

pub(super) struct ArmBones {
    pub upper: usize,
    pub forearm: usize,
    pub hand: Option<usize>,
    pub sleeve_drape: Option<usize>,
    pub articulated: bool,
}

pub(super) fn is_forearm_part(id: &str) -> bool {
    id.contains("_forearm")
}

pub(super) fn is_hand_part(id: &str) -> bool {
    id.starts_with("hand_L") || id.starts_with("hand_R")
}

pub(super) fn is_sleeve_drape_part(id: &str) -> bool {
    id.contains("sleeve_drape")
}

pub(super) fn is_earring_part(id: &str) -> bool {
    id.starts_with("earring_")
}

pub(super) fn is_side_ribbon_part(id: &str, role: PartRole) -> bool {
    role == PartRole::Ribbon || (role != PartRole::WaistRibbon && id.starts_with("ribbon_"))
}

pub(super) fn valid_anchor(p: Point, cw: f32, ch: f32) -> bool {
    valid_point(p) && p[0] > 0.5 && p[1] > 0.5 && p[0] < cw - 0.5 && p[1] < ch - 0.5
}

pub(super) fn find_part_pivot<'a>(
    manifest: &'a RigManifest,
    mut pred: impl FnMut(&'a PartMeta, PartRole, i8) -> bool,
) -> Option<(&'a PartMeta, Point)> {
    for p in &manifest.parts {
        let res = resolve_role(
            &p.id,
            &p.group,
            p.role.as_deref(),
            p.side.as_deref(),
            p.role_as.as_deref(),
        );
        if pred(p, res.role, res.side) && valid_point(p.pivot) {
            return Some((p, p.pivot));
        }
    }
    None
}

pub(super) fn union_bounds(
    manifest: &RigManifest,
    mut pred: impl FnMut(PartRole, i8) -> bool,
) -> Option<PartBounds> {
    union_bounds_matching(manifest, |_, r, s| pred(r, s))
}

pub(super) fn union_bounds_matching<'a>(
    manifest: &'a RigManifest,
    mut pred: impl FnMut(&'a PartMeta, PartRole, i8) -> bool,
) -> Option<PartBounds> {
    let mut x0 = f32::INFINITY;
    let mut y0 = f32::INFINITY;
    let mut x1 = f32::NEG_INFINITY;
    let mut y1 = f32::NEG_INFINITY;
    for p in &manifest.parts {
        let res = resolve_role(
            &p.id,
            &p.group,
            p.role.as_deref(),
            p.side.as_deref(),
            p.role_as.as_deref(),
        );
        if !pred(p, res.role, res.side) {
            continue;
        }
        let b = p.bounds;
        if b.w <= 0.0 || b.h <= 0.0 {
            continue;
        }
        x0 = x0.min(b.x);
        y0 = y0.min(b.y);
        x1 = x1.max(b.x + b.w);
        y1 = y1.max(b.y + b.h);
    }
    (x0 < x1 && y0 < y1).then_some(PartBounds {
        x: x0,
        y: y0,
        w: (x1 - x0).max(1.0),
        h: (y1 - y0).max(1.0),
    })
}

#[allow(clippy::too_many_arguments)]
pub(super) fn build_arm_rig(
    b: &mut RigBuilder,
    manifest: &RigManifest,
    spine: Option<usize>,
    is_left: bool,
    shoulder_anchor: Option<Point>,
    bone_r: f32,
) -> Option<ArmBones> {
    let side_match = |s: i8| if is_left { s >= 0 } else { s < 0 };
    let is_down_arm = |p: &PartMeta| {
        crate::live2d::deformer::classify_arm_pose_part(&p.id, p.arm_pose.as_deref())
            .is_none_or(|(_, slot)| slot == crate::live2d::deformer::ArmPoseSlot::Down)
    };
    let arm_bounds = union_bounds_matching(manifest, |p, r, s| {
        r == PartRole::ArmLimb && side_match(s) && is_down_arm(p)
    })?;
    let dir = if is_left { -1.0f32 } else { 1.0f32 };
    let side_zh = if is_left { "左" } else { "右" };
    let param_arm = if is_left { "ParamArmL" } else { "ParamArmR" };
    let param_elbow = if is_left { "ParamElbowL" } else { "ParamElbowR" };
    let param_wrist = if is_left { "ParamWristL" } else { "ParamWristR" };

    let shoulder = shoulder_anchor
        .filter(|&p| valid_anchor(p, b.cw, b.ch))
        .unwrap_or_else(|| {
            [
                arm_bounds.x + arm_bounds.w * if is_left { 0.25 } else { 0.75 },
                arm_bounds.y + arm_bounds.h * 0.10,
            ]
        });

    let forearm_hit = find_part_pivot(manifest, |p, r, s| {
        r == PartRole::ArmLimb && side_match(s) && is_down_arm(p) && is_forearm_part(&p.id)
    });
    let hand_hit = find_part_pivot(manifest, |p, r, s| {
        r == PartRole::ArmLimb && side_match(s) && p.visible
            && matches!(p.id.as_str(), "hand_R" | "hand_L" | "hand_R_wrist" | "hand_L_wrist")
    })
    .or_else(|| find_part_pivot(manifest, |p, r, s| {
        r == PartRole::ArmLimb && side_match(s) && p.visible && super::hand_fingers::wrist_part(p)
    }))
    .or_else(|| find_part_pivot(manifest, |p, r, s| {
        r == PartRole::ArmLimb && side_match(s) && is_hand_part(&p.id) && super::hand_fingers::finger(p).is_none()
    }));

    if let Some((hand_part, wrist)) = hand_hit {
        let elbow = forearm_hit.map_or_else(|| add(shoulder, mul(sub(wrist, shoulder), 0.5)), |(_, elbow)| elbow);
        let mut hand_tip = [
            hand_part.bounds.x + hand_part.bounds.w * 0.5,
            (hand_part.bounds.y + hand_part.bounds.h * 0.92).max(wrist[1] + 24.0),
        ];
        // A tightly cropped wrist strip ends before the knuckles. Use the
        // longest base finger extent to estimate the hand's longitudinal axis.
        for part in &manifest.parts {
            if crate::live2d::motion::classify_hand_part(&part.id) == Some((is_left, 0))
                && super::hand_fingers::finger(part).is_some()
            {
                let b = part.bounds;
                let tip = [b.x + b.w * 0.5, b.y + b.h * 0.92];
                if tip[1] > hand_tip[1] {
                    hand_tip = tip;
                }
            }
        }
        let upper = b.add_bone(
            &format!("{side_zh}上臂"),
            spine,
            shoulder,
            elbow,
            2.1,
            false,
            bone_r * 1.1,
        )?;
        b.rig.bones[upper].min_angle = if is_left { -2.0 } else { -0.65 };
        b.rig.bones[upper].max_angle = if is_left { 0.65 } else { 2.0 };
        // Critically damped arm tracking (like remlab's `approach`): crisp,
        // smooth human joints without robotic wobble; secondary bounce lives
        // on sleeve drapes, hair, and cloth wake.
        b.rig.bones[upper].driver = Some(
            BoneParamDriver::new(param_arm, 1.22 * dir, -0.42 * dir)
                .with_spring(5.5, 0.96, 0.8),
        );

        let forearm = b.add_bone(
            &format!("{side_zh}前臂"),
            Some(upper),
            elbow,
            wrist,
            2.15,
            false,
            bone_r,
        )?;
        b.rig.bones[forearm].min_angle = if is_left { -2.15 } else { -1.45 };
        b.rig.bones[forearm].max_angle = if is_left { 1.45 } else { 2.15 };
        b.rig.bones[forearm].driver = Some(
            BoneParamDriver::new(param_elbow, 1.65 * dir, -1.35 * dir)
                .with_spring(6.0, 0.94, 0.9),
        );

        let hand = b.add_bone(
            &format!("{side_zh}手"),
            Some(forearm),
            wrist,
            hand_tip,
            1.1,
            false,
            bone_r * 0.8,
        )?;
        b.rig.bones[hand].driver = Some(
            BoneParamDriver::symmetric(param_wrist, 0.65 * dir)
                .with_spring(7.0, 0.90, 1.0),
        );

        let sleeve_drape = union_bounds_matching(manifest, |p, r, s| {
            r == PartRole::ArmLimb && side_match(s) && is_sleeve_drape_part(&p.id)
        })
        .and_then(|db| {
            let drape_head = find_part_pivot(manifest, |p, r, s| {
                r == PartRole::ArmLimb && side_match(s) && is_sleeve_drape_part(&p.id)
            })
            .map(|(_, p)| p)
            .unwrap_or([db.x + db.w * 0.5, db.y + db.h * 0.15]);
            let drape_tail = [db.x + db.w * 0.5, db.y + db.h * 0.94];
            let id = b.add_bone(
                &format!("{side_zh}袖纱"),
                Some(upper),
                drape_head,
                drape_tail,
                0.55,
                true,
                bone_r * 0.75,
            )?;
            b.rig.bones[id].spring = BoneSpringParams::cloth(0.5, 14.0);
            Some(id)
        });

        return Some(ArmBones {
            upper,
            forearm,
            hand: Some(hand),
            sleeve_drape,
            articulated: forearm_hit.is_some(),
        });
    }

    // Unsplit arm+hand fallback (no separate `hand_*` layer): trace shoulder -> elbow -> wrist -> tip
    // along the arm diagonal so the forearm bends cleanly and the hand can flex at the wrist.
    let arm_pivot = find_part_pivot(manifest, |p, r, s| {
        r == PartRole::ArmLimb && side_match(s) && is_down_arm(p)
    })
        .map(|(_, p)| p)
        .filter(|&p| valid_anchor(p, b.cw, b.ch));
    let unsplit_shoulder = arm_pivot.unwrap_or(shoulder);
    let u_shoulder = ((unsplit_shoulder[0] - arm_bounds.x) / arm_bounds.w.max(1.0)).clamp(0.05, 0.95);
    let u_tip = if arm_bounds.w / arm_bounds.h.max(1.0) > 0.30 {
        (1.0 - u_shoulder).clamp(0.12, 0.88)
    } else if is_left {
        0.58
    } else {
        0.42
    };
    let end = [
        arm_bounds.x + arm_bounds.w * u_tip,
        arm_bounds.y + arm_bounds.h * 0.96,
    ];
    let elbow = add(unsplit_shoulder, mul(sub(end, unsplit_shoulder), 0.44));
    let wrist = add(unsplit_shoulder, mul(sub(end, unsplit_shoulder), 0.78));

    let upper = b.add_bone(
        &format!("{side_zh}臂1"),
        spine,
        unsplit_shoulder,
        elbow,
        1.9,
        false,
        bone_r,
    )?;
    b.rig.bones[upper].driver = Some(
        BoneParamDriver::new(param_arm, 0.85 * dir, -0.35 * dir).with_spring(5.5, 0.96, 0.8),
    );
    let forearm = b.add_bone(
        &format!("{side_zh}臂2"),
        Some(upper),
        elbow,
        wrist,
        1.9,
        false,
        bone_r * 0.92,
    )?;
    b.rig.bones[forearm].driver = Some(
        BoneParamDriver::new(param_elbow, 1.25 * dir, -0.85 * dir).with_spring(6.0, 0.94, 0.9),
    );
    let hand = b.add_bone(
        &format!("{side_zh}手"),
        Some(forearm),
        wrist,
        end,
        1.1,
        false,
        bone_r * 0.78,
    );
    if let Some(h) = hand {
        b.rig.bones[h].driver = Some(
            BoneParamDriver::symmetric(param_wrist, 0.65 * dir).with_spring(7.0, 0.90, 1.0),
        );
    }
    Some(ArmBones {
        upper,
        forearm,
        hand,
        sleeve_drape: None,
        articulated: false,
    })
}

pub(super) fn build_pendant_chain(
    b: &mut RigBuilder,
    manifest: &RigManifest,
    head_bone: usize,
    name: &str,
    bone_r: f32,
    mut pred: impl FnMut(&PartMeta, PartRole, i8) -> bool,
) -> Option<Vec<usize>> {
    let pb = union_bounds_matching(manifest, |p, r, s| pred(p, r, s))?;
    let start = find_part_pivot(manifest, |p, r, s| pred(p, r, s))
        .map(|(_, p)| p)
        .filter(|&p| valid_anchor(p, b.cw, b.ch))
        .unwrap_or([pb.x + pb.w * 0.5, pb.y + pb.h * 0.08]);
    let end = [start[0], (pb.y + pb.h * 0.95).max(start[1] + 16.0)];
    let ids = b.add_chain(name, Some(head_bone), start, end, 1, 0.42, true, bone_r * 0.7);
    for &id in &ids {
        b.rig.bones[id].spring = BoneSpringParams::pendant();
    }
    Some(ids)
}
