//! Unified rig anchors, bust classification, and mesh grid generation.

use std::collections::HashMap;

use super::super::{
    grip_glue::{PartGridMeta, grip_axis_breaks},
    manifest::{PartBounds, PartMeta, RigBustConfig, RigManifest},
    roles::{PartRole, resolve_role},
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BustMode {
    None,
    Soft,
    Rigid,
}

#[derive(Debug, Clone)]
pub struct UnifiedAnchors {
    pub head_base_x: f32,
    pub head_base_y: f32,
    pub neck_base_x: f32,
    pub neck_base_y: f32,
    pub has_skirt_bounds: bool,
    pub skirt_x: f32,
    pub skirt_y: f32,
    pub skirt_w: f32,
    pub skirt_h: f32,
    pub has_back_hair_bounds: bool,
    pub back_hair_top_y: f32,
    pub back_hair_h: f32,
    pub has_bangs_bounds: bool,
    pub bangs_top_y: f32,
    pub bangs_h: f32,
    pub bangs_cx: f32,
    pub bangs_half_w: f32,
    pub has_side_hair_l: bool,
    pub side_hair_l_root: [f32; 2],
    pub side_hair_l_top_y: f32,
    pub side_hair_l_h: f32,
    pub has_side_hair_r: bool,
    pub side_hair_r_root: [f32; 2],
    pub side_hair_r_top_y: f32,
    pub side_hair_r_h: f32,
    pub has_arm_l: bool,
    pub arm_l_root: [f32; 2],
    pub arm_l_top_y: f32,
    pub arm_l_h: f32,
    pub has_arm_r: bool,
    pub arm_r_root: [f32; 2],
    pub arm_r_top_y: f32,
    pub arm_r_h: f32,
    pub has_headdress_base: bool,
    pub headdress_root: [f32; 2],
    pub eye_gaze_scale_x: f32,
    pub eye_gaze_scale_y: f32,
    pub eye_blink_scale: f32,
    pub has_dedicated_blush: bool,
    pub has_independent_pupils_l: bool,
    pub has_independent_pupils_r: bool,
    pub face_base_bounds: Option<PartBounds>,
    pub face_base_z: Option<f32>,
    pub eye_center_y: f32,
    pub scalp_depth: f32,
}

pub fn classify_bust_mode(role: PartRole, meta: &PartMeta, bust: Option<RigBustConfig>) -> BustMode {
    let Some(bust) = bust else {
        return BustMode::None;
    };
    if bust.amount <= 0.0 {
        return BustMode::None;
    }
    let b = meta.bounds;
    let x0 = bust.left[0].min(bust.right[0]) - bust.radius[0];
    let x1 = bust.left[0].max(bust.right[0]) + bust.radius[0];
    let y0 = bust.left[1].min(bust.right[1]) - bust.radius[1];
    let y1 = bust.left[1].max(bust.right[1]) + bust.radius[1];
    if b.x > x1 || b.x + b.w < x0 || b.y > y1 || b.y + b.h < y0 {
        return BustMode::None;
    }
    match role {
        PartRole::BodyInner | PartRole::BodyGeneric | PartRole::JacketTorso | PartRole::Strap => {
            BustMode::Soft
        }
        PartRole::ChestAccessory => {
            if meta.id.starts_with("bodice_") || meta.id.starts_with("shoulder_lace_") {
                BustMode::Soft
            } else {
                BustMode::Rigid
            }
        }
        PartRole::FallbackBody => {
            if meta.group == "body" {
                BustMode::Soft
            } else {
                BustMode::Rigid
            }
        }
        _ => BustMode::None,
    }
}

pub fn build_axis_breaks(
    start: f32,
    len: f32,
    base_count: usize,
    band_lo: f32,
    band_hi: f32,
    fine_step: f32,
) -> Vec<f32> {
    let mut out = vec![0.0f32];
    let count = base_count.max(1);
    let coarse = len / count as f32;
    for i in 0..count {
        let a = start + i as f32 * coarse;
        let b_end = a + coarse;
        let subdiv = if fine_step > 0.0 && b_end > band_lo && a < band_hi {
            (coarse / fine_step).ceil().max(1.0) as usize
        } else {
            1
        };
        for k in 1..=subdiv {
            out.push((i as f32 + k as f32 / subdiv as f32) / count as f32);
        }
    }
    if let Some(last) = out.last_mut() {
        *last = 1.0;
    }
    out
}

pub struct BuiltPartMesh {
    pub base_positions: Vec<f32>,
    pub uvs: Vec<f32>,
    pub indices: Vec<u16>,
    pub wire_indices: Vec<u16>,
    pub grid: PartGridMeta,
}

/// Refine the contact region on projected fringe layers. Preserve authored
/// custom topologies and the legacy mesh used by older rigs.
pub fn build_fringe_mesh(meta: &PartMeta) -> BuiltPartMesh {
    let mut refined = meta.clone();
    if meta.mesh.is_none() && meta.grip.is_none() {
        refined.mesh_cols = meta.mesh_cols.max(2).saturating_mul(2).min(64).max(meta.mesh_cols);
        refined.mesh_rows = meta.mesh_rows.max(2).saturating_mul(2).min(64).max(meta.mesh_rows);
    }
    build_part_mesh(&refined, PartRole::HairBangs, BustMode::None, None, false)
}

/// Builds either the custom triangle mesh or a rectangular grid (with bust/grip refinement).
pub fn build_part_mesh(
    meta: &PartMeta,
    role: PartRole,
    bust_mode: BustMode,
    bust: Option<RigBustConfig>,
    is_grip_target: bool,
) -> BuiltPartMesh {
    let base_cols = meta.mesh_cols.max(2);
    let min_rows = if role == PartRole::Ahoge { 12 } else { 2 };
    let base_rows = meta.mesh_rows.max(min_rows);
    let mut u_breaks: Option<Vec<f32>> = None;
    let mut v_breaks: Option<Vec<f32>> = None;

    if bust_mode == BustMode::Soft
        && let Some(bc) = bust
    {
        let fine = (bc.radius[0].min(bc.radius[1]) / 5.0).max(4.0);
        let ub = build_axis_breaks(
            meta.bounds.x,
            meta.bounds.w,
            base_cols,
            bc.left[0].min(bc.right[0]) - bc.radius[0],
            bc.left[0].max(bc.right[0]) + bc.radius[0],
            fine,
        );
        let vb = build_axis_breaks(
            meta.bounds.y,
            meta.bounds.h,
            base_rows,
            bc.left[1].min(bc.right[1]) - bc.radius[1],
            bc.left[1].max(bc.right[1]) + bc.radius[1],
            fine,
        );
        let extra = if meta.grip.is_some() { 2 } else { 0 };
        if (ub.len() + extra) * (vb.len() + extra) <= 65535 {
            u_breaks = Some(ub);
            v_breaks = Some(vb);
        }
    }

    if let Some(grip) = &meta.grip {
        u_breaks = Some(grip_axis_breaks(
            u_breaks,
            base_cols,
            meta.bounds.x,
            meta.bounds.w,
            meta.pivot[0],
            grip.at[0],
        ));
        v_breaks = Some(grip_axis_breaks(
            v_breaks,
            base_rows,
            meta.bounds.y,
            meta.bounds.h,
            meta.pivot[1],
            grip.at[1],
        ));
    }

    let cols = u_breaks.as_ref().map_or(base_cols, |b| b.len() - 1);
    let rows = v_breaks.as_ref().map_or(base_rows, |b| b.len() - 1);

    let use_custom = meta.mesh.as_ref().filter(|_| {
        !(bust_mode == BustMode::Soft && bust.is_some()) && meta.grip.is_none() && !is_grip_target
    });

    if let Some(cm) = use_custom {
        let mut uvs = Vec::with_capacity(cm.vertices.len());
        let inv_w = 1.0 / meta.bounds.w.max(1e-6);
        let inv_h = 1.0 / meta.bounds.h.max(1e-6);
        for chunk in cm.vertices.chunks_exact(2) {
            uvs.push((chunk[0] - meta.bounds.x) * inv_w);
            uvs.push((chunk[1] - meta.bounds.y) * inv_h);
        }
        let mut wire_indices = Vec::with_capacity(cm.triangles.len() * 2);
        for tri in cm.triangles.chunks_exact(3) {
            wire_indices.extend_from_slice(&[tri[0], tri[1], tri[1], tri[2], tri[2], tri[0]]);
        }
        return BuiltPartMesh {
            base_positions: cm.vertices.clone(),
            uvs,
            indices: cm.triangles.clone(),
            wire_indices,
            grid: PartGridMeta {
                x: meta.bounds.x,
                y: meta.bounds.y,
                w: meta.bounds.w,
                h: meta.bounds.h,
                cols,
                rows,
                u_breaks: None,
                v_breaks: None,
            },
        };
    }

    let vert_count = (cols + 1) * (rows + 1);
    let mut base_positions = Vec::with_capacity(vert_count * 2);
    let mut uvs = Vec::with_capacity(vert_count * 2);
    for r in 0..=rows {
        let v = v_breaks
            .as_ref()
            .map_or(r as f32 / rows as f32, |vb| vb[r]);
        let py = meta.bounds.y + v * meta.bounds.h;
        for c in 0..=cols {
            let u = u_breaks
                .as_ref()
                .map_or(c as f32 / cols as f32, |ub| ub[c]);
            let px = meta.bounds.x + u * meta.bounds.w;
            base_positions.push(px);
            base_positions.push(py);
            uvs.push(u);
            uvs.push(v);
        }
    }

    let mut indices = Vec::with_capacity(rows * cols * 6);
    let mut wire_indices = Vec::with_capacity(rows * cols * 8);
    let stride = cols + 1;
    for r in 0..rows {
        for c in 0..cols {
            let tl = (r * stride + c) as u16;
            let tr = tl + 1;
            let bl = tl + stride as u16;
            let br = bl + 1;
            indices.extend_from_slice(&[tl, bl, tr, tr, bl, br]);
            wire_indices.extend_from_slice(&[tl, tr, tr, br, br, bl, bl, tl]);
        }
    }

    BuiltPartMesh {
        base_positions,
        uvs,
        indices,
        wire_indices,
        grid: PartGridMeta {
            x: meta.bounds.x,
            y: meta.bounds.y,
            w: meta.bounds.w,
            h: meta.bounds.h,
            cols,
            rows,
            u_breaks,
            v_breaks,
        },
    }
}

/// Computes shared cross-part anchors once on rig load.
pub fn compute_unified_anchors(manifest: &RigManifest) -> UnifiedAnchors {
    let mut by_id: HashMap<&str, &PartMeta> = HashMap::with_capacity(manifest.parts.len());
    for p in &manifest.parts {
        by_id.insert(p.id.as_str(), p);
    }

    let extent_of = |prefix: &str| -> Option<PartBounds> {
        let mut x0 = f32::INFINITY;
        let mut y0 = f32::INFINITY;
        let mut x1 = f32::NEG_INFINITY;
        let mut y1 = f32::NEG_INFINITY;
        for p in &manifest.parts {
            if p.id != prefix && !p.id.starts_with(&format!("{prefix}_")) {
                continue;
            }
            let b = p.bounds;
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
    };

    let mut skirt_min_x = f32::INFINITY;
    let mut skirt_max_x = f32::NEG_INFINITY;
    let mut skirt_min_y = f32::INFINITY;
    let mut skirt_max_y = f32::NEG_INFINITY;
    let mut has_pleated = false;
    let mut face_base = None;
    let mut has_ind_pupil_l = false;
    let mut has_ind_pupil_r = false;
    let mut arm_l: Option<&PartMeta> = by_id.get("arm_L").copied();
    let mut arm_r: Option<&PartMeta> = by_id.get("arm_R").copied();

    for p in &manifest.parts {
        let res = resolve_role(
            &p.id,
            &p.group,
            p.role.as_deref(),
            p.side.as_deref(),
            p.role_as.as_deref(),
        );
        if res.role == PartRole::FaceBase && face_base.is_none() {
            face_base = Some(p);
        }
        if res.role == PartRole::EyePupil {
            if res.side > 0 {
                has_ind_pupil_l = true;
            } else if res.side < 0 {
                has_ind_pupil_r = true;
            }
        }
        if res.role == PartRole::SkirtPleated || res.role == PartRole::ClothSway {
            skirt_min_x = skirt_min_x.min(p.bounds.x);
            skirt_max_x = skirt_max_x.max(p.bounds.x + p.bounds.w);
            if res.role == PartRole::SkirtPleated {
                if !has_pleated {
                    skirt_min_y = p.bounds.y;
                    skirt_max_y = p.bounds.y + p.bounds.h;
                    has_pleated = true;
                } else {
                    skirt_min_y = skirt_min_y.min(p.bounds.y);
                    skirt_max_y = skirt_max_y.max(p.bounds.y + p.bounds.h);
                }
            } else if !has_pleated && !p.id.ends_with("_back") {
                skirt_min_y = skirt_min_y.min(p.bounds.y);
                skirt_max_y = skirt_max_y.max(p.bounds.y + p.bounds.h);
            }
        }
        if res.role == PartRole::ArmLimb {
            if res.side >= 0 && arm_l.is_none() {
                arm_l = Some(p);
            } else if res.side < 0 && arm_r.is_none() {
                arm_r = Some(p);
            }
        }
    }

    let has_skirt_bounds = skirt_min_x < skirt_max_x && skirt_min_y < skirt_max_y;
    let back_core = by_id
        .get("hair_back_core")
        .or_else(|| by_id.get("back_hair"))
        .copied();
    let bangs_ext = extent_of("hair_bangs");
    let side_l = by_id.get("hair_side_L").copied();
    let side_r = by_id.get("hair_side_R").copied();
    let side_l_ext = extent_of("hair_side_L");
    let side_r_ext = extent_of("hair_side_R");
    let headdress = by_id
        .get("maid_headdress_base")
        .or_else(|| by_id.get("maid_headdress"))
        .copied();

    let sclera_l = by_id.get("eye_L_sclera").copied();
    let sclera_r = by_id.get("eye_R_sclera").copied();
    let (eye_gaze_scale_x, eye_gaze_scale_y, eye_blink_scale) = match (sclera_l, sclera_r) {
        (Some(l), Some(r)) => {
            let avg_w = (l.bounds.w + r.bounds.w) * 0.5;
            let avg_h = (l.bounds.h + r.bounds.h) * 0.5;
            (
                (avg_w / 64.0).clamp(0.48, 1.0),
                (avg_h / 48.0).clamp(0.45, 1.0),
                (avg_h / 48.0).clamp(0.55, 1.0),
            )
        }
        (Some(s), None) | (None, Some(s)) => (
            (s.bounds.w / 64.0).clamp(0.48, 1.0),
            (s.bounds.h / 48.0).clamp(0.45, 1.0),
            (s.bounds.h / 48.0).clamp(0.55, 1.0),
        ),
        (None, None) => (1.0, 1.0, 1.0),
    };

    UnifiedAnchors {
        head_base_x: manifest.head_pivot[0],
        head_base_y: manifest.head_pivot[1],
        neck_base_x: manifest.neck_pivot[0],
        neck_base_y: manifest.neck_pivot[1],
        has_skirt_bounds,
        skirt_x: if has_skirt_bounds { skirt_min_x } else { 0.0 },
        skirt_y: if has_skirt_bounds { skirt_min_y } else { 0.0 },
        skirt_w: if has_skirt_bounds {
            (skirt_max_x - skirt_min_x).max(1.0)
        } else {
            1.0
        },
        skirt_h: if has_skirt_bounds {
            (skirt_max_y - skirt_min_y).max(1.0)
        } else {
            1.0
        },
        has_back_hair_bounds: back_core.is_some(),
        back_hair_top_y: back_core.map_or(0.0, |p| p.bounds.y),
        back_hair_h: back_core.map_or(1.0, |p| p.bounds.h.max(1.0)),
        has_bangs_bounds: bangs_ext.is_some(),
        bangs_top_y: bangs_ext.map_or(0.0, |b| b.y),
        bangs_h: bangs_ext.map_or(1.0, |b| b.h.max(1.0)),
        bangs_cx: bangs_ext.map_or(0.0, |b| b.x + b.w * 0.5),
        bangs_half_w: bangs_ext.map_or(1.0, |b| (b.w * 0.5).max(1.0)),
        has_side_hair_l: side_l.is_some(),
        side_hair_l_root: side_l.map_or([0.0, 0.0], |p| p.pivot),
        side_hair_l_top_y: side_l_ext.map_or(0.0, |b| b.y),
        side_hair_l_h: side_l_ext.map_or(1.0, |b| b.h.max(1.0)),
        has_side_hair_r: side_r.is_some(),
        side_hair_r_root: side_r.map_or([0.0, 0.0], |p| p.pivot),
        side_hair_r_top_y: side_r_ext.map_or(0.0, |b| b.y),
        side_hair_r_h: side_r_ext.map_or(1.0, |b| b.h.max(1.0)),
        has_arm_l: arm_l.is_some(),
        arm_l_root: arm_l.map_or([0.0, 0.0], |p| p.pivot),
        arm_l_top_y: arm_l.map_or(0.0, |p| p.bounds.y),
        arm_l_h: arm_l.map_or(1.0, |p| p.bounds.h.max(1.0)),
        has_arm_r: arm_r.is_some(),
        arm_r_root: arm_r.map_or([0.0, 0.0], |p| p.pivot),
        arm_r_top_y: arm_r.map_or(0.0, |p| p.bounds.y),
        arm_r_h: arm_r.map_or(1.0, |p| p.bounds.h.max(1.0)),
        has_headdress_base: headdress.is_some(),
        headdress_root: headdress.map_or([0.0, 0.0], |p| p.pivot),
        eye_gaze_scale_x,
        eye_gaze_scale_y,
        eye_blink_scale,
        has_dedicated_blush: by_id.contains_key("blush_L")
            || by_id.contains_key("blush_R")
            || manifest.parts.iter().any(|p| {
                resolve_role(
                    &p.id,
                    &p.group,
                    p.role.as_deref(),
                    p.side.as_deref(),
                    p.role_as.as_deref(),
                )
                .role
                    == PartRole::Blush
            }),
        has_independent_pupils_l: has_ind_pupil_l,
        has_independent_pupils_r: has_ind_pupil_r,
        face_base_bounds: face_base.map(|p| p.bounds),
        face_base_z: face_base.map(|p| p.z_index),
        eye_center_y: (manifest.eye_l_center[1] + manifest.eye_r_center[1]) * 0.5,
        scalp_depth: face_base.and_then(|part| {
            part.turn.depth.or_else(|| manifest.face_turn.depths.get(&part.id).copied())
        }).unwrap_or(0.),
    }
}
