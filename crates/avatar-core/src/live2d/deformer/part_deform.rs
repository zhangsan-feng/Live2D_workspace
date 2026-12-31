//! Per-part mesh vertex deformation covering every Live2D semantic role.

mod opacity;

use super::{
    anchors::{BustMode, UnifiedAnchors},
    eye_gaze::EyeGlobeTransform,
    kinematics::{FrameKinematics, rotate_2d, rotate_2d_cos_sin},
    part_deform_head::{HeadVertexCtx, deform_head_or_prop_vertex},
    shared_skin::{AnchorFrame, ShoulderAttachment},
};
use crate::live2d::{
    grip_glue::{PartGridMeta, resolve_effective_grip_mode},
    keyforms::{DeformerState, blend_segment, map_deformer_point},
    manifest::{PartGripMode, PartMeta, RigManifest},
    math::{
        clamp01, eval_bezier_path_1d, eval_cubic_warp_delta, gaze_travel,
        star_scale,
    },
    params::Live2DParams,
    roles::PartRole,
};

/// Baked per-part vertex blend shape table.
#[derive(Debug, Clone)]
pub struct BakedVertexBlend {
    pub source: String,
    pub param: String,
    pub keys: Vec<f32>,
    pub forms: Vec<Vec<f32>>,
}

/// Opacity blend target bound to a single part.
#[derive(Debug, Clone)]
pub struct OpacityBlend {
    pub source: String,
    pub param: String,
    pub keys: Vec<f32>,
    pub values: Vec<f32>,
}

/// Runtime state of a single loaded Live2D part mesh.
#[derive(Debug, Clone)]
pub struct RuntimePart {
    pub meta: PartMeta,
    pub role: PartRole,
    pub side_sign: i8,
    pub bust_mode: BustMode,
    pub bust_anchor: [f32; 2],
    pub hash_phase: f32,
    pub is_back_layer: bool,
    pub is_bow_head: bool,
    pub is_neck_sub_part: bool,
    pub is_iris_glow: bool,
    pub is_tail_glow: bool,
    pub is_skirt_panel: bool,
    pub is_skirt_ribbon: bool,
    pub base_positions: Vec<f32>,
    pub deformed_positions: Vec<f32>,
    pub uvs: Vec<f32>,
    pub grid: PartGridMeta,
    pub vertex_offset_scratch: Vec<f32>,
    pub vertex_blends: Vec<BakedVertexBlend>,
    pub opacity_blends: Vec<OpacityBlend>,
    pub deformer_chain: Vec<usize>,
    pub(super) fringe_contact_y: Option<f32>,
    pub strand_bindings: Vec<crate::live2d::strand::StrandVertexBind>,
    pub clip_by_index: Option<usize>,
    pub(super) iris_margin: [f32; 2],
    pub live_opacity: f32,
    pub live_led_glow: f32,
    pub live_cheek_blush: f32,
    pub live_sparkle_boost: f32,
    pub live_v_clip: [f32; 2],
    pub base_vertex_offset: u32,
    pub index_start: u32,
    pub index_count: u32,
    pub wire_index_start: u32,
    pub wire_index_count: u32,
}

/// Deforms one part's vertices and computes its live opacity & shader parameters.
#[allow(clippy::too_many_arguments)]
pub(super) fn deform_single_part(
    part: &mut RuntimePart,
    p: &Live2DParams,
    manifest: &RigManifest,
    anchors: &UnifiedAnchors,
    kin: &FrameKinematics,
    motion: [super::eye_gaze::EyeMotion; 2],
    deformer_states: &[DeformerState],
    grip_target_visible: bool,
    suppress_arm_ffd: bool,
    arm_frame: Option<AnchorFrame>,
    shoulder_attachment: Option<ShoulderAttachment>,
    defer_body_shift: bool,
) {
    let role = part.role;
    let turn = &part.meta.turn;
    let depth = turn.depth;
    let local_shape = turn.local_shape;
    let mut adjusted;
    let kin = if (kin.surface.is_some() || kin.skull.is_some()) && (turn.legacy || depth.is_some()) {
        adjusted = kin.clone();
        if turn.legacy {
            adjusted.surface = None;
            adjusted.skull = None;
            adjusted.contour = None;
        } else {
            adjusted.depth = depth;
            if crate::live2d::roles::is_eye_role(role) {
                adjusted.eye_depth = depth;
            }
        }
        &adjusted
    } else {
        kin
    };
    let b = part.meta.bounds;
    let root_x = part.meta.pivot[0];
    let root_y = part.meta.pivot[1];
    let box_cx = b.x + b.w * 0.5;
    let box_cy = b.y + b.h * 0.5;
    let is_left = part.side_sign >= 0;
    let strand_lag = part.hash_phase * 0.14;

    // 1. Evaluate vertex blend offsets (e.g., ParamBreath chest/skirt/hair brushes).
    let mut has_rest_offset = false;
    if !part.vertex_blends.is_empty() {
        for vb in &part.vertex_blends {
            let (k0, k1, t) = blend_segment(&vb.keys, p.get(&vb.param));
            if k0 == 0 && k1 == 0 {
                continue;
            }
            if !has_rest_offset {
                part.vertex_offset_scratch.fill(0.0);
                has_rest_offset = true;
            }
            let f0 = &vb.forms[k0];
            let f1 = &vb.forms[k1];
            let s0 = 1.0 - t;
            for i in 0..part.vertex_offset_scratch.len() {
                part.vertex_offset_scratch[i] += s0 * f0[i] + t * f1[i];
            }
        }
    }

    let eye_open = if is_left { kin.open_l } else { kin.open_r };
    let lids = manifest
        .render
        .eye_lids
        .as_ref()
        .filter(|_| crate::live2d::roles::is_eye_role(role) || role == PartRole::Brow)
        .map(|cfg| {
            super::eye_lids::Lids::new(
                cfg,
                is_left,
                eye_open,
                if is_left { kin.smile_l } else { kin.smile_r },
                motion[usize::from(!is_left)],
            )
        });
    opacity::apply(part, p, manifest, anchors, kin, lids);
    // 3. Precompute per-part scalars before the hot vertex loop.
    let look_x = kin.look[if is_left { 0 } else { 2 }];
    let look_y = kin.look[if is_left { 1 } else { 3 }];
    let own_pupil = if is_left {
        anchors.has_independent_pupils_l
    } else {
        anchors.has_independent_pupils_r
    };
    let eg = gaze_travel(manifest.render.eye_gaze, own_pupil);
    let eye_jx = p.get("ParamEyeJellyX") * manifest.render.eye_jelly_gain;
    let eye_jy = p.get("ParamEyeJellyY") * manifest.render.eye_jelly_gain;
    let eye_globe = EyeGlobeTransform::new(
        if is_left {
            manifest.eye_l_center
        } else {
            manifest.eye_r_center
        },
        eg,
        [look_x, look_y],
        [eye_jx, eye_jy],
        [anchors.eye_gaze_scale_x, anchors.eye_gaze_scale_y],
        eye_open,
    );
    let eye_globe = if let Some(lids) = lids {
        eye_globe.with_inertia(role, lids.motion, part.iris_margin)
    } else {
        eye_globe
    };
    let ribbon_turn = -p.get("ParamRibbonSway");
    let skirt_turn = -p.get("ParamSkirtSway");

    let bust_soft = kin.bust_active && part.bust_mode == BustMode::Soft;
    let (bust_rigid_dx, bust_rigid_dy) = if kin.bust_active && part.bust_mode == BustMode::Rigid {
        let bp = kin.apply_bust_field(part.bust_anchor[0], part.bust_anchor[1]);
        ((bp[0] - part.bust_anchor[0]) * 0.8, (bp[1] - part.bust_anchor[1]) * 0.8)
    } else {
        (0.0, 0.0)
    };

    let (arm_sh, arm_top_y, arm_h) = if is_left {
        (
            if anchors.has_arm_l { anchors.arm_l_root } else { [root_x, root_y] },
            if anchors.has_arm_l { anchors.arm_l_top_y } else { b.y },
            if anchors.has_arm_l { anchors.arm_l_h } else { b.h.max(1.0) },
        )
    } else {
        (
            if anchors.has_arm_r { anchors.arm_r_root } else { [root_x, root_y] },
            if anchors.has_arm_r { anchors.arm_r_top_y } else { b.y },
            if anchors.has_arm_r { anchors.arm_r_h } else { b.h.max(1.0) },
        )
    };
    let (arm_angle, live_sh, sh_roll) = if role == PartRole::ArmLimb {
        let param = if suppress_arm_ffd {
            0.0
        } else {
            p.get(if is_left { "ParamArmL" } else { "ParamArmR" })
        };
        let dir = if is_left { -1.0 } else { 1.0 };
        let sw = manifest.arm_swing;
        let follow_damp = 1.0 - part.meta.follow_body;
        let a = ((kin.breath - 0.5) * 0.048
            + param * if param > 0.0 { sw.outward } else { sw.inward })
            * dir
            + skirt_turn * 0.058 * follow_damp;
        let lsh = kin.eval_body_point(arm_sh[0], arm_sh[1], 1.0, true);
        let upper = ((kin.body_pivot_y - arm_sh[1]) / kin.upper_span).clamp(0.0, 1.0);
        let sr = kin.bz_rad * 0.52 * (0.32 + 0.68 * upper);
        (a, lsh, sr)
    } else {
        (0.0, [0.0, 0.0], 0.0)
    };
    let (arm_sin, arm_cos) = arm_angle.sin_cos();
    let (sh_sin, sh_cos) = sh_roll.sin_cos();

    // Only `hair_side_L/R` and their direct sub-segments share the parent side-hair
    // root & vertical extent; independent clusters (`hair_temple_*`, `hair_cheek_*`)
    // use their own pivot and bounds so they never seesaw around a lower pivot.
    let shares_side_parent = if is_left {
        anchors.has_side_hair_l
            && (part.meta.id == "hair_side_L" || part.meta.id.starts_with("hair_side_L_"))
    } else {
        anchors.has_side_hair_r
            && (part.meta.id == "hair_side_R" || part.meta.id.starts_with("hair_side_R_"))
    };
    let (side_root, side_top_y, side_h) = if shares_side_parent {
        if is_left {
            (anchors.side_hair_l_root, anchors.side_hair_l_top_y, anchors.side_hair_l_h)
        } else {
            (anchors.side_hair_r_root, anchors.side_hair_r_top_y, anchors.side_hair_r_h)
        }
    } else {
        ([root_x, root_y], b.y, b.h.max(1.0))
    };

    let hd_root = if !part.is_bow_head && anchors.has_headdress_base {
        anchors.headdress_root
    } else {
        [root_x, root_y]
    };

    let pendant_mode = if role == PartRole::Pendant {
        part.meta
            .grip
            .as_ref()
            .map(|g| resolve_effective_grip_mode(g, true))
    } else {
        None
    };
    let pendant_plumb = role == PartRole::Pendant
        && part.meta.grip.as_ref().is_none_or(|g| g.at2.is_none())
        && matches!(
            pendant_mode,
            None | Some(PartGripMode::Pendulum) | Some(PartGripMode::Rigid)
        );
    let pendant_root_delta = if pendant_plumb {
        let lp = kin.apply_head_transform(root_x, root_y, PartRole::Pendant);
        [lp[0] - root_x, lp[1] - root_y]
    } else {
        [0.0, 0.0]
    };
    let skip_prop_hand = role == PartRole::PropHand
        && part
            .meta
            .grip
            .as_ref()
            .is_some_and(|g| resolve_effective_grip_mode(g, false) == PartGripMode::Rigid)
        && grip_target_visible;

    // Apply authored angle deformers (such as jaw roundness, horns, hairpins) at
    // `residual_gain` (default 1.0, matching upstream) unless explicitly overridden.
    let angle_warp = part.deformer_chain.first()
        .is_some_and(|&index| deformer_states[index].head_angles_only);
    let residual_gain = if let Some(weight) = local_shape {
        weight
    } else if angle_warp
        && (kin.surface.is_some() || kin.skull.is_some())
        && crate::live2d::roles::moves_with_head(role)
    {
        manifest.face_turn.residual_gain
    } else {
        1.0
    };
    let h9_def_idx = if kin.turn_on && residual_gain > 0.0 {
        part.deformer_chain.first().copied()
    } else {
        None
    };

    let brow_angle = (if is_left {
        p.get("ParamBrowLAngle")
    } else {
        p.get("ParamBrowRAngle")
    }) * 0.22
        * if is_left { -1.0 } else { 1.0 };
    let (brow_sin, brow_cos) = brow_angle.sin_cos();

    let (p_sin, p_cos) = match role {
        PartRole::Strap => (ribbon_turn * 0.05).sin_cos(),
        PartRole::HipPouch => (skirt_turn * 0.03 + ribbon_turn * 0.04).sin_cos(),
        PartRole::WaistRibbon => (skirt_turn * 0.03 + ribbon_turn * 0.05).sin_cos(),
        PartRole::Ribbon => (ribbon_turn * 0.06).sin_cos(),
        PartRole::Twintail => (p.get("ParamHairBack1") * -0.11).sin_cos(),
        PartRole::Butterfly => {
            let s = if is_left { 1.0 } else { -1.0 };
            (((kin.smile_l + kin.smile_r) * 0.05 + p.get("ParamCatEarBounce") * 0.19) * s).sin_cos()
        }
        PartRole::MaidHeaddress => {
            let r = if part.is_bow_head {
                p.get("ParamCatEarBounce") * 0.08 * if part.side_sign != 0 { f32::from(part.side_sign) } else { 1.0 }
            } else {
                p.get("ParamCatEarBounce") * 0.025
            };
            r.sin_cos()
        }
        PartRole::EyeStarry => ((kin.time_secs * 2.4 + if is_left { 0.5 } else { 0.0 }).sin() * 0.07).sin_cos(),
        PartRole::PropHead => (p.get("ParamAhoge") * 0.045).sin_cos(),
        PartRole::PropFloat => {
            ((kin.time_secs * 1.9 + part.hash_phase * 3.5).sin() * 0.042 + kin.az_rad * 0.25).sin_cos()
        }
        PartRole::Pendant if pendant_plumb && pendant_mode != Some(PartGripMode::Rigid) => {
            kin.pendant_swing.sin_cos()
        }
        _ => (0.0, 1.0),
    };

    let cat_ear_perk = if matches!(role, PartRole::CatEar | PartRole::HeadFin) {
        let s = if is_left { 1.0 } else { -1.0 };
        ((kin.smile_l + kin.smile_r) * 0.06 + p.get("ParamCatEarBounce") * 0.17) * s
    } else {
        0.0
    };
    let star_twinkle = if role == PartRole::EyeStarry {
        (0.62 + 0.08 * (kin.time_secs * 5.2 + if is_left { 0.8 } else { 0.0 }).sin())
            * star_scale(kin.starry)
    } else {
        1.0
    };
    let float_bob = (kin.time_secs * 2.4 + part.hash_phase * 4.2).sin() * 5.2;
    let float_sway = (kin.time_secs * 1.6 + part.hash_phase * 2.8).cos() * 2.4;

    // 4. Hot vertex loop (zero allocations).
    let hair_front = p.get("ParamHairFront");
    let hair_side1 = p.get("ParamHairSide1");
    let hair_side2 = p.get("ParamHairSide2");
    let hair_back1 = p.get("ParamHairBack1");
    let hair_back2 = p.get("ParamHairBack2");
    let ahoge = p.get("ParamAhoge");
    let skirt_sway = p.get("ParamSkirtSway");
    let ribbon_sway = p.get("ParamRibbonSway");
    // The clasp follows one point on the skirt. All split tassel layers
    // share the same pivot and may only swing below it.
    let clasp = if role == PartRole::WaistRibbon && anchors.has_skirt_bounds {
        eval_cubic_warp_delta(
            clamp01((root_x - anchors.skirt_x) / anchors.skirt_w.max(1.)),
            clamp01((root_y - anchors.skirt_y) / anchors.skirt_h.max(1.)),
            &kin.skirt_warp_dx,
            &kin.skirt_warp_dy,
        )
    } else {
        [0.; 2]
    };
    let cat_bounce = p.get("ParamCatEarBounce");
    let lash_wiggle = p.get("ParamLashWiggle") * manifest.render.lash_wiggle;

    let mut dst_buf = std::mem::take(&mut part.deformed_positions);
    dst_buf.resize(part.base_positions.len(), 0.0);

    let strand = part.meta.turn.strand.as_ref().and_then(|id| p.strands.get(id)).map(|motion| {
        let (root,angle) = kin.strand_root(motion.anchor,motion.rest[0]);
        (motion,root,angle)
    });
    let head_ctx = HeadVertexCtx {
        strand,
        part,
        p,
        anchors,
        kin,
        eye_globe,
        lids,
        root_x,
        root_y,
        box_cx,
        box_cy,
        is_left,
        strand_lag,
        eye_open,
        brow_cos,
        brow_sin,
        hd_root,
        side_root,
        side_top_y,
        side_h,
        p_cos,
        p_sin,
        cat_ear_perk,
        star_twinkle,
        float_bob,
        float_sway,
        hair_front,
        hair_side1,
        hair_side2,
        hair_back1,
        hair_back2,
        ahoge,
        ribbon_sway,
        cat_bounce,
        lash_wiggle,
        skip_prop_hand,
        suppress_arm_ffd,
        pendant_plumb,
        pendant_mode,
        pendant_root_delta,
    };

    let base = &part.base_positions;
    let uvs = &part.uvs;
    let rest_off = &part.vertex_offset_scratch;
    let dst = &mut dst_buf;

    for i in (0..base.len()).step_by(2) {
        let bx0 = if has_rest_offset { base[i] + rest_off[i] } else { base[i] };
        let by0 = if has_rest_offset { base[i + 1] + rest_off[i + 1] } else { base[i + 1] };
        let u = uvs[i];
        let v = uvs[i + 1];

        let (mut x, mut y) = if bust_soft {
            let bp = kin.apply_bust_field(bx0, by0);
            (bp[0], bp[1])
        } else {
            (bx0 + bust_rigid_dx, by0 + bust_rigid_dy)
        };
        let h9_start = [x, y];
        let mut h9_local = [bx0, by0];
        let mut h9_local_set = false;

        match role {
            PartRole::ArmLimb | PartRole::PropHand if arm_frame.is_some() => {
                // The shared skeleton owns articulated motion. All arm layers
                // start in one shoulder frame, without legacy limb sway.
                let arm = arm_frame.unwrap().transform([x, y]);
                if let Some(attachment) = shoulder_attachment {
                    // Match the torso field at the cap; gradually transition to
                    // the common rigid shoulder frame before reaching the elbow.
                    let body = kin.eval_body_point(x, y, 1.0, true);
                    let w = attachment.motion_weight([base[i], base[i + 1]]);
                    x = body[0] + (arm[0] - body[0]) * w;
                    y = body[1] + (arm[1] - body[1]) * w;
                } else {
                    [x, y] = arm;
                }
            }
            PartRole::BodyInner => {
                if by0 < kin.neck_collar_y {
                    [x, y] = kin.apply_neck_deform(x, y);
                } else {
                    let chest_bell = (((by0 - kin.chest_top_y) / 240.0).clamp(0.0, 1.0)
                        * std::f32::consts::PI)
                        .sin();
                    x += (u - 0.5) * chest_bell * kin.breath * 4.8;
                    [x, y] = kin.eval_body_point(x, y, 1.0, true);
                }
            }
            PartRole::BodyGeneric => {
                if part.is_neck_sub_part && by0 < kin.neck_collar_y {
                    [x, y] = kin.apply_neck_deform(x, y);
                } else {
                    let chest_bell = (v.clamp(0.0, 1.0) * std::f32::consts::PI).sin();
                    x += (u - 0.5) * chest_bell * kin.breath * 3.8;
                    [x, y] = kin.eval_body_point(x, y, 1.0, true);
                }
            }
            PartRole::JacketTorso => {
                let lapel = (u - 0.5) * (kin.breath * 7.8 + kin.bx.abs() * 3.5) * (0.35 + v * 0.65);
                let hem = skirt_sway * 7.0 * v * v.sqrt();
                [x, y] = kin.eval_body_point(x + lapel + hem, y, 1.1, true);
            }
            PartRole::SkirtPleated => {
                let d = eval_cubic_warp_delta(u, v, &kin.skirt_warp_dx, &kin.skirt_warp_dy);
                [x, y] = kin.eval_body_point(x + d[0], y + d[1], 1.05, true);
            }
            PartRole::ClothSway => {
                if anchors.has_skirt_bounds {
                    let su = clamp01((bx0 - anchors.skirt_x) / anchors.skirt_w);
                    let sv_raw = (by0 - anchors.skirt_y) / anchors.skirt_h;
                    let d = eval_cubic_warp_delta(su, clamp01(sv_raw), &kin.skirt_warp_dx, &kin.skirt_warp_dy);
                    let mut dx_s = d[0];
                    let mut dy_s = d[1];
                    if sv_raw > 1.0 {
                        let o = sv_raw - 1.0;
                        let e = o / (1.0 + 0.45 * o);
                        let drx = eval_bezier_path_1d(
                            su,
                            kin.skirt_sway_row_diff[0],
                            kin.skirt_sway_row_diff[1],
                            kin.skirt_sway_row_diff[2],
                            kin.skirt_sway_row_diff[3],
                        );
                        let dry = eval_bezier_path_1d(
                            su,
                            kin.skirt_warp_dy[12] - kin.skirt_warp_dy[8],
                            kin.skirt_warp_dy[13] - kin.skirt_warp_dy[9],
                            kin.skirt_warp_dy[14] - kin.skirt_warp_dy[10],
                            kin.skirt_warp_dy[15] - kin.skirt_warp_dy[11],
                        );
                        dx_s += 3.0 * e * drx;
                        dy_s += 3.0 * e * dry;
                    }
                    let pm = if part.is_skirt_panel { 1.0 + strand_lag * 0.35 } else { 1.0 };
                    x += dx_s * pm;
                    y += dy_s;
                    if part.is_skirt_ribbon {
                        let tp = v * v.sqrt();
                        x += ribbon_sway * 10.0 * tp;
                        y -= ribbon_sway.abs() * 2.5 * tp;
                    }
                } else {
                    let mid_w = (v * std::f32::consts::PI * 0.85).sin();
                    let tp = v * v.sqrt();
                    x += skirt_sway * (18.0 * mid_w + 26.0 * tp) + ribbon_sway * 8.0 * tp;
                    y -= skirt_sway.abs() * 5.2 * tp;
                }
                let ds = if part.is_back_layer { 0.94 } else { 1.05 };
                [x, y] = kin.eval_body_point(x, y, ds, true);
            }
            PartRole::Strap => {
                let tp = v.powf(1.55);
                let s = if is_left { 1.0 } else { -1.0 };
                x += ribbon_sway * 22.0 * tp + s * kin.breath * 2.2 * tp;
                y -= ribbon_sway.abs() * 4.5 * tp;
                let r = rotate_2d_cos_sin(x, y, root_x, root_y, p_cos, p_sin);
                [x, y] = kin.eval_body_point(r[0], r[1], 1.14, true);
            }
            PartRole::HipPouch => {
                let pw = (v / 0.42).min(1.0);
                let re = ((v - 0.32) / 0.68).max(0.0).powf(1.45);
                x += skirt_sway * 14.0 * pw + ribbon_sway * 32.0 * re;
                y -= ribbon_sway.abs() * 5.5 * re;
                let r = rotate_2d_cos_sin(x, y, root_x, root_y, p_cos, p_sin);
                [x, y] = kin.eval_body_point(r[0], r[1], 1.12, true);
            }
            PartRole::WaistRibbon => {
                let tail = clamp01((by0 - root_y) / b.h.max(1.));
                let r = rotate_2d_cos_sin(x, y, root_x, root_y, p_cos, p_sin);
                [x, y] = kin.eval_body_point(
                    r[0] + clasp[0] + ribbon_sway * 6. * tail * tail,
                    r[1] + clasp[1],
                    1.05,
                    true,
                );
            }
            PartRole::Ribbon => {
                let tp = v.powf(1.35);
                x += ((v * std::f32::consts::PI).sin() * skirt_sway * 10.0 + ribbon_sway * 34.0 * tp)
                    * (1.0 + strand_lag * 0.25);
                y -= ribbon_sway.abs() * 6.5 * tp;
                let r = rotate_2d_cos_sin(x, y, root_x, root_y, p_cos, p_sin);
                [x, y] = kin.eval_body_point(r[0], r[1], 0.96, true);
            }
            PartRole::WhaleTail => {
                let tail_sway = p.get("ParamTailSway");
                let s = v.clamp(0.0, 1.0);
                let w1 = (s * std::f32::consts::PI * 1.15).sin();
                let st = s.powf(1.55);
                x += (tail_sway * 22.0 + kin.bx * 8.0) * w1 + (tail_sway * 40.0 - kin.bx * 10.0) * st;
                y += -tail_sway.abs() * 6.5 * st + (kin.breath - 0.5) * 3.5 * s;
                let r = rotate_2d(x, y, root_x, root_y, (kin.bx * 0.06 - tail_sway * 0.14) * (s * 1.35).min(1.0));
                [x, y] = kin.eval_body_point(r[0], r[1], 0.92, true);
            }
            PartRole::ArmLimb => {
                let arm_v = clamp01((by0 - arm_top_y) / arm_h);
                x += ribbon_sway * 9.5 * arm_v.powf(1.65) * (1.0 - part.meta.follow_body);
                if (part.meta.follow_body - 1.0).abs() < 1e-4 {
                    [x, y] = kin.eval_body_point(x, y, 1.0, true);
                } else {
                    let pre = [x, y];
                    let swung = rotate_2d_cos_sin(x, y, arm_sh[0], arm_sh[1], arm_cos, arm_sin);
                    let loc = rotate_2d_cos_sin(
                        swung[0] - arm_sh[0],
                        swung[1] - arm_sh[1],
                        0.0,
                        0.0,
                        sh_cos,
                        sh_sin,
                    );
                    x = live_sh[0] + loc[0];
                    y = live_sh[1] + loc[1];
                    if part.meta.follow_body > 0.0 {
                        let own = 1.0 - part.meta.follow_body;
                        let bp = kin.eval_body_point(
                            pre[0] + (swung[0] - pre[0]) * own,
                            pre[1] + (swung[1] - pre[1]) * own,
                            1.0,
                            true,
                        );
                        x += (bp[0] - x) * part.meta.follow_body;
                        y += (bp[1] - y) * part.meta.follow_body;
                    }
                }
            }
            PartRole::LowerBody => {
                [x, y] = kin.eval_body_point(x, y, 0.98, false);
            }
            PartRole::ChestAccessory => {
                x += (u - 0.5) * kin.breath * 2.8;
                let ds = if part.is_back_layer { 0.94 } else { 1.04 };
                [x, y] = kin.eval_body_point(x, y, ds, true);
            }
            PartRole::NeckShadow => {
                let jaw_dy = kin.jaw_delta_y(bx0, by0, anchors.face_base_bounds)
                    * kin.neck_attachment_weight(bx0, by0);
                let np = kin.apply_neck_deform(x, y);
                let [dx, dy] = kin.rotate_head_vector(0.0, jaw_dy);
                x = np[0] + dx;
                y = np[1] + dy;
            }
            other => {
                let (pt, loc, loc_set) =
                    deform_head_or_prop_vertex(&head_ctx, other, i / 2, x, y, bx0, by0, u, v);
                [x, y] = pt;
                h9_local = loc;
                h9_local_set = loc_set;
            }
        }

        // Apply nested head9Axis / top-level deformer chain.
        if let Some(def_idx) = h9_def_idx {
            let lx = if h9_local_set { bx0 + h9_local[0] - h9_start[0] } else { bx0 };
            let ly = if h9_local_set { by0 + h9_local[1] - h9_start[1] } else { by0 };
            let mapped = map_deformer_point(deformer_states, def_idx, lx, ly);
            let [dx, dy] = kin.rotate_head_vector(mapped[0] - lx, mapped[1] - ly);
            x += dx * residual_gain;
            y += dy * residual_gain;
        }

        // Apply whole-body camera shift / lean field.
        if kin.body_shift.active && !defer_body_shift && arm_frame.is_none() {
            let w = if role == PartRole::PropFloat { 0.45 } else { 1.0 };
            let (shifted, _) = kin.body_shift.project(x, y, w);
            x = shifted[0];
            y = shifted[1];
        }

        dst[i] = x;
        dst[i + 1] = y;
    }

    part.deformed_positions = dst_buf;
}
