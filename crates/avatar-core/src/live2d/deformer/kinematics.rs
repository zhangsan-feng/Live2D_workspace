//! Per-frame forward kinematics, body/neck/head projection, bust field, and shared 4x4 warps.

use super::anchors::UnifiedAnchors;
use crate::live2d::{
    manifest::{JawMeshConfig, MouthProfile, PartBounds, RigManifest},
    math::{
        BodyShift, MouthDetail, SIMPLE_HEAD_TURN_RAD, TongueFrame, clamp01, compute_jaw_drive,
        compute_mouth_open_alpha, compute_pout_blend, eval_bezier_path_1d,
        eval_default_face_extra_jaw_delta_y, eval_jaw_mesh_delta_y, project_simple_head_point,
        simple_head_layer_depth, smoothstep01,
    },
    params::Live2DParams,
    roles::PartRole,
};

/// Frame-constant kinematic values computed once per frame before deforming all parts.
#[derive(Debug, Clone)]
pub struct FrameKinematics {
    pub turn_on: bool,
    pub surface: Option<crate::live2d::head_turn::Surface>,
    pub depth: Option<f32>,
    pub eye_depth: Option<f32>,
    pub time_secs: f32,
    pub ax: f32,
    pub ay: f32,
    pub turn_x: f32,
    pub turn_y: f32,
    pub az_rad: f32,
    pub bx: f32,
    pub by: f32,
    pub bz_rad: f32,
    pub breath: f32,
    pub body_pivot_x: f32,
    pub body_pivot_y: f32,
    pub neck_base_x: f32,
    pub neck_base_y: f32,
    pub neck_collar_y: f32,
    pub neck_span: f32,
    pub neck_half_width: f32,
    pub chest_top_y: f32,
    pub head_base_x: f32,
    pub head_base_y: f32,
    pub upper_span: f32,
    pub live_neck_x: f32,
    pub live_neck_y: f32,
    pub live_body_roll_at_neck: f32,
    pub neck_roll: f32,
    pub neck_follow_x: f32,
    pub collar_pinned: bool,
    pub live_head_x: f32,
    pub live_head_y: f32,
    pub cos_head_roll: f32,
    pub sin_head_roll: f32,
    pub head_own_roll: f32,
    pub body_roll_at_head: f32,
    pub simple_span: f32,
    pub simple_cos_yaw: f32,
    pub simple_sin_yaw: f32,
    pub simple_pitch: f32,
    pub hang_span: f32,
    pub hair_hang: Option<f32>,
    pub body_shift: BodyShift,
    pub open_l: f32,
    pub open_r: f32,
    pub smile_l: f32,
    pub smile_r: f32,
    pub look: [f32; 4],
    eye_centers: [[f32; 2]; 2],
    pub starry: f32,
    pub closed_factor_l: f32,
    pub closed_factor_r: f32,
    pub mouth_open: f32,
    pub mouth_form: f32,
    pub mouth_funnel: f32,
    pub mouth_pucker: f32,
    pub mouth_x: f32,
    pub fine: MouthDetail,
    pub tongue: TongueFrame,
    pub sneer: f32,
    pub cheek_puff: f32,
    pub open_alpha: f32,
    pub closed_mouth_alpha: f32,
    pub pout_alpha: f32,
    pub pout_blend: f32,
    pub mouth_scale_x: f32,
    pub mouth_scale_y: f32,
    pub mouth_shift_x: f32,
    pub mouth_profile: MouthProfile,
    pub single_topology_roundness: f32,
    pub angle_x_deg: f32,
    pub angle_y_deg: f32,
    pub jaw_mesh: Option<JawMeshConfig>,
    pub jaw_center_x: f32,
    pub jaw_drop_px: f32,
    pub jaw_mesh_delta_px: f32,
    pub pendant_swing: f32,
    pub bust_active: bool,
    pub bust_dx: f32,
    pub bust_dy: f32,
    pub bust_squash: f32,
    pub bust_l: [f32; 2],
    pub bust_r: [f32; 2],
    pub bust_radius: [f32; 2],
    pub bust_inv_radius: [f32; 2],
    pub face_warp_dx: [f32; 16],
    pub face_warp_dy: [f32; 16],
    pub back_hair_warp_dx: [f32; 16],
    pub back_hair_warp_dy: [f32; 16],
    pub skirt_warp_dx: [f32; 16],
    pub skirt_warp_dy: [f32; 16],
    pub skirt_sway_row_diff: [f32; 4],
}

impl FrameKinematics {
    pub fn prepare(
        p: &Live2DParams,
        manifest: &RigManifest,
        anchors: &UnifiedAnchors,
        time_secs: f32,
        turn_on: bool,
        has_visible_pout: bool,
        has_visible_tongue_out: bool,
    ) -> Self {
        let w = manifest.canvas_width;
        let h = manifest.canvas_height;
        let hr = manifest.head_range.unwrap_or_default();
        let ax = (p.get("ParamAngleX") / 30.0) * hr.x;
        let ay = (p.get("ParamAngleY") / 30.0) * hr.y;
        let parallax = if turn_on {
            manifest
                .head9axis
                .as_ref()
                .filter(|c| !c.deformers.is_empty())
                .map_or(1.0, |c| c.parallax_scale)
        } else {
            1.0
        };
        let turn_x = ax * parallax;
        let turn_y = ay * parallax;
        let az_rad = (p.get("ParamAngleZ") * hr.z).to_radians();
        let bx = p.get("ParamBodyAngleX") / 15.0;
        let by = p.get("ParamBodyAngleY") / 10.0;
        let bz_rad = p.get("ParamBodyAngleZ").to_radians();
        let breath = p.get("ParamBreath");

        let body_pivot_x = w * 0.5;
        let body_pivot_y = h * 0.88;
        let neck_base_x = anchors.neck_base_x;
        let neck_base_y = anchors.neck_base_y;
        let chest_top_y = neck_base_y + 8.0;
        let collar_pinned = manifest.render.collar_top.is_some();
        let head_base_x = anchors.head_base_x;
        let head_base_y = anchors.head_base_y;
        let neck_collar_y = manifest
            .render
            .collar_top
            .map(|ct| ct * h)
            .filter(|&y| y.is_finite() && y > head_base_y + 1.0)
            .unwrap_or_else(|| chest_top_y.max(head_base_y + 24.0));
        let neck_span = neck_collar_y - head_base_y;
        let upper_span = (body_pivot_y - head_base_y).max(1.0);

        let mut body_shift = BodyShift::default();
        body_shift.set(
            p.get("ParamBodyPosX"),
            p.get("ParamBodyPosY"),
            p.get("ParamBodyPosZ"),
            w,
            h,
            body_pivot_x,
            body_pivot_y,
            neck_base_y,
            upper_span,
        );

        let eye_dx = manifest.eye_l_center[0] - manifest.eye_r_center[0];
        let eye_dy = manifest.eye_l_center[1] - manifest.eye_r_center[1];
        let raw_span = eye_dx.hypot(eye_dy);
        let simple_span = if raw_span.is_finite() && raw_span > 0.0 {
            raw_span.clamp(40.0, 120.0)
        } else {
            72.0
        };
        let simple_yaw_rad = SIMPLE_HEAD_TURN_RAD * turn_x.clamp(-1.0, 1.0);
        let (simple_sin_yaw, simple_cos_yaw) = simple_yaw_rad.sin_cos();
        let simple_pitch = turn_y.clamp(-1.0, 1.0);

        // A neck field must not pull the shoulders or collar decorations sideways.
        let neck_half_width = anchors.face_base_bounds
            .map(|bounds| bounds.w * 0.40)
            .unwrap_or(raw_span.max(simple_span))
            .max(24.0);
        let hair_hang = manifest.hair_hang.or(manifest.render.hair_hang);
        let hang_span = if hair_hang.is_some() {
            simple_span
        } else {
            0.0
        };

        let mut kin = Self {
            turn_on,
            surface: None,
            depth: None,
            eye_depth: manifest.face_turn.eye_depth,
            time_secs,
            ax,
            ay,
            turn_x,
            turn_y,
            az_rad,
            bx,
            by,
            bz_rad,
            breath,
            body_pivot_x,
            body_pivot_y,
            neck_base_x,
            neck_base_y,
            neck_collar_y,
            neck_span,
            neck_half_width,
            chest_top_y,
            head_base_x,
            head_base_y,
            upper_span,
            live_neck_x: neck_base_x,
            live_neck_y: neck_base_y,
            live_body_roll_at_neck: 0.0,
            neck_roll: az_rad * 0.32,
            neck_follow_x: ax * 6.5,
            collar_pinned,
            live_head_x: head_base_x,
            live_head_y: head_base_y,
            cos_head_roll: 1.0,
            sin_head_roll: 0.0,
            head_own_roll: 0.0,
            body_roll_at_head: 0.0,
            simple_span,
            simple_cos_yaw,
            simple_sin_yaw,
            simple_pitch,
            hang_span,
            hair_hang,
            body_shift,
            open_l: p.get("ParamEyeLOpen").clamp(0.0, 1.25),
            open_r: p.get("ParamEyeROpen").clamp(0.0, 1.25),
            smile_l: clamp01(p.get("ParamEyeLSmile")),
            smile_r: clamp01(p.get("ParamEyeRSmile")),
            look: [
                (p.get("ParamEyeBallX") + p.get("ParamEyeBallDiffX")).clamp(-1.0, 1.0),
                (p.get("ParamEyeBallY") + p.get("ParamEyeBallDiffY")).clamp(-1.0, 1.0),
                (p.get("ParamEyeBallX") - p.get("ParamEyeBallDiffX")).clamp(-1.0, 1.0),
                (p.get("ParamEyeBallY") - p.get("ParamEyeBallDiffY")).clamp(-1.0, 1.0),
            ],
            eye_centers: [manifest.eye_l_center, manifest.eye_r_center],
            starry: clamp01(p.get("ParamEyeStarry")),
            closed_factor_l: 0.0,
            closed_factor_r: 0.0,
            mouth_open: 0.0,
            mouth_form: 0.0,
            mouth_funnel: 0.0,
            mouth_pucker: 0.0,
            mouth_x: 0.0,
            fine: MouthDetail::default(),
            tongue: TongueFrame::default(),
            sneer: clamp01(p.get("ParamNoseSneer")),
            cheek_puff: clamp01(p.get("ParamCheekPuff")),
            open_alpha: 0.0,
            closed_mouth_alpha: 1.0,
            pout_alpha: 0.0,
            pout_blend: 0.0,
            mouth_scale_x: 1.0,
            mouth_scale_y: 1.0,
            mouth_shift_x: 0.0,
            mouth_profile: manifest.mouth,
            single_topology_roundness: 0.0,
            angle_x_deg: p.get("ParamAngleX"),
            angle_y_deg: p.get("ParamAngleY"),
            jaw_mesh: manifest.jaw_mesh,
            jaw_center_x: manifest.mouth_center[0],
            jaw_drop_px: 0.0,
            jaw_mesh_delta_px: 0.0,
            pendant_swing: (-0.3 * p.get("ParamHeadPendant")).clamp(-0.35, 0.35),
            bust_active: false,
            bust_dx: 0.0,
            bust_dy: 0.0,
            bust_squash: 0.0,
            bust_l: [0.0; 2],
            bust_r: [0.0; 2],
            bust_radius: [1.0; 2],
            bust_inv_radius: [1.0; 2],
            face_warp_dx: [0.0; 16],
            face_warp_dy: [0.0; 16],
            back_hair_warp_dx: [0.0; 16],
            back_hair_warp_dy: [0.0; 16],
            skirt_warp_dx: [0.0; 16],
            skirt_warp_dy: [0.0; 16],
            skirt_sway_row_diff: [0.0; 4],
        };

        let [lnx, lny] = kin.eval_body_point(neck_base_x, neck_base_y, 1.0, true);
        kin.live_neck_x = lnx;
        kin.live_neck_y = lny;

        let neck_uw = ((body_pivot_y - neck_base_y) / upper_span).clamp(0.0, 1.05);
        let neck_roll_w = (0.32 + 0.68 * neck_uw).min(1.0);
        kin.live_body_roll_at_neck = bz_rad * 0.52 * neck_roll_w;
        kin.body_roll_at_head = kin.live_body_roll_at_neck;

        let neck_len_scale = 1.0 + ay * 0.14;
        let neck_vec_x = head_base_x - neck_base_x + kin.neck_follow_x;
        let neck_vec_y = (head_base_y - neck_base_y) * neck_len_scale;
        let [lhx, lhy] = rotate_2d(
            lnx + neck_vec_x,
            lny + neck_vec_y,
            lnx,
            lny,
            kin.body_roll_at_head + kin.neck_roll,
        );
        kin.live_head_x = lhx;
        kin.live_head_y = lhy;

        let mut total_head_roll = kin.body_roll_at_head + az_rad * 0.78;
        let face = &manifest.face_turn;
        if turn_on && face.version == 2 {
            let [yaw,pitch,roll] = face.world(p).degrees();
            let center = [head_base_x, head_base_y-simple_span];
            let radius = [simple_span*1.2,simple_span*1.5];
            kin.surface = Some(crate::live2d::head_turn::Surface::new(
                face, center, radius, [yaw*hr.x,pitch*hr.y,roll*hr.z],
            ));
            total_head_roll = (roll*hr.z).to_radians();
        }
        let (shr, chr) = total_head_roll.sin_cos();
        kin.cos_head_roll = chr;
        kin.sin_head_roll = shr;
        kin.head_own_roll = total_head_roll - kin.body_roll_at_head;

        let smile_closed_l = if kin.smile_l > 0.76 && kin.open_l < 0.45 {
            (kin.smile_l - 0.76) / 0.24
        } else {
            0.0
        };
        let smile_closed_r = if kin.smile_r > 0.76 && kin.open_r < 0.45 {
            (kin.smile_r - 0.76) / 0.24
        } else {
            0.0
        };
        kin.closed_factor_l =
            (if kin.open_l < 0.32 { (0.32 - kin.open_l) / 0.32 } else { 0.0 }).max(smile_closed_l);
        kin.closed_factor_r =
            (if kin.open_r < 0.32 { (0.32 - kin.open_r) / 0.32 } else { 0.0 }).max(smile_closed_r);

        kin.tongue.set(p.get("ParamMouthTongueOut"), has_visible_tongue_out);
        let mp = manifest.mouth;
        kin.mouth_open = clamp01(p.get("ParamMouthOpenY")).max(kin.tongue.mouth_open_floor) * mp.open_gain;
        kin.mouth_form = p.get("ParamMouthForm").clamp(-1.0, 1.0) * mp.form_gain;
        kin.mouth_funnel = clamp01(p.get("ParamMouthFunnel")) * mp.round_gain;
        kin.mouth_pucker = clamp01(p.get("ParamMouthPucker")) * mp.round_gain;
        kin.mouth_x = p.get("ParamMouthX").clamp(-1.0, 1.0) * mp.shift_gain;
        kin.fine.set(
            kin.mouth_open,
            kin.mouth_funnel,
            kin.mouth_pucker,
            clamp01(p.get("ParamMouthPress")) * mp.press_gain,
            clamp01(p.get("ParamMouthShrug")) * mp.press_gain,
            clamp01(p.get("ParamMouthUpperUp")) * mp.open_gain,
            clamp01(p.get("ParamMouthLowerDown")) * mp.open_gain,
        );

        let open_t = compute_mouth_open_alpha(kin.mouth_open);
        kin.open_alpha = open_t;
        kin.closed_mouth_alpha = 1.0 - open_t;
        let pout = compute_pout_blend(
            kin.mouth_pucker.max(kin.mouth_funnel),
            kin.tongue.pout_keep,
            has_visible_pout,
        );
        kin.pout_alpha = open_t * pout;
        kin.pout_blend = pout;
        let fallback_w = if has_visible_pout { 0.0 } else { 1.0 };
        let driver = kin.mouth_funnel.max(kin.mouth_pucker);
        kin.single_topology_roundness = smoothstep01(0.15, 0.72, driver) * fallback_w;

        let fine_scale = kin.fine.weigh(-0.14, -0.10, 0.08, 0.06);
        let raw_sx = 0.86 + kin.mouth_form * 0.28 - kin.mouth_funnel * 0.32 - kin.mouth_pucker * 0.38
            + fine_scale;
        let base_sx = raw_sx.clamp(0.25 + 0.19 * fallback_w, 1.45);
        kin.mouth_scale_x = if kin.single_topology_roundness > 0.0 {
            let target = (0.78 - kin.mouth_pucker * 0.18 - kin.mouth_funnel * 0.04
                + kin.mouth_form * 0.06)
                .max(0.56);
            base_sx + (target - base_sx) * kin.single_topology_roundness
        } else {
            base_sx
        };
        kin.mouth_scale_y = kin.fine.height_scale
            * (1.0 - kin.single_topology_roundness * (0.14 * kin.mouth_funnel + 0.04 * kin.mouth_pucker));
        kin.mouth_shift_x = kin.mouth_x * 7.5 * mp.px_scale;

        if let Some(bust) = manifest.bust {
            let bx_p = p.get("ParamBustX");
            let by_p = p.get("ParamBustY");
            if bust.amount > 0.0 && (bx_p.abs() + by_p.abs()) > 1e-4 {
                let amt = bust.amount.min(1.5);
                kin.bust_active = true;
                kin.bust_l = bust.left;
                kin.bust_r = bust.right;
                kin.bust_radius = bust.radius;
                kin.bust_inv_radius = [1.0 / bust.radius[0].max(1.0), 1.0 / bust.radius[1].max(1.0)];
                kin.bust_dx = bx_p * bust.radius[0] * 0.20 * amt;
                kin.bust_dy = by_p * bust.radius[1] * 0.26 * amt;
                kin.bust_squash = by_p * 0.09 * amt;
            }
        }

        let jaw_drive = compute_jaw_drive(
            kin.mouth_open,
            kin.mouth_funnel,
            kin.fine.lower_down,
            kin.fine.shrug,
        );
        if let Some(jm) = kin.jaw_mesh {
            let bottom_y = jm.bottom_y.unwrap_or(jm.pivot_y + jm.width * 0.75);
            let span = (bottom_y - jm.pivot_y).max(1.0);
            let raw = (jm.drop_px * jaw_drive).clamp(-span * 0.5, span * 0.75);
            let turn = ax.hypot(ay);
            kin.jaw_mesh_delta_px = if turn == 0.0 {
                raw
            } else {
                raw / 1.0f32.hypot(6.0 * raw * turn / jm.width.max(1.0))
            };
        } else {
            kin.jaw_drop_px = jaw_drive * 5.8 * mp.fallback_jaw_gain;
        }

        let puff_x = kin.cheek_puff * 12.0;
        let mid_lift = -kin.sneer * 2.0 - kin.fine.weigh(0.0, 0.0, 1.1, 0.0);
        kin.face_warp_dx[8] = -puff_x;
        kin.face_warp_dx[9] = -puff_x * 0.3;
        kin.face_warp_dx[10] = puff_x * 0.3;
        kin.face_warp_dx[11] = puff_x;
        kin.face_warp_dy[8] = kin.cheek_puff * 2.5;
        kin.face_warp_dy[9] = mid_lift;
        kin.face_warp_dy[10] = mid_lift;
        kin.face_warp_dy[11] = kin.cheek_puff * 2.5;
        kin.face_warp_dx[12] = -puff_x * 0.4;
        kin.face_warp_dx[15] = puff_x * 0.4;
        kin.face_warp_dy[13] = kin.jaw_drop_px;
        kin.face_warp_dy[14] = kin.jaw_drop_px;

        let s1 = p.get("ParamHairBack1") * 19.0;
        let s2 = p.get("ParamHairBack2") * 36.0;
        let breath_spread = breath * 5.2;
        for c in 0..4 {
            let side = (c as f32 - 1.5) / 1.5;
            kin.back_hair_warp_dx[4 + c] = s1 * 0.5;
            kin.back_hair_warp_dx[8 + c] = s1 * 0.95 + side * breath_spread * 0.5;
            kin.back_hair_warp_dx[12 + c] = s2 + side * breath_spread;
            kin.back_hair_warp_dy[8 + c] = -s1.abs() * 0.14;
            kin.back_hair_warp_dy[12 + c] = -s2.abs() * 0.19;
        }

        let sk1 = p.get("ParamSkirtSway");
        let sk2 = p.get("ParamSkirtSway2");
        let s_lag = sk2 - sk1;
        let m2 = (sk2 * sk2 + 0.0225).sqrt() - 0.15;
        let flare_sway = 12.0 * sk2 * sk2 + 6.0 * m2;
        let flare = flare_sway + breath * 4.0;
        for c in 0..4 {
            let side = (c as f32 - 1.5) / 1.5;
            let lee = 1.0 + 0.22 * (side * sk2).max(0.0);
            let pleat = (if c % 2 == 0 { 1.0 } else { -1.0 })
                * 2.4
                * s_lag
                * if c == 1 || c == 2 { 1.0 } else { 0.35 };
            let dx2 = 16.5 * sk1 + 4.5 * sk2 + side * flare_sway * 0.65 + pleat;
            let dx3 = 12.0 * sk1 + 24.0 * sk2 + side * flare_sway * lee + 1.5 * pleat;
            kin.skirt_warp_dx[4 + c] = 7.2 * sk1 + side * flare * 0.25;
            kin.skirt_warp_dx[8 + c] = 16.5 * sk1 + 4.5 * sk2 + side * flare * 0.65 + pleat;
            kin.skirt_warp_dx[12 + c] = 12.0 * sk1 + 24.0 * sk2 + side * flare * lee + 1.5 * pleat;
            kin.skirt_warp_dy[4 + c] = -0.8 * sk1 * sk1;
            kin.skirt_warp_dy[8 + c] = -2.2 * sk1 * sk1 - side * sk1 * 3.5;
            kin.skirt_warp_dy[12 + c] = -5.8 * sk2 * sk2 - side * sk2 * 6.0;
            kin.skirt_sway_row_diff[c] = dx3 - dx2;
        }

        kin
    }

    #[inline]
    pub fn apply_bust_field(&self, x: f32, y: f32) -> [f32; 2] {
        let mut sdx = 0.0f32;
        let mut sdy = 0.0f32;
        let mut wsum = 0.0f32;
        for side in 0..2 {
            let c = if side == 0 { self.bust_l } else { self.bust_r };
            let lx = (x - c[0]) * self.bust_inv_radius[0];
            let ly = (y - c[1]) * self.bust_inv_radius[1];
            let d2 = lx * lx + ly * ly;
            if d2 >= 1.0 {
                continue;
            }
            let f = 1.0 - d2;
            let w = f * f;
            let t = ((ly + 1.0) / 1.6).clamp(0.0, 1.0);
            let wh = w * (0.35 + 0.65 * t * t * (3.0 - 2.0 * t));
            sdx += self.bust_dx * wh - lx * self.bust_radius[0] * self.bust_squash * 0.5 * wh;
            sdy += self.bust_dy * wh + ly * self.bust_radius[1] * self.bust_squash * wh;
            wsum += wh;
        }
        if wsum > 1.0 {
            sdx /= wsum;
            sdy /= wsum;
        }
        [x + sdx, y + sdy]
    }

    #[inline]
    pub fn eval_body_point(&self, x_in: f32, y_in: f32, depth_parallax: f32, apply_breath: bool) -> [f32; 2] {
        let uw = ((self.body_pivot_y - y_in) / self.upper_span).clamp(0.0, 1.05);
        let nx = x_in + self.bx * 16.0 * uw * depth_parallax;
        let lift = self.by * 8.5 * uw;
        let ny = y_in - lift * depth_parallax - if apply_breath { self.breath * 7.2 * uw } else { 0.0 };
        let squeeze_x = self.bx.abs() * 0.05;
        let nx = self.body_pivot_x + (nx - self.body_pivot_x) * (1.0 - squeeze_x * uw);
        let uw_roll = (0.32 + 0.68 * uw).min(1.0);
        let roll_theta = self.bz_rad * 0.52 * uw_roll;
        rotate_2d(nx, ny, self.body_pivot_x, self.body_pivot_y, roll_theta)
    }

    /// Smooth attachment weight: the collar stays in body space, the upper
    /// neck follows the same projected head frame, and the shoulders stay put.
    #[inline]
    pub fn neck_attachment_weight(&self, x: f32, y: f32) -> f32 {
        let t = ((self.neck_collar_y - y) / self.neck_span).clamp(0.0, 1.0);
        let vertical = t * t * (3.0 - 2.0 * t);
        let center_x = self.neck_base_x + (self.head_base_x - self.neck_base_x) * t;
        let lateral = 1.0 - smoothstep01(
            self.neck_half_width,
            self.neck_half_width * 1.5,
            (x - center_x).abs(),
        );
        vertical * lateral
    }

    #[inline]
    pub fn apply_neck_deform(&self, x: f32, y: f32) -> [f32; 2] {
        let body = self.eval_body_point(x, y, 1.0, true);
        let weight = self.neck_attachment_weight(x, y);
        if weight <= 0.0 {
            return body;
        }
        let head = self.apply_head_transform(x, y, PartRole::FaceBase);
        [
            body[0] + (head[0] - body[0]) * weight,
            body[1] + (head[1] - body[1]) * weight,
        ]
    }

    #[inline]
    pub fn apply_head_transform(&self, x: f32, y: f32, role: PartRole) -> [f32; 2] {
        let depth = self.depth.unwrap_or_else(|| simple_head_layer_depth(role));
        if let Some(surface) = self.surface {
            return self.place(surface.project([x,y],depth,None));
        }
        let proj = project_simple_head_point(
            x,
            y,
            self.head_base_x,
            self.head_base_y,
            self.simple_span,
            self.simple_cos_yaw,
            self.simple_sin_yaw,
            self.simple_pitch,
            depth,
        );
        self.place(proj)
    }

    /// Base layers in the same frame, before the authored deformer residual.
    pub fn compare_head_bases(&self, point: [f32; 2], role: PartRole) -> [[f32; 2]; 2] {
        let mut legacy = self.clone();
        legacy.surface = None;
        [
            legacy.apply_head_transform(point[0],point[1],role),
            self.apply_head_transform(point[0],point[1],role),
        ]
    }

    fn place(&self, proj: [f32; 2]) -> [f32; 2] {
        let rx = proj[0] - self.head_base_x;
        let ry = proj[1] - self.head_base_y;
        [
            self.live_head_x + rx * self.cos_head_roll - ry * self.sin_head_roll,
            self.live_head_y + rx * self.sin_head_roll + ry * self.cos_head_roll,
        ]
    }

    /// Project each eye as a coherent local plane. The centers follow the
    /// head dome, but both eye assemblies share the same local foreshortening.
    #[inline]
    pub(super) fn apply_eye_transform(&self, x: f32, y: f32, is_left: bool) -> [f32; 2] {
        let [ex, ey] = self.eye_centers[if is_left { 0 } else { 1 }];
        if let Some(surface) = self.surface {
            let depth = self.eye_depth.unwrap_or_else(|| simple_head_layer_depth(PartRole::EyeSclera));
            return self.place(surface.project([x,y],depth,Some([ex,ey])));
        }
        let [cx, cy] = self.apply_head_transform(ex, ey, PartRole::EyeSclera);
        let dx = (x - ex) * self.simple_cos_yaw;
        let dy = y - ey;
        [
            cx + dx * self.cos_head_roll - dy * self.sin_head_roll,
            cy + dx * self.sin_head_roll + dy * self.cos_head_roll,
        ]
    }

    #[inline]
    pub fn strand_root(&self, anchor: [f32; 2], tangent: [f32; 2]) -> ([f32; 2], f32) {
        let [dx,dy] = tangent;
        let length = dx.hypot(dy);
        let position = self.apply_head_transform(anchor[0],anchor[1],PartRole::HairSide);
        let end = self.apply_head_transform(anchor[0]+dx/length,anchor[1]+dy/length,PartRole::HairSide);
        let angle = (end[1]-position[1]).atan2(end[0]-position[0])-dy.atan2(dx);
        (position,angle)
    }

    pub fn relax_hair(&self, x: f32, y: f32, rest_y: f32) -> [f32; 2] {
        if self.hang_span <= 0.0 {
            return [x, y];
        }
        let below = (rest_y - self.neck_base_y).max(0.0);
        if let Some(hang) = self.hair_hang {
            let weight = (below / (4.0 * self.hang_span)).min(1.0);
            let w = hang * weight * weight * (3.0 - 2.0 * weight);
            rotate_2d(x, y, self.live_head_x, self.live_head_y, -self.head_own_roll * w)
        } else {
            let weight = (below / (2.0 * self.hang_span)).min(1.0);
            [
                x + below * self.sin_head_roll * weight * 0.58,
                y + below * (1.0 - self.cos_head_roll) * weight * 0.58,
            ]
        }
    }

    #[inline]
    pub fn jaw_delta_y(&self, x: f32, y: f32, default_bounds: Option<PartBounds>) -> f32 {
        if let Some(jm) = self.jaw_mesh {
            eval_jaw_mesh_delta_y(x, y, self.jaw_center_x, jm, self.jaw_mesh_delta_px)
        } else if let Some(fb) = default_bounds {
            eval_default_face_extra_jaw_delta_y(x, y, fb, self.jaw_drop_px)
        } else {
            0.0
        }
    }

    #[inline]
    pub fn mouth_shape(&self, role: PartRole, b: PartBounds, px: f32, py: f32, u: f32, v: f32) -> [f32; 2] {
        let px1 = self.mouth_profile.px_scale;
        let cx = b.x + b.w * 0.5;
        if role == PartRole::MouthPout {
            let sx = (0.72 + self.mouth_funnel * 0.4 - self.mouth_pucker * 0.2
                - self.fine.weigh(0.14, 0.08, 0.0, 0.0))
                .max(0.42);
            let sy = (0.52 + self.mouth_open * 0.68 + self.mouth_funnel * 0.16
                - self.mouth_pucker * 0.14
                + self.fine.weigh(0.0, 0.0, 0.10, 0.12))
                * self.fine.pressed(0.30);
            let cy = b.y + b.h * 0.5;
            return [
                cx + (px - cx) * sx + self.mouth_shift_x * 0.85,
                cy + (py - cy) * sy + self.fine.lip_shift_y(v, 3.0 * px1, 1.6 * px1, 1.8 * px1),
            ];
        }
        let top_y = b.y + b.h * self.mouth_profile.hinge_v;
        let corner_lift = eval_bezier_path_1d(u, 1.0, 0.0, 0.0, 1.0) * (1.0 - v * 0.65);
        let r = self.single_topology_roundness;
        let (local_sx, local_sy, damp) = if r > 0.0 {
            let uc = 2.0 * clamp01(u) - 1.0;
            let vc = 2.0 * clamp01(v) - 1.0;
            let sx = self.mouth_scale_x.max(0.42) * (1.0 + r * 0.14 * (1.0 - vc * vc - 0.5));
            let sy = self.mouth_scale_y * (1.0 - r * 0.26 * uc * uc);
            let d = if self.mouth_form < 0.0 { 1.0 - r * 0.72 } else { 1.0 - r * 0.35 };
            (sx, sy, d)
        } else {
            (self.mouth_scale_x.max(0.42), self.mouth_scale_y, 1.0)
        };
        let mut lift_px = 4.2 * px1 * damp;
        if self.mouth_form < 0.0 && b.h > 0.0 {
            lift_px = lift_px.min((b.h * local_sy.max(0.0) * 1.1).max(0.0));
        }
        let ox = cx + (px - cx) * local_sx + self.mouth_shift_x;
        let oy = top_y + (py - top_y) * local_sy
            - self.mouth_form * lift_px * corner_lift
            - self.mouth_x * (u - 0.5) * 4.8 * px1
            + self.fine.cavity_shift_y(u, v) * px1;
        [ox, oy]
    }
}

#[inline]
pub fn rotate_2d(x: f32, y: f32, px: f32, py: f32, rad: f32) -> [f32; 2] {
    if rad.abs() < 1e-7 {
        return [x, y];
    }
    let (s, c) = rad.sin_cos();
    rotate_2d_cos_sin(x, y, px, py, c, s)
}

#[inline]
pub fn rotate_2d_cos_sin(x: f32, y: f32, px: f32, py: f32, c: f32, s: f32) -> [f32; 2] {
    let dx = x - px;
    let dy = y - py;
    [px + dx * c - dy * s, py + dx * s + dy * c]
}

#[cfg(test)]
#[path = "kinematics_tests.rs"]
mod tests;
