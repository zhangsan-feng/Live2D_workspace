//! Multi-chain hair/skirt cloth grids, articulated leg builders, and optional eye-pupil bone helper.
use super::{core::*, spring::*, template_parts::*};
use crate::live2d::{
    manifest::{PartBounds, RigManifest},
    roles::PartRole,
};

pub(super) struct MultiBranch {
    pub left: Vec<usize>,
    pub right: Vec<usize>,
    pub all: Vec<usize>,
}

impl MultiBranch {
    pub fn for_side(&self, side: i8) -> &[usize] {
        if side > 0 && !self.left.is_empty() {
            &self.left
        } else if side < 0 && !self.right.is_empty() {
            &self.right
        } else {
            &self.all
        }
    }
}

#[allow(dead_code)]
pub(super) struct LegBones {
    pub thigh: usize,
    pub calf: usize,
    pub foot: Option<usize>,
}

#[allow(dead_code)]
impl LegBones {
    pub fn chain(&self) -> Vec<usize> {
        let mut out = vec![self.thigh, self.calf];
        if let Some(f) = self.foot {
            out.push(f);
        }
        out
    }
}

pub(super) fn apply_chain_springs(
    rig: &mut SkeletonRig,
    ids: &[usize],
    mut make: impl FnMut(f32) -> BoneSpringParams,
) {
    let denom = (ids.len().saturating_sub(1)).max(1) as f32;
    for (idx, &id) in ids.iter().enumerate() {
        let t = idx as f32 / denom;
        rig.bones[id].spring = make(t);
    }
}

/// Builds 3 parallel cascading chains for wide back hair (left/center/right) so wide
/// hair fans and ripples organically instead of rotating as one rigid slab.
pub(super) fn build_back_hair_chains(
    b: &mut RigBuilder,
    hb: PartBounds,
    head_bone: usize,
    head_h: f32,
    bone_r: f32,
) -> MultiBranch {
    let top_y = hb.y + hb.h * 0.10;
    let bot_y = hb.y + hb.h * 0.95;
    if hb.w > head_h * 1.15 {
        let specs = [
            ("后发左", 0.26, 0.22, 0.94, 1.08),
            ("后发中", 0.50, 0.50, 1.04, 0.96),
            ("后发右", 0.74, 0.78, 0.94, 1.08),
        ];
        let mut cols = [Vec::new(), Vec::new(), Vec::new()];
        for (slot, (label, tx, bx, stiff_mul, inertia_mul)) in specs.into_iter().enumerate() {
            let start = [hb.x + hb.w * tx, top_y];
            let end = [hb.x + hb.w * bx, bot_y];
            let ids = b.add_chain(label, Some(head_bone), start, end, 3, 0.38, true, bone_r * 1.1);
            apply_chain_springs(&mut b.rig, &ids, |t| {
                let mut sp = BoneSpringParams::hair_strand(t);
                sp.stiffness = (sp.stiffness * stiff_mul).clamp(1.0, 120.0);
                sp.inertia = (sp.inertia * inertia_mul).clamp(0.0, 4.0);
                sp
            });
            cols[slot] = ids;
        }
        let mut all = Vec::with_capacity(cols[0].len() + cols[1].len() + cols[2].len());
        all.extend_from_slice(&cols[0]);
        all.extend_from_slice(&cols[1]);
        all.extend_from_slice(&cols[2]);
        let [left, _center, right] = cols;
        MultiBranch {
            left,
            right,
            all,
        }
    } else {
        let start = [hb.x + hb.w * 0.5, top_y];
        let end = [hb.x + hb.w * 0.5, bot_y];
        let all = b.add_chain("后发", Some(head_bone), start, end, 3, 0.35, true, bone_r * 1.2);
        apply_chain_springs(&mut b.rig, &all, BoneSpringParams::hair_strand);
        MultiBranch {
            left: Vec::new(),
            right: Vec::new(),
            all,
        }
    }
}

/// Builds a 3-chain fan (left/center/right) for wide skirts so cloth flares and
/// ripples across the hem instead of shearing as a single rigid stick.
pub(super) fn build_skirt_chains(
    b: &mut RigBuilder,
    sb: PartBounds,
    root: usize,
    head_h: f32,
    bone_r: f32,
) -> MultiBranch {
    let top_y = sb.y + sb.h * 0.06;
    let bot_y = sb.y + sb.h * 0.94;
    if sb.w > head_h * 1.15 {
        let specs = [
            ("裙摆左", 0.32, 0.22, 0.92, 1.12),
            ("裙摆中", 0.50, 0.50, 1.05, 0.95),
            ("裙摆右", 0.68, 0.78, 0.92, 1.12),
        ];
        let mut cols = [Vec::new(), Vec::new(), Vec::new()];
        for (slot, (label, tx, bx, stiff_mul, inertia_mul)) in specs.into_iter().enumerate() {
            let start = [sb.x + sb.w * tx, top_y];
            let end = [sb.x + sb.w * bx, bot_y];
            let ids = b.add_chain(label, Some(root), start, end, 2, 0.34, true, bone_r * 1.2);
            apply_chain_springs(&mut b.rig, &ids, |t| {
                let mut sp = BoneSpringParams::cloth(t, 8.0);
                sp.stiffness = (sp.stiffness * stiff_mul).clamp(1.0, 120.0);
                sp.inertia = (sp.inertia * inertia_mul).clamp(0.0, 4.0);
                sp
            });
            cols[slot] = ids;
        }
        let mut all = Vec::with_capacity(cols[0].len() + cols[1].len() + cols[2].len());
        all.extend_from_slice(&cols[0]);
        all.extend_from_slice(&cols[1]);
        all.extend_from_slice(&cols[2]);
        let [left, _center, right] = cols;
        MultiBranch {
            left,
            right,
            all,
        }
    } else {
        let start = [sb.x + sb.w * 0.5, top_y];
        let end = [sb.x + sb.w * 0.5, bot_y];
        let all = b.add_chain("裙摆", Some(root), start, end, 2, 0.32, true, bone_r * 1.4);
        apply_chain_springs(&mut b.rig, &all, |t| BoneSpringParams::cloth(t, 8.0));
        MultiBranch {
            left: Vec::new(),
            right: Vec::new(),
            all,
        }
    }
}

#[allow(dead_code)]
pub(super) fn is_calf_part(id: &str) -> bool {
    id.contains("_calf") || id.contains("_shin") || id.contains("_lower")
}

#[allow(dead_code)]
pub(super) fn is_foot_part(id: &str) -> bool {
    id.starts_with("shoe_")
        || id.starts_with("boot_")
        || id.starts_with("foot_")
        || id.contains("_foot")
}

/// Builds an articulated `大腿 -> 小腿 (-> 脚)` chain for one side when `LowerBody`
/// layers exist on that side. Reserved for explicit opt-in rigging.
#[allow(dead_code)]
pub(super) fn build_leg_rig(
    b: &mut RigBuilder,
    manifest: &RigManifest,
    root: usize,
    is_left: bool,
    bone_r: f32,
) -> Option<LegBones> {
    let side_match = |s: i8| if is_left { s > 0 } else { s < 0 };
    let leg_bounds = union_bounds(manifest, |r, s| r == PartRole::LowerBody && side_match(s))?;
    let side_zh = if is_left { "左" } else { "右" };
    let hip = find_part_pivot(manifest, |p, r, s| {
        r == PartRole::LowerBody && side_match(s) && !is_calf_part(&p.id) && !is_foot_part(&p.id)
    })
    .map(|(_, p)| p)
    .filter(|&p| valid_anchor(p, b.cw, b.ch))
    .unwrap_or([
        leg_bounds.x + leg_bounds.w * 0.5,
        leg_bounds.y + leg_bounds.h * 0.06,
    ]);

    let calf_hit = find_part_pivot(manifest, |p, r, s| {
        r == PartRole::LowerBody && side_match(s) && is_calf_part(&p.id)
    });
    let foot_hit = find_part_pivot(manifest, |p, r, s| {
        r == PartRole::LowerBody && side_match(s) && is_foot_part(&p.id)
    });

    let ankle = foot_hit
        .map(|(_, p)| p)
        .filter(|&p| valid_anchor(p, b.cw, b.ch) && p[1] > hip[1] + 24.0)
        .unwrap_or([
            leg_bounds.x + leg_bounds.w * 0.5,
            (leg_bounds.y + leg_bounds.h * 0.90).max(hip[1] + 40.0),
        ]);
    let knee = calf_hit
        .map(|(_, p)| p)
        .filter(|&p| valid_anchor(p, b.cw, b.ch) && p[1] > hip[1] + 12.0 && p[1] < ankle[1] - 8.0)
        .unwrap_or([
            (hip[0] + ankle[0]) * 0.5,
            hip[1] + (ankle[1] - hip[1]) * 0.50,
        ]);

    let dir = if is_left { -1.0f32 } else { 1.0f32 };
    let param_leg = if is_left { "ParamLegL" } else { "ParamLegR" };
    let param_knee = if is_left { "ParamKneeL" } else { "ParamKneeR" };

    let thigh = b.add_bone(
        &format!("{side_zh}大腿"),
        Some(root),
        hip,
        knee,
        0.95,
        false,
        bone_r * 1.2,
    )?;
    b.rig.bones[thigh].driver = Some(
        BoneParamDriver::new(param_leg, 0.45 * dir, -0.25 * dir).with_spring(4.2, 0.64, 1.0),
    );
    let calf = b.add_bone(
        &format!("{side_zh}小腿"),
        Some(thigh),
        knee,
        ankle,
        1.25,
        false,
        bone_r,
    )?;
    // Anatomical knee hinge limits: allow natural bend without backward hyperextension.
    if is_left {
        b.rig.bones[calf].min_angle = -0.25;
        b.rig.bones[calf].max_angle = 1.25;
    } else {
        b.rig.bones[calf].min_angle = -1.25;
        b.rig.bones[calf].max_angle = 0.25;
    }
    b.rig.bones[calf].driver = Some(
        BoneParamDriver::new(param_knee, -0.78 * dir, 0.18 * dir).with_spring(4.8, 0.60, 1.0),
    );

    let foot = foot_hit.and_then(|(fp, _)| {
        let toe = [
            fp.bounds.x + fp.bounds.w * if is_left { 0.72 } else { 0.28 },
            (fp.bounds.y + fp.bounds.h * 0.88).max(ankle[1] + 12.0),
        ];
        b.add_bone(
            &format!("{side_zh}脚"),
            Some(calf),
            ankle,
            toe,
            0.55,
            false,
            bone_r * 0.8,
        )
    });

    Some(LegBones { thigh, calf, foot })
}

/// Optional opt-in helper to add bone-driven eye pupil & highlight jelly bones
/// (using 2D translation + squash/stretch drivers and jelly springs).
/// Not installed by default so models using `EyeGlobeTransform` do not double-gaze.
pub fn add_eye_pupil_bones(
    rig: &mut SkeletonRig,
    head_bone: usize,
    manifest: &RigManifest,
) -> Vec<usize> {
    let mut created = Vec::new();
    for (label, center, travel_x) in [
        ("左瞳孔", manifest.eye_l_center, 14.0f32),
        ("右瞳孔", manifest.eye_r_center, 14.0f32),
    ] {
        if rig.bones.len() >= MAX_TREE_BONES || !valid_point(center) {
            continue;
        }
        let mut pupil = TreeBone::new(
            label.to_owned(),
            Some(head_bone),
            center,
            [center[0], center[1] + 16.0],
        );
        pupil.dynamic = true;
        pupil.min_angle = -0.15;
        pupil.max_angle = 0.15;
        pupil.spring = BoneSpringParams::jelly(6.0);
        pupil.driver = Some(
            BoneParamDriver::translation("ParamEyeBallX", travel_x, 0.0)
                .with_scale(0.04, -0.03)
                .with_spring(6.5, 0.55, 1.2),
        );
        let idx = rig.bones.len();
        rig.bones.push(pupil);
        created.push(idx);
    }
    created
}
