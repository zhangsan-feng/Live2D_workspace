//! Core 2D Live2D animation math: Bezier FFD warps, soft limits, mouth/tongue/body/head helpers.

use super::{
    manifest::{AngleFade, AngleFadeAxis, EyeGazeConfig, JawMeshConfig, PartBounds},
    roles::PartRole,
};

pub const SIMPLE_HEAD_TURN_RAD: f32 = 0.50;
const DOME_SATURATION: f32 = 0.25;
const PITCH_SHIFT_DEPTH: f32 = 0.66;
const SOFT_KNEE: f32 = 0.75;

#[inline]
pub fn clamp01(v: f32) -> f32 {
    if v.is_finite() { v.clamp(0.0, 1.0) } else { 0.0 }
}

#[inline]
pub fn smoothstep01(edge0: f32, edge1: f32, x: f32) -> f32 {
    if !x.is_finite() {
        return 0.0;
    }
    let denom = edge1 - edge0;
    let t = if denom.abs() < 1e-6 {
        0.0
    } else {
        ((x - edge0) / denom).clamp(0.0, 1.0)
    };
    t * t * (3.0 - 2.0 * t)
}

/// Evaluates a 4x4 Cubic Bezier Warp Deformer (16 control-point deltas, row-major j*4 + i).
#[inline]
pub fn eval_cubic_warp_delta(u: f32, v: f32, grid_dx: &[f32; 16], grid_dy: &[f32; 16]) -> [f32; 2] {
    let su = 1.0 - u;
    let su2 = su * su;
    let u2 = u * u;
    let bu0 = su2 * su;
    let bu1 = 3.0 * su2 * u;
    let bu2 = 3.0 * su * u2;
    let bu3 = u2 * u;

    let sv = 1.0 - v;
    let sv2 = sv * sv;
    let v2 = v * v;
    let bv0 = sv2 * sv;
    let bv1 = 3.0 * sv2 * v;
    let bv2 = 3.0 * sv * v2;
    let bv3 = v2 * v;

    let dx = bv0 * (bu0 * grid_dx[0] + bu1 * grid_dx[1] + bu2 * grid_dx[2] + bu3 * grid_dx[3])
        + bv1 * (bu0 * grid_dx[4] + bu1 * grid_dx[5] + bu2 * grid_dx[6] + bu3 * grid_dx[7])
        + bv2 * (bu0 * grid_dx[8] + bu1 * grid_dx[9] + bu2 * grid_dx[10] + bu3 * grid_dx[11])
        + bv3 * (bu0 * grid_dx[12] + bu1 * grid_dx[13] + bu2 * grid_dx[14] + bu3 * grid_dx[15]);
    let dy = bv0 * (bu0 * grid_dy[0] + bu1 * grid_dy[1] + bu2 * grid_dy[2] + bu3 * grid_dy[3])
        + bv1 * (bu0 * grid_dy[4] + bu1 * grid_dy[5] + bu2 * grid_dy[6] + bu3 * grid_dy[7])
        + bv2 * (bu0 * grid_dy[8] + bu1 * grid_dy[9] + bu2 * grid_dy[10] + bu3 * grid_dy[11])
        + bv3 * (bu0 * grid_dy[12] + bu1 * grid_dy[13] + bu2 * grid_dy[14] + bu3 * grid_dy[15]);
    [dx, dy]
}

/// Evaluates a 1D Cubic Bezier displacement along `u` in `[0, 1]`.
#[inline]
pub fn eval_bezier_path_1d(u: f32, p0: f32, p1: f32, p2: f32, p3: f32) -> f32 {
    let s = 1.0 - u;
    let s2 = s * s;
    let t2 = u * u;
    s2 * s * p0 + 3.0 * s2 * u * p1 + 3.0 * s * t2 * p2 + t2 * u * p3
}

/// Smooth soft saturation knee matching `softLimit` in `bezierWarp.ts`.
#[inline]
pub fn soft_limit(v: f32) -> f32 {
    let a = v.abs();
    if a <= SOFT_KNEE {
        return v;
    }
    let room = 0.5;
    v.signum() * (SOFT_KNEE + room * (1.0 - (-(a - SOFT_KNEE) / room).exp()))
}

#[inline]
fn hard_input(v: f32) -> f32 {
    let a = v.abs();
    if a <= SOFT_KNEE {
        return v;
    }
    let room = 0.5;
    let left = (1.0 - (a - SOFT_KNEE) / room).max(1e-6);
    v.signum() * (SOFT_KNEE - room * left.ln())
}

#[inline]
pub fn extend_soft(prev: f32, now: f32, ahead: f32) -> f32 {
    let a = hard_input(prev);
    let b = hard_input(now);
    soft_limit(b + (b - a) * ahead)
}

#[inline]
pub fn eval_angle_fade(fade: AngleFade, angle_x: f32, angle_y: f32) -> f32 {
    let along = |axis: AngleFadeAxis, angle: f32| -> f32 {
        let mut shown = 1.0;
        if let (Some(a), Some(b)) = (axis.fade_in_start, axis.fade_in_end) {
            shown *= smoothstep01(a, b, angle);
        }
        if let (Some(a), Some(b)) = (axis.fade_out_start, axis.fade_out_end) {
            shown *= 1.0 - smoothstep01(a, b, angle);
        }
        clamp01(axis.min_opacity + (axis.max_opacity - axis.min_opacity) * shown)
    };
    let mut alpha = 1.0;
    if let Some(ax) = fade.x {
        alpha *= along(ax, if angle_x.is_finite() { angle_x } else { 0.0 });
    }
    if let Some(ay) = fade.y {
        alpha *= along(ay, if angle_y.is_finite() { angle_y } else { 0.0 });
    }
    clamp01(alpha)
}

/// Shared layer depths (in eye spans) for the C∞ dome head projection.
#[inline]
pub fn simple_head_layer_depth(role: PartRole) -> f32 {
    match role {
        PartRole::EyeSclera
        | PartRole::EyeIris
        | PartRole::EyePupil
        | PartRole::EyeHighlightMain
        | PartRole::EyeHighlightSub
        | PartRole::EyeStarry
        | PartRole::EyeLashesUpper
        | PartRole::EyeLashesLower
        | PartRole::EyeCrease
        | PartRole::EyeClosed
        | PartRole::EyeGeneric
        | PartRole::Brow
        | PartRole::MouthClosed
        | PartRole::MouthPout
        | PartRole::MouthCavity
        | PartRole::MouthTeeth
        | PartRole::MouthTongue
        | PartRole::MouthTongueOut
        | PartRole::MouthGeneric
        | PartRole::Glasses
        | PartRole::PropHead => 0.24,
        PartRole::Nose => 0.30,
        PartRole::HairBangs | PartRole::MaidHeaddress | PartRole::Ahoge => 0.18,
        PartRole::HairSide => 0.12,
        PartRole::CatEar | PartRole::HeadFin | PartRole::Ear | PartRole::Butterfly => -0.06,
        PartRole::BackHairWarp | PartRole::HairBackStrand | PartRole::Twintail => -0.08,
        _ => 0.0,
    }
}

/// Projects a rest-space head point `(x, y)` on a monotonic C∞ dome surface.
#[inline]
#[allow(clippy::too_many_arguments)]
pub fn project_simple_head_point(
    x: f32,
    y: f32,
    x0: f32,
    y0: f32,
    span: f32,
    cos_yaw: f32,
    sin_yaw: f32,
    clamped_pitch: f32,
    depth_z: f32,
) -> [f32; 2] {
    let u = (x - x0) / span;
    let v = (y - y0) / span;
    let u2 = u * u;
    let inv_denom = 1.0 / (1.0 + DOME_SATURATION * u2);
    let z = -0.5 * u2 * inv_denom;
    let u_prime = u * cos_yaw + (z + depth_z) * sin_yaw;
    // The neck pivot has zero depth. Only the forward relief moves on pitch.
    let v_prime = v - clamped_pitch * PITCH_SHIFT_DEPTH * depth_z;
    [x0 + u_prime * span, y0 + v_prime * span]
}

/// Whole-body camera shift & lean field (`ParamBodyPosX/Y/Z`).
#[derive(Debug, Clone, Copy, Default)]
pub struct BodyShift {
    pub active: bool,
    pub x: f32,
    pub y: f32,
    pub z: f32,
    pub canvas_width: f32,
    pub waist_x: f32,
    pub waist_y: f32,
    pub chest_y: f32,
    pub upper_span: f32,
    pub vertical_reach: f32,
}

impl BodyShift {
    #[allow(clippy::too_many_arguments)]
    pub fn set(
        &mut self,
        pos_x: f32,
        pos_y: f32,
        pos_z: f32,
        canvas_w: f32,
        canvas_h: f32,
        waist_x: f32,
        waist_y: f32,
        neck_y: f32,
        upper_span: f32,
    ) {
        self.x = if pos_x.is_finite() { pos_x.clamp(-1.0, 1.0) } else { 0.0 };
        self.y = if pos_y.is_finite() { pos_y.clamp(-1.0, 1.0) } else { 0.0 };
        self.z = if pos_z.is_finite() { pos_z.clamp(-1.0, 1.0) } else { 0.0 };
        self.active = self.x.abs() > 1e-5 || self.y.abs() > 1e-5 || self.z.abs() > 1e-5;
        self.canvas_width = canvas_w.max(1.0);
        self.upper_span = upper_span.max(1.0);
        self.waist_x = waist_x;
        self.waist_y = waist_y;
        self.chest_y = neck_y + self.upper_span * 0.12;
        self.vertical_reach = canvas_h.max(1.0).min(self.upper_span * 2.2);
    }

    #[inline]
    pub fn project(&self, x: f32, y: f32, weight: f32) -> ([f32; 2], f32) {
        let w = weight.clamp(0.0, 1.0);
        if !self.active || w <= 0.0 {
            return ([x, y], 1.0);
        }
        let px = self.x * w;
        let py = self.y * w;
        let pz = self.z * w;
        let up = ((self.waist_y - y) / (self.upper_span * 1.15)).clamp(0.0, 1.0);
        let high = up * up * (3.0 - 2.0 * up);
        let grow_x = 1.0 + pz * (0.055 + 0.085 * high);
        let grow_y = 1.0 + pz * (0.055 + 0.075 * high);
        let sideways = px * self.canvas_width * (0.032 + 0.058 * high);
        let vertical = (if py >= 0.0 { -py * 0.042 } else { -py * 0.068 })
            * self.vertical_reach
            * (0.45 + 0.55 * high);
        let bow = pz * 0.022 * self.vertical_reach * high;
        let ox = self.waist_x + (x - self.waist_x) * grow_x + sideways;
        let oy = self.chest_y + (y - self.chest_y) * grow_y + vertical + bow;
        ([ox, oy], 0.5 * (grow_x + grow_y))
    }
}

/// Fine mouth shaping scalars for one frame.
#[derive(Debug, Clone, Copy, Default)]
pub struct MouthDetail {
    pub press: f32,
    pub shrug: f32,
    pub upper_up: f32,
    pub lower_down: f32,
    pub cavity_alpha: f32,
    pub teeth_alpha: f32,
    pub height_scale: f32,
    pub shifts: bool,
}

impl MouthDetail {
    #[allow(clippy::too_many_arguments)]
    pub fn set(
        &mut self,
        open: f32,
        funnel: f32,
        pucker: f32,
        press: f32,
        shrug: f32,
        upper_up: f32,
        lower_down: f32,
    ) {
        let open = open.clamp(0.0, 2.0);
        let funnel = funnel.clamp(0.0, 2.0);
        let pucker = pucker.clamp(0.0, 2.0);
        self.press = press.clamp(0.0, 2.0);
        self.shrug = shrug.clamp(0.0, 2.0);
        self.upper_up = upper_up.clamp(0.0, 2.0);
        self.lower_down = lower_down.clamp(0.0, 2.0);

        self.cavity_alpha = 1.0 - self.press * 0.35;
        let plain_teeth = (1.0 - pucker * 0.65 - funnel * 0.35).max(0.18);
        self.teeth_alpha = if self.press == 0.0 && self.upper_up == 0.0 {
            plain_teeth
        } else {
            (plain_teeth + self.upper_up * 0.45).clamp(0.08, 1.0) * (1.0 - self.press * 0.55)
        };
        let plain_height = (0.24 + open * 0.92 + funnel * 0.24 - pucker * 0.16).max(0.05);
        self.height_scale = if self.press == 0.0 && self.upper_up == 0.0 && self.lower_down == 0.0 {
            plain_height
        } else {
            (plain_height + self.upper_up * 0.12 + self.lower_down * 0.16)
                * (1.0 - self.press * 0.28)
        };
        self.shifts = self.shrug != 0.0 || self.upper_up != 0.0 || self.lower_down != 0.0;
    }

    #[inline]
    pub fn weigh(&self, press: f32, shrug: f32, upper_up: f32, lower_down: f32) -> f32 {
        self.press * press
            + self.shrug * shrug
            + self.upper_up * upper_up
            + self.lower_down * lower_down
    }

    #[inline]
    pub fn pressed(&self, amount: f32) -> f32 {
        1.0 - self.press * amount
    }

    #[inline]
    pub fn lip_shift_y(&self, v: f32, shrug: f32, upper_up: f32, lower_down: f32) -> f32 {
        -self.shrug * shrug - self.upper_up * upper_up * (1.0 - v) + self.lower_down * lower_down * v
    }

    #[inline]
    pub fn cavity_shift_y(&self, u: f32, v: f32) -> f32 {
        if !self.shifts {
            return 0.0;
        }
        let centre = eval_bezier_path_1d(u, 0.15, 1.0, 1.0, 0.15);
        -self.upper_up * 4.6 * centre * (1.0 - v) + self.lower_down * 5.0 * centre * v
            - self.shrug * 3.2 * (0.4 + 0.6 * centre)
    }
}

pub fn compute_mouth_open_alpha(mouth_open: f32) -> f32 {
    smoothstep01(0.03, 0.14, mouth_open.clamp(0.0, 2.0))
}

pub fn compute_pout_blend(pout_driver: f32, pout_keep: f32, has_visible_pout: bool) -> f32 {
    if !has_visible_pout {
        return 0.0;
    }
    let x = ((pout_driver - 0.36) / 0.14).clamp(0.0, 1.0);
    x * x * (3.0 - 2.0 * x) * clamp01(pout_keep)
}

pub fn compute_jaw_drive(open: f32, funnel: f32, lower_down: f32, shrug: f32) -> f32 {
    let raw = open.clamp(0.0, 2.0)
        + funnel.clamp(0.0, 2.0) * 0.24
        + lower_down.clamp(0.0, 2.0) * (2.4 / 5.8)
        - shrug.clamp(0.0, 2.0) * (2.2 / 5.8);
    if raw == 0.0 { 0.0 } else { raw.clamp(-0.45, 1.35) }
}

pub fn eval_jaw_mesh_delta_y(
    x: f32,
    y: f32,
    center_x: f32,
    jm: JawMeshConfig,
    effective_drop: f32,
) -> f32 {
    if effective_drop == 0.0 || y <= jm.pivot_y {
        return 0.0;
    }
    let half_w = jm.width * 0.5;
    if half_w <= 0.0 {
        return 0.0;
    }
    let nx = (x - center_x).abs() / half_w;
    if nx >= 1.0 {
        return 0.0;
    }
    let hx = smoothstep01(1.0, 0.0, nx);
    let bottom_y = jm.bottom_y.unwrap_or(jm.pivot_y + jm.width * 0.75);
    let span = (bottom_y - jm.pivot_y).max(1.0);
    let vy = if y <= bottom_y {
        smoothstep01(0.0, 1.0, (y - jm.pivot_y) / span)
    } else {
        let below = y - bottom_y;
        let hold = span * 0.35;
        let fade_end = span * 1.6;
        if below <= hold {
            1.0
        } else if below >= fade_end {
            0.0
        } else {
            smoothstep01(fade_end, hold, below)
        }
    };
    effective_drop * vy * hx
}

pub fn eval_default_face_extra_jaw_delta_y(
    x: f32,
    y: f32,
    face_bounds: PartBounds,
    jaw_drop_px: f32,
) -> f32 {
    if jaw_drop_px == 0.0 || face_bounds.w <= 0.0 || face_bounds.h <= 0.0 {
        return 0.0;
    }
    let u = (x - face_bounds.x) / face_bounds.w;
    if u <= 0.0 || u >= 1.0 {
        return 0.0;
    }
    let v = (y - face_bounds.y) / face_bounds.h;
    if v <= 0.0 {
        return 0.0;
    }
    let bv3 = if v <= 1.0 {
        v * v * v
    } else {
        let below = y - (face_bounds.y + face_bounds.h);
        let hold = face_bounds.h * 0.12;
        let fade = (face_bounds.h * 0.45).max(jaw_drop_px.abs() * 2.0);
        if below <= hold {
            1.0
        } else if below >= hold + fade {
            0.0
        } else {
            smoothstep01(hold + fade, hold, below)
        }
    };
    bv3 * 3.0 * u * (1.0 - u) * jaw_drop_px
}

/// Tongue-out state and deformation helpers ported from `tongue.ts`.
#[derive(Debug, Clone, Copy, Default)]
pub struct TongueFrame {
    pub out: f32,
    pub slide: f32,
    pub mouth_open_floor: f32,
    pub pout_keep: f32,
    pub has_out_layer: bool,
}

impl TongueFrame {
    pub fn set(&mut self, tongue_out: f32, has_out_layer: bool) {
        let t = clamp01(tongue_out);
        self.out = t;
        self.has_out_layer = has_out_layer;
        let x = clamp01((t - 0.08) / 0.92);
        self.slide = 1.0 - (1.0 - x) * (1.0 - x);
        let moving = t > 0.001;
        self.mouth_open_floor = if has_out_layer || !moving {
            0.0
        } else {
            smoothstep01(0.02, 0.20, t) * 0.30
        };
        self.pout_keep = if moving {
            1.0 - smoothstep01(0.06, 0.32, t)
        } else {
            1.0
        };
    }

    pub fn out_layer_alpha(&self, layer_opacity: f32, mouth_open_alpha: f32) -> f32 {
        let base = clamp01(layer_opacity);
        if base <= 0.0 || self.out <= 0.08 {
            return 0.0;
        }
        let reveal = smoothstep01(0.08, 0.12, self.out);
        if self.has_out_layer {
            base * reveal
        } else {
            base * reveal * clamp01(mouth_open_alpha)
        }
    }

    pub fn inner_alpha(&self, layer_opacity: f32, mouth_open_alpha: f32, pout_blend: f32) -> f32 {
        let shown = clamp01(layer_opacity) * clamp01(mouth_open_alpha);
        let no_pout = 1.0 - clamp01(pout_blend);
        if self.out <= 0.001 {
            return shown * no_pout;
        }
        if self.has_out_layer {
            return shown * no_pout * (1.0 - smoothstep01(0.25, 0.55, self.slide));
        }
        let stretched = smoothstep01(0.08, 0.28, self.out);
        shown * no_pout.max(stretched)
    }

    pub fn out_layer_cut(&self, box_h: f32) -> [f32; 2] {
        let h = box_h.max(1.0);
        let length = 0.90 + self.slide * 0.14;
        let tucked = (1.0 - self.slide) * h * 0.75;
        let cut_v = (0.12 * h * length + tucked) / (h * length + self.slide * 3.0);
        let feather = 1.2 / (h * length);
        [cut_v, feather]
    }

    #[allow(clippy::too_many_arguments)]
    pub fn deform_out_layer(
        &self,
        x: f32,
        y: f32,
        u: f32,
        v: f32,
        b: PartBounds,
        mouth_width_scale: f32,
        mouth_shift_x: f32,
        mouth_x: f32,
    ) -> [f32; 2] {
        let cx = b.x + b.w * 0.5;
        let root_y = b.y + b.h * 0.12;
        let down = clamp01(v);
        let width = (mouth_width_scale * 0.96).max(0.55) * (0.94 + self.slide * 0.06);
        let length = 0.90 + self.slide * 0.14;
        let tucked = -(1.0 - self.slide) * b.h * 0.75;
        [
            cx + (x - cx) * width + mouth_shift_x * 0.96 + mouth_x * 4.5 * self.slide * down * down,
            root_y + (y - root_y) * length + tucked + self.slide * 3.0 * down - mouth_x * (u - 0.5) * 2.4,
        ]
    }

    #[allow(clippy::too_many_arguments)]
    pub fn deform_inner(
        &self,
        x: f32,
        y: f32,
        u: f32,
        v: f32,
        b: PartBounds,
        mouth_width_scale: f32,
        mouth_shift_x: f32,
        mouth_open: f32,
        mouth_pucker: f32,
        mouth_x: f32,
    ) -> [f32; 2] {
        let cx = b.x + b.w * 0.5;
        let root_y = b.y + b.h * 0.15;
        let width = (mouth_width_scale * 0.95).max(0.5);
        let follow_y = root_y
            + (y - root_y) * (0.38 + mouth_open * 0.8)
            + mouth_open * 3.2
            + mouth_pucker * 2.2
            - mouth_x * (u - 0.5) * 3.6;
        let stretch = if self.has_out_layer { 0.0 } else { self.out };
        if stretch <= 0.0 {
            return [cx + (x - cx) * width + mouth_shift_x * 0.96, follow_y];
        }
        let down = clamp01(v);
        let tip = down.powf(1.35);
        let narrow = 1.0 - stretch * (0.14 + 0.16 * tip);
        let sway_x = mouth_x * 4.5 * stretch * tip;
        let root_drop = stretch * b.h * 0.12 * (1.0 - down);
        let tip_droop = stretch * (b.h * 0.52 + 8.0) * tip;
        [
            cx + (x - cx) * (width * narrow) + mouth_shift_x * 0.96 + sway_x,
            follow_y + root_drop + tip_droop,
        ]
    }
}

pub const GAZE_TRAVEL_ONE_LAYER: EyeGazeConfig = EyeGazeConfig {
    iris_x: 9.5,
    iris_up_y: 6.5,
    iris_down_y: 6.5,
    pupil_x: 9.5,
    pupil_up_y: 6.5,
    pupil_down_y: 6.5,
    highlight_main_x: 10.0,
    highlight_main_y: 6.8,
    highlight_sub_x: 9.0,
    highlight_sub_y: 6.0,
};

pub const GAZE_TRAVEL_OWN_PUPIL: EyeGazeConfig = EyeGazeConfig {
    iris_x: 4.4,
    iris_up_y: 2.4,
    iris_down_y: 3.2,
    pupil_x: 10.4,
    pupil_up_y: 6.6,
    pupil_down_y: 5.4,
    highlight_main_x: 9.2,
    highlight_main_y: 5.8,
    highlight_sub_x: 5.0,
    highlight_sub_y: 3.2,
};

#[inline]
pub fn gaze_travel(own: Option<EyeGazeConfig>, has_own_pupil: bool) -> EyeGazeConfig {
    own.unwrap_or(if has_own_pupil {
        GAZE_TRAVEL_OWN_PUPIL
    } else {
        GAZE_TRAVEL_ONE_LAYER
    })
}

#[inline]
pub fn star_alpha(layer_opacity: f32, starry: f32, shut: f32, eye_open: f32) -> f32 {
    let reveal = smoothstep01(0.0, 0.15, starry);
    let still_open = ((eye_open - 0.04) / 0.12).clamp(0.0, 1.0);
    clamp01(layer_opacity) * reveal * (1.0 - shut.max(0.0) * 1.2).max(0.0) * still_open
}

#[inline]
pub fn star_scale(starry: f32) -> f32 {
    0.35 + 0.65 * smoothstep01(0.0, 1.0, clamp01(starry))
}

#[inline]
pub fn hash_id_to_phase(id: &str) -> f32 {
    let key = id
        .strip_suffix("_upper")
        .or_else(|| id.strip_suffix("_lower"))
        .unwrap_or(id);
    // Feathered tile slices (`hair_bangs_2..16`, `hair_bangs_center_2..3`, `back_hair_2..18`)
    // belong to the same continuous artwork and must share one phase so tile seams never split.
    let key = match key.rsplit_once('_') {
        Some((stem, suffix))
            if !stem.is_empty()
                && !suffix.is_empty()
                && suffix.bytes().all(|b| b.is_ascii_digit()) =>
        {
            stem
        }
        _ => key,
    };
    let mut h: u32 = 2166136261;
    for b in key.bytes() {
        h ^= u32::from(b);
        h = h.wrapping_mul(16777619);
    }
    (h % 1000) as f32 / 500.0 - 1.0
}
