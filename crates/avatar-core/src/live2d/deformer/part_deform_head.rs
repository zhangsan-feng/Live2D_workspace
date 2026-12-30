//! Head, face, eye, mouth, hair, and prop vertex deformation helpers split out of `part_deform.rs`.

pub(super) mod hair_root;
pub(super) mod hair_shape;
pub(super) mod skin;

use super::{
    anchors::UnifiedAnchors,
    eye_gaze::EyeGlobeTransform,
    kinematics::{FrameKinematics, rotate_2d, rotate_2d_cos_sin},
    part_deform::RuntimePart,
};
use crate::live2d::{
    manifest::PartGripMode,
    math::{clamp01, eval_bezier_path_1d, eval_cubic_warp_delta},
    params::Live2DParams,
    roles::PartRole,
};

pub(crate) struct HeadVertexCtx<'a> {
    pub part: &'a RuntimePart,
    pub strand: Option<(&'a crate::live2d::strand::StrandMotion, [f32; 2], f32)>,
    pub p: &'a Live2DParams,
    pub anchors: &'a UnifiedAnchors,
    pub kin: &'a FrameKinematics,
    pub(super) lids: Option<super::eye_lids::Lids<'a>>,
    pub(super) eye_globe: EyeGlobeTransform,
    pub root_x: f32,
    pub root_y: f32,
    pub box_cx: f32,
    pub box_cy: f32,
    pub is_left: bool,
    pub strand_lag: f32,
    pub eye_open: f32,
    pub brow_cos: f32,
    pub brow_sin: f32,
    pub hd_root: [f32; 2],
    pub side_root: [f32; 2],
    pub side_top_y: f32,
    pub side_h: f32,
    pub p_cos: f32,
    pub p_sin: f32,
    pub cat_ear_perk: f32,
    pub star_twinkle: f32,
    pub float_bob: f32,
    pub float_sway: f32,
    pub hair_front: f32,
    pub hair_side1: f32,
    pub hair_side2: f32,
    pub hair_back1: f32,
    pub hair_back2: f32,
    pub ahoge: f32,
    pub ribbon_sway: f32,
    pub cat_bounce: f32,
    pub lash_wiggle: f32,
    pub skip_prop_hand: bool,
    pub suppress_arm_ffd: bool,
    pub pendant_plumb: bool,
    pub pendant_mode: Option<PartGripMode>,
    pub pendant_root_delta: [f32; 2],
}

/// Evaluates head, face, eye, mouth, hair, and prop vertex roles.
/// Returns `([x, y], h9_local, h9_local_set)`.
#[inline]
#[allow(clippy::too_many_arguments)]
pub(crate) fn deform_head_or_prop_vertex(
    ctx: &HeadVertexCtx<'_>,
    role: PartRole,
    vertex_idx: usize,
    mut x: f32,
    mut y: f32,
    bx0: f32,
    by0: f32,
    u: f32,
    v: f32,
) -> ([f32; 2], [f32; 2], bool) {
    let b = ctx.part.meta.bounds;
    let kin = ctx.kin;
    let p = ctx.p;
    let anchors = ctx.anchors;
    let mut h9_local = [bx0, by0];
    let mut h9_local_set = false;

    if let Some(point) = hair_root::project(ctx, role, vertex_idx, [bx0, by0]) {
        return point;
    }
    if let Some((motion, root, angle)) = ctx.strand {
        let [dx, dy] = ctx
            .part
            .strand_bindings
            .get(vertex_idx)
            .copied()
            .map_or_else(|| motion.offset([bx0, by0]), |bind| motion.offset_bound(bind));
        if role == PartRole::Pendant {
            let local = motion.apply_keep_out([bx0, by0], [x + dx, y + dy]);
            let [ax, ay] = motion.anchor;
            let [rx, ry] = rotate_2d(local[0], local[1], ax, ay, angle);
            return ([root[0] + rx - ax, root[1] + ry - ay], local, true);
        }
        let phase_scale = 1.0 + ctx.strand_lag * 0.25;
        let local = motion.apply_keep_out([bx0, by0], [x + dx * phase_scale, y + dy * phase_scale]);
        let mut out = kin.apply_head_transform(local[0], local[1], role);
        if matches!(
            role,
            PartRole::HairSide
                | PartRole::HairBackStrand
                | PartRole::BackHairWarp
                | PartRole::Twintail
        ) {
            out = kin.relax_hair(out[0], out[1], by0);
        }
        return (out, local, true);
    }
    if ctx.part.meta.hair_mode.as_deref() == Some("tuft") {
        let span = (ctx.root_y-b.y).max(1.);
        let outward = (bx0-ctx.root_x)*(ctx.root_x-kin.head_base_x).signum();
        let t = clamp01(((ctx.root_y-by0)+outward.max(0.)*0.35)/span);
        let side = (ctx.root_x-kin.head_base_x).signum();
        let bend = t*t;
        let local = [
            x+bend*(ctx.hair_side1*12.+ctx.hair_side2*8.+side*kin.breath*2.),
            y-bend*side*ctx.hair_side1*5.,
        ];
        return (kin.apply_head_transform(local[0],local[1],role),local,true);
    }
    if let Some(lids) = ctx.lids {
        if let Some(local) = lids.map(role, x, y, u) {
            return (
                kin.apply_eye_transform_role(local[0], local[1], ctx.is_left, role),
                local,
                true,
            );
        }
    }
    match role {
        PartRole::Twintail => {
            let s = if ctx.is_left { 1.0 } else { -1.0 };
            let span = (b.y + b.h - ctx.root_y).max(24.0);
            let gv = clamp01((by0 - ctx.root_y) / span);
            let mw = (gv * std::f32::consts::PI * 0.9).sin();
            let tw = gv.powf(1.65);
            let asym = (if ctx.is_left { 1.06 } else { 0.94 }) * (1.0 + ctx.strand_lag * 0.25);
            let s1 = (ctx.hair_back1 * 22.0 + ctx.hair_side1 * 10.0) * asym;
            let s2 = (ctx.hair_back2 * 48.0 + ctx.hair_side2 * 18.0) * asym;
            x += s1 * mw + s2 * tw + s * (kin.breath * 5.5 + ctx.hair_back2.abs() * 8.0) * tw;
            y -= s2.abs() * 0.14 * tw;
            let r = rotate_2d_cos_sin(x, y, ctx.root_x, ctx.root_y, ctx.p_cos, ctx.p_sin);
            h9_local = r;
            h9_local_set = true;
            [x, y] = kin.apply_head_transform(r[0], r[1], role);
            [x, y] = kin.relax_hair(x, y, by0);
        }
        PartRole::Butterfly => {
            x = ctx.root_x + (x - ctx.root_x) * (1.0 + ctx.cat_bounce * 0.06);
            y = ctx.root_y + (y - ctx.root_y) * (1.0 + ctx.cat_bounce.abs() * 0.04);
            let r = rotate_2d_cos_sin(x, y, ctx.root_x, ctx.root_y, ctx.p_cos, ctx.p_sin);
            h9_local = r;
            h9_local_set = true;
            [x, y] = kin.apply_head_transform(r[0], r[1], role);
        }
        PartRole::BackHairWarp => {
            let d = eval_cubic_warp_delta(u, v, &kin.back_hair_warp_dx, &kin.back_hair_warp_dy);
            let mut lx = x + d[0];
            let mut ly = y + d[1];
            if let Some(skull) = &kin.skull {
                let free = 1.0
                    - (1.0 - skull.strand_weight(bx0, by0))
                        * (4.0 * (ctx.hair_back1.abs() + ctx.hair_back2.abs())).min(1.0);
                lx = bx0 + (lx - bx0) * free;
                ly = by0 + (ly - by0) * free;
            }
            h9_local = [lx, ly];
            h9_local_set = true;
            [x, y] = kin.apply_head_transform(h9_local[0], h9_local[1], role);
            [x, y] = kin.relax_hair(x, y, by0);
        }
        PartRole::HairBackStrand => {
            let gv = if anchors.has_back_hair_bounds {
                clamp01((by0 - anchors.back_hair_top_y) / anchors.back_hair_h)
            } else {
                v
            };
            let mw = (gv * std::f32::consts::PI * 0.88).sin();
            let tw = gv.powf(1.6);
            let ps = 1.0 + ctx.strand_lag * 0.55;
            let s1 = ctx.hair_back1 * 18.0 * ps;
            let s2 = ctx.hair_back2 * 36.0 * ps;
            let spread = (bx0 - kin.head_base_x) / 220.0 * kin.breath * 5.0 * tw;
            let mut lx = x + s1 * mw + s2 * tw + spread;
            let mut ly = y - s2.abs() * 0.15 * tw;
            if let Some(skull) = &kin.skull {
                let free = 1.0
                    - (1.0 - skull.strand_weight(bx0, by0))
                        * (4.0 * (ctx.hair_back1.abs() + ctx.hair_back2.abs())).min(1.0);
                lx = bx0 + (lx - bx0) * free;
                ly = by0 + (ly - by0) * free;
            }
            h9_local = [lx, ly];
            h9_local_set = true;
            [x, y] = kin.apply_head_transform(h9_local[0], h9_local[1], role);
            [x, y] = kin.relax_hair(x, y, by0);
        }
        PartRole::CatEar | PartRole::HeadFin => {
            let s = if ctx.is_left { 1.0 } else { -1.0 };
            let flex = if let Some(skull) = &kin.skull
                && role == PartRole::CatEar
            {
                clamp01((ctx.root_y - by0) / skull.size)
            } else {
                clamp01(((ctx.root_y - by0) / b.h.max(24.0) - 0.08) / 0.92)
            };
            y = ctx.root_y + (y - ctx.root_y) * (1.0 + ctx.cat_bounce * 0.055 * flex);
            if kin.skull.is_some() && role == PartRole::CatEar {
                let near = -kin.turn_x * s * flex;
                x += (x - ctx.root_x) * near * 0.14;
                y += (y - ctx.root_y) * near * 0.085;
            }
            let r = rotate_2d(x, y, ctx.root_x, ctx.root_y, ctx.cat_ear_perk * flex);
            h9_local = r;
            h9_local_set = true;
            [x, y] = if role == PartRole::CatEar {
                kin.apply_head_transform_anchored(
                    r[0],
                    r[1],
                    role,
                    [
                        ctx.root_x,
                        ctx.root_y,
                        crate::live2d::head_turn::skull::tables::CAT_EAR_SEAT,
                    ],
                )
            } else {
                kin.apply_head_transform(r[0], r[1], role)
            };
        }
        PartRole::MaidHeaddress => {
            let ef = ((u - 0.5).abs() * 2.0).powf(1.4);
            let r = if ctx.part.is_bow_head {
                let nx = ctx.root_x + (x - ctx.root_x) * (1.0 + ctx.cat_bounce * 0.045);
                let ny = y + ctx.cat_bounce * 2.6 * ef;
                let bs = if ctx.part.side_sign != 0 || u >= 0.5 {
                    ctx.p_sin
                } else {
                    -ctx.p_sin
                };
                rotate_2d_cos_sin(nx, ny, ctx.root_x, ctx.root_y, ctx.p_cos, bs)
            } else {
                let ny = y + ctx.cat_bounce * 2.0 * ef - kin.breath * (1.0 - v);
                rotate_2d_cos_sin(x, ny, ctx.hd_root[0], ctx.hd_root[1], ctx.p_cos, ctx.p_sin)
            };
            h9_local = r;
            h9_local_set = true;
            [x, y] = kin.apply_head_transform(r[0], r[1], role);
        }
        PartRole::Ear => {
            if kin.skull.is_some() {
                let s = if ctx.is_left { 1.0 } else { -1.0 };
                x = ctx.root_x + (x - ctx.root_x) * (1.0 + kin.turn_x * s * 0.2).max(0.62);
            }
            h9_local = [x, y];
            h9_local_set = true;
            [x, y] = kin.apply_head_transform(x, y, role);
        }
        PartRole::Glasses | PartRole::FallbackHead => {
            h9_local = [x, y];
            h9_local_set = true;
            [x, y] = kin.apply_head_transform(x, y, role);
        }
        PartRole::FaceBase => {
            let d = eval_cubic_warp_delta(u, v, &kin.face_warp_dx, &kin.face_warp_dy);
            let jaw_y = kin.jaw_delta_y(bx0, by0, None);
            h9_local = [x + d[0], y + d[1] + jaw_y];
            h9_local_set = true;
            [x, y] = kin.apply_head_transform(h9_local[0], h9_local[1], role);
        }
        PartRole::FaceExtra => {
            let drop = kin.jaw_delta_y(bx0, by0, anchors.face_base_bounds);
            h9_local = [x, y + drop];
            h9_local_set = true;
            [x, y] = kin.apply_head_transform(x, y + drop, role);
        }
        PartRole::Blush => {
            let drop = if kin.contour.is_some() {
                kin.jaw_delta_y(bx0, by0, anchors.face_base_bounds)
            } else {
                0.
            };
            h9_local = [x + (u - 0.5) * kin.cheek_puff * 4.5, y - kin.sneer * 2.4 + drop];
            h9_local_set = true;
            [x, y] = kin.apply_head_transform(h9_local[0], h9_local[1], role);
        }
        PartRole::Nose => {
            if kin.sneer > 0.0 {
                x = ctx.box_cx + (x - ctx.box_cx) * (1.0 + kin.sneer * 0.10);
                y = ctx.box_cy + (y - ctx.box_cy) * (1.0 - kin.sneer * 0.18) - kin.sneer * 3.2;
            }
            h9_local = [x, y];
            h9_local_set = true;
            [x, y] = kin.apply_head_transform(x, y, role);
        }
        PartRole::EyeSclera => {
            let smile = if ctx.is_left { kin.smile_l } else { kin.smile_r };
            let eye_cy = b.y + b.h * 0.58;
            let lid_sy = 0.05 + ctx.eye_open.max(0.04) * 0.95;
            y = eye_cy + (y - eye_cy) * lid_sy;
            if smile > 0.01 && v > 0.5 {
                let arch = eval_bezier_path_1d(u, 0.0, 1.0, 1.0, 0.0);
                y -= smile * 4.2 * arch * ((v - 0.5) / 0.5);
            }
            h9_local = [x, y];
            h9_local_set = true;
            [x, y] = kin.apply_eye_transform_role(x, y, ctx.is_left, role);
        }
        PartRole::EyeIris | PartRole::EyePupil | PartRole::EyeHighlightMain | PartRole::EyeHighlightSub => {
            h9_local = ctx.eye_globe.apply(x, y);
            h9_local_set = true;
            [x, y] = kin.apply_eye_transform_role(h9_local[0], h9_local[1], ctx.is_left, role);
        }
        PartRole::EyeStarry => {
            let sx = ctx.box_cx + (x - ctx.box_cx) * ctx.star_twinkle;
            let sy = ctx.box_cy + (y - ctx.box_cy) * ctx.star_twinkle;
            let r = rotate_2d_cos_sin(sx, sy, ctx.box_cx, ctx.box_cy, ctx.p_cos, ctx.p_sin);
            h9_local = ctx.eye_globe.apply(r[0], r[1]);
            h9_local_set = true;
            [x, y] = kin.apply_eye_transform_role(h9_local[0], h9_local[1], ctx.is_left, role);
        }
        PartRole::EyeLashesUpper => {
            let smile = if ctx.is_left { kin.smile_l } else { kin.smile_r };
            let close_amt = (1.0 - ctx.eye_open).max(0.0);
            let wide_amt = (ctx.eye_open - 1.0).max(0.0);
            let dc = eval_bezier_path_1d(u, 0.55, 1.12, 1.12, 0.55);
            y += (close_amt * 18.0 * dc - wide_amt * 4.5 * dc) * anchors.eye_blink_scale;
            if smile > 0.01 {
                y += smile * 3.2 * eval_bezier_path_1d(u, 0.15, -0.45, -0.45, 0.15);
            }
            let ww = if ctx.is_left { u.powf(2.2) } else { (1.0 - u).powf(2.2) };
            y += ctx.lash_wiggle * 3.0 * ww;
            x += ctx.lash_wiggle * 1.1 * ww * if ctx.is_left { 1.0 } else { -1.0 };
            h9_local = [x, y];
            h9_local_set = true;
            [x, y] = kin.apply_eye_transform_role(x, y, ctx.is_left, role);
        }
        PartRole::EyeLashesLower => {
            let smile = if ctx.is_left { kin.smile_l } else { kin.smile_r };
            y -= smile * 4.2 * eval_bezier_path_1d(u, 0.1, 1.0, 1.0, 0.1);
            h9_local = [x, y];
            h9_local_set = true;
            [x, y] = kin.apply_eye_transform_role(x, y, ctx.is_left, role);
        }
        PartRole::EyeCrease => {
            let smile = if ctx.is_left { kin.smile_l } else { kin.smile_r };
            let close_amt = (1.0 - ctx.eye_open).max(0.0);
            let wide_amt = (ctx.eye_open - 1.0).max(0.0);
            let c = eval_bezier_path_1d(u, 0.5, 1.08, 1.08, 0.5);
            y += (close_amt * 11.0 * c - wide_amt * 5.0 * c) * anchors.eye_blink_scale
                - smile * 1.8 * c;
            h9_local = [x, y];
            h9_local_set = true;
            [x, y] = kin.apply_eye_transform_role(x, y, ctx.is_left, role);
        }
        PartRole::EyeClosed => {
            let smile = if ctx.is_left { kin.smile_l } else { kin.smile_r };
            // Scale crescent arch by eye_blink_scale so happy closed eyes form a
            // clear upward anime arc (^ ^) across both 1K and 2K+ canvases.
            y += (0.45 - smile * 1.35)
                * 9.0
                * anchors.eye_blink_scale
                * eval_bezier_path_1d(u, 0.05, 1.12, 1.12, 0.05);
            h9_local = [x, y];
            h9_local_set = true;
            [x, y] = kin.apply_eye_transform_role(x, y, ctx.is_left, role);
        }
        PartRole::EyeGeneric => {
            let sy = 0.25 + ctx.eye_open.max(0.05) * 0.75;
            y = ctx.box_cy + (y - ctx.box_cy) * sy;
            h9_local = [x, y];
            h9_local_set = true;
            [x, y] = kin.apply_eye_transform_role(x, y, ctx.is_left, role);
        }
        PartRole::Brow => {
            let by_p = p.get(if ctx.is_left {
                "ParamBrowLY"
            } else {
                "ParamBrowRY"
            });
            let bf_p = p.get(if ctx.is_left {
                "ParamBrowLForm"
            } else {
                "ParamBrowRForm"
            });
            if let Some(lids) = ctx.lids {
                y += lids.motion.squeeze * 22. * (1. - by_p.abs().max(bf_p.abs()).min(1.));
            }
            y -= bf_p * 3.8 * eval_bezier_path_1d(u, -0.3, 1.0, 1.0, -0.3);
            let r = rotate_2d_cos_sin(x, y, ctx.box_cx, ctx.box_cy, ctx.brow_cos, ctx.brow_sin);
            h9_local = [r[0], r[1] - by_p * 10.5];
            h9_local_set = true;
            [x, y] = kin.apply_head_transform(h9_local[0], h9_local[1], role);
        }
        PartRole::MouthClosed => {
            let px1 = kin.mouth_profile.px_scale;
            let cc = eval_bezier_path_1d(u, 1.0, -0.15, -0.15, 1.0);
            let rest_width = if kin.contour.is_some() { 1.0 } else { 0.92 };
            let wf = (rest_width + kin.mouth_form * 0.22 - kin.mouth_pucker * 0.36
                + kin.fine.weigh(-0.14, -0.10, 0.06, 0.0))
            .max(0.45);
            x = ctx.box_cx + (x - ctx.box_cx) * wf + kin.mouth_shift_x;
            if kin.fine.press > 0.0 {
                y = ctx.box_cy + (y - ctx.box_cy) * kin.fine.pressed(0.42);
            }
            y -= kin.mouth_form * (5.0 * px1) * cc * kin.fine.pressed(0.35);
            if kin.mouth_pucker > 0.0 {
                y += kin.mouth_pucker * (5.5 * px1) * cc;
            }
            y -= kin.mouth_x * (u - 0.5) * (6.0 * px1);
            if kin.fine.shrug > 0.0 {
                y -= kin.fine.shrug
                    * (4.4 * px1)
                    * eval_bezier_path_1d(u, -0.35, 1.0, 1.0, -0.35);
            }
            if kin.fine.upper_up > 0.0 || kin.fine.lower_down > 0.0 {
                y += kin.fine.lip_shift_y(v, 0.0, 1.8 * px1, 1.8 * px1);
            }
            h9_local = [x, y];
            h9_local_set = true;
            [x, y] = kin.apply_head_transform(x, y, role);
        }
        PartRole::MouthPout | PartRole::MouthCavity => {
            let ms = kin.mouth_shape(role, b, x, y, u, v);
            h9_local = ms;
            h9_local_set = true;
            [x, y] = kin.apply_head_transform(ms[0], ms[1], role);
        }
        PartRole::MouthTeeth => {
            let px1 = kin.mouth_profile.px_scale;
            let top_y = b.y + b.h * kin.mouth_profile.hinge_v;
            let sy = (0.55 + kin.mouth_open * 0.45 + kin.fine.upper_up * 0.18)
                * kin.fine.pressed(0.26);
            x = ctx.box_cx
                + (x - ctx.box_cx) * (kin.mouth_scale_x * 0.94).max(0.55)
                + kin.mouth_shift_x * 0.96;
            y = top_y
                + (y - top_y) * sy
                - kin.mouth_form * 1.5 * px1
                - kin.mouth_x * (u - 0.5) * 3.6 * px1
                - kin.fine.weigh(0.0, 2.2 * px1, 2.2 * px1, 0.0);
            h9_local = [x, y];
            h9_local_set = true;
            [x, y] = kin.apply_head_transform(x, y, role);
        }
        PartRole::MouthTongue => {
            let t = kin.tongue.deform_inner(
                x, y, u, v, b, kin.mouth_scale_x, kin.mouth_shift_x, kin.mouth_open,
                kin.mouth_pucker, kin.mouth_x,
            );
            h9_local = t;
            h9_local_set = true;
            [x, y] = kin.apply_head_transform(t[0], t[1], role);
        }
        PartRole::MouthTongueOut => {
            let t = kin.tongue.deform_out_layer(
                x, y, u, v, b, kin.mouth_scale_x, kin.mouth_shift_x, kin.mouth_x,
            );
            h9_local = t;
            h9_local_set = true;
            [x, y] = kin.apply_head_transform(t[0], t[1], role);
        }
        PartRole::MouthGeneric => {
            let px1 = kin.mouth_profile.px_scale;
            let sy = (0.4 + kin.mouth_open * 0.65 + kin.fine.weigh(0.0, 0.0, 0.10, 0.12))
                * kin.fine.pressed(0.30);
            x = ctx.box_cx + (x - ctx.box_cx) * kin.mouth_scale_x.max(0.5) + kin.mouth_shift_x;
            y = ctx.box_cy
                + (y - ctx.box_cy) * sy
                + kin.fine.lip_shift_y(v, 2.4 * px1, 1.4 * px1, 1.6 * px1);
            h9_local = [x, y];
            h9_local_set = true;
            [x, y] = kin.apply_head_transform(x, y, role);
        }
        PartRole::HairSide => {
            let gv = clamp01((by0 - ctx.side_top_y) / ctx.side_h);
            let mw = (gv * std::f32::consts::PI * 0.85).sin();
            let tw = gv.powf(1.75);
            let asym = (if ctx.is_left { 1.05 } else { 0.95 }) * (1.0 + ctx.strand_lag * 0.35);
            let free = kin
                .skull
                .as_ref()
                .map_or(1.0, |skull| skull.strand_weight(bx0, by0))
                * hair_root::temple_side_scale(ctx, bx0, by0);
            let sx = (ctx.hair_side1 * 15.0 * mw + ctx.hair_side2 * 30.0 * tw) * asym * free;
            let ly = -ctx.hair_side2.abs() * 6.0 * tw * free;
            let r = rotate_2d(
                x + sx,
                y + ly,
                ctx.side_root[0],
                ctx.side_root[1],
                -ctx.hair_side1 * 0.05 * free,
            );
            h9_local = r;
            h9_local_set = true;
            [x, y] = kin.apply_head_transform(r[0], r[1], role);
            [x, y] = kin.relax_hair(x, y, by0);
        }
        PartRole::HairBangs => {
            let gv = if anchors.has_bangs_bounds {
                clamp01((by0 - anchors.bangs_top_y) / anchors.bangs_h)
            } else {
                v
            };
            let tw = ((gv - 0.18) / 0.82).max(0.0).powf(1.65);
            let ps = 1.0 + ctx.strand_lag * 0.4;
            let sw = kin
                .skull
                .as_ref()
                .map_or(1.0, |skull| skull.strand_weight(bx0, by0))
                * hair_root::temple_bangs_scale(ctx, bx0);
            h9_local = [
                x + ctx.hair_front * 15.0 * tw * ps * sw,
                y - ctx.hair_front.abs() * 2.8 * tw * sw,
            ];
            h9_local_set = true;
            [x, y] = kin.apply_head_transform(h9_local[0], h9_local[1], role);
        }
        PartRole::Ahoge => {
            // Keep the root collar (including wide loop bases and scalp-hair root layers
            // like `ahoge_2`) firmly anchored to the crown so it never lifts off or exposes
            // cutouts in `hair_bangs`, while the upper arch/tip bends elastically.
            let b = ctx.part.meta.bounds;
            let root_span = (ctx.root_y - b.y).max(b.h * 0.25).max(1.0);
            let raw_h = clamp01((ctx.root_y - by0) / root_span);
            let bend_t = clamp01((raw_h - 0.24) / 0.76);
            let bend = bend_t * bend_t;
            let sway_amp = (root_span * 0.34).clamp(10.0, 24.0);
            let dx = ctx.ahoge * sway_amp * bend;
            let dy_droop = (dx * dx) / (2.0 * root_span).max(1.0);
            let dy_bounce = -ctx.cat_bounce * (root_span * 0.085) * bend;
            let nx = x + dx;
            let ny = y + dy_droop + dy_bounce;
            h9_local = [nx, ny];
            h9_local_set = true;
            [x, y] = kin.apply_head_transform(nx, ny, role);
        }
        PartRole::PropHead => {
            let r = rotate_2d_cos_sin(
                x,
                y - ctx.cat_bounce * 5.2,
                ctx.root_x,
                ctx.root_y,
                ctx.p_cos,
                ctx.p_sin,
            );
            h9_local = r;
            h9_local_set = true;
            [x, y] = kin.apply_head_transform(r[0], r[1], role);
        }
        PartRole::PropHand => {
            if !ctx.skip_prop_hand {
                let swing = if ctx.suppress_arm_ffd {
                    0.0
                } else {
                    p.get(if ctx.is_left { "ParamArmL" } else { "ParamArmR" })
                };
                let (rs, rc) = (swing * 0.14).sin_cos();
                let r = rotate_2d_cos_sin(x, y, ctx.root_x, ctx.root_y, rc, rs);
                [x, y] = kin.eval_body_point(
                    r[0] + ctx.ribbon_sway * 5.0 + swing * 10.0,
                    r[1] - kin.breath * 3.2 - swing.abs() * 4.0,
                    1.0,
                    true,
                );
            }
        }
        PartRole::PropFloat => {
            let r = rotate_2d_cos_sin(x, y, ctx.root_x, ctx.root_y, ctx.p_cos, ctx.p_sin);
            x = r[0] + ctx.float_sway + kin.ax * 0.26;
            y = r[1] + ctx.float_bob + kin.ay * 0.16;
        }
        PartRole::Pendant => {
            if ctx.pendant_plumb {
                if ctx.pendant_mode != Some(PartGripMode::Rigid) && kin.pendant_swing != 0.0 {
                    [x, y] = rotate_2d_cos_sin(x, y, ctx.root_x, ctx.root_y, ctx.p_cos, ctx.p_sin);
                }
                x += ctx.pendant_root_delta[0];
                y += ctx.pendant_root_delta[1];
            } else {
                h9_local = [x, y];
                h9_local_set = true;
                [x, y] = kin.apply_head_transform(x, y, role);
            }
        }
        PartRole::FallbackBody => {
            [x, y] = kin.eval_body_point(x, y, 1.0, true);
        }
        _ => {}
    }

    ([x, y], h9_local, h9_local_set)
}
