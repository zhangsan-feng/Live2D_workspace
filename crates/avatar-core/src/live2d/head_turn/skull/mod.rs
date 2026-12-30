//! Upstream `SkullSurface` 2.5D head projection ported from
//! `.upstream/langcore-live2d-studio/src/engine/webglRenderer.ts`.
//!
//! Projects every head vertex in the portrait's eye-line coordinate frame
//! (interocular span units), reshapes the face silhouette row-by-row via
//! reference-measured `TURN_NEAR`/`TURN_FAR` tables, rounds the lower jaw
//! naturally on pitch without cone-chin stretching, and aligns hair/forehead
//! through `HAIR_KEYFORMS`.

pub mod tables;

use std::sync::Arc;

use super::{
    contour::Profile,
    hair_keyforms::{HairKind, hair_keyform_offset},
};
use crate::live2d::{
    manifest::RigManifest,
    roles::{PartRole, is_eye_role, is_mouth_role},
};
use tables::{
    EYE_FAR_DOWN, EYE_FAR_UP, EYE_NEAR_DOWN, EYE_OPEN_DOWN, EYE_OPEN_UP, EYE_SWAY, MOUTH_SWAY,
    NOSE_SWAY, TILT_DOWN, TILT_UP, TURN_FAR, TURN_NEAR, TURN_RAD, TURN_SQUEEZE, sample_table,
    turn_shift,
};

#[inline]
fn smooth(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

#[inline]
fn hair_kind_of(role: PartRole) -> Option<HairKind> {
    match role {
        PartRole::HairBangs | PartRole::CatEar => Some(HairKind::Bangs),
        PartRole::HairSide => Some(HairKind::Side),
        PartRole::BackHairWarp | PartRole::HairBackStrand => Some(HairKind::Back),
        PartRole::Ahoge | PartRole::HeadFin | PartRole::MaidHeaddress | PartRole::PropHead => {
            Some(HairKind::Headwear)
        }
        _ => None,
    }
}

#[derive(Debug, Clone)]
pub struct SkullSurface {
    pub chin: f32,
    pub mouth: f32,
    pub eye_angle: f32,
    pub active: bool,
    cx: f32,
    cy: f32,
    c: f32,
    s: f32,
    pub size: f32,
    sin_x: f32,
    cos_x: f32,
    sin_y: f32,
    cos_y: f32,
    yaw: f32,
    pitch: f32,
    pub pivot_u: f32,
    pub neck_u: f32,
    pub neck_v: f32,
    pub hair_analytic: bool,
    pub profile: Option<Arc<Profile>>,
}

impl SkullSurface {
    /// Builds the per-frame `SkullSurface` in the portrait's eye-line frame.
    /// `yaw` and `pitch` are normalized to `[-1, 1]` at `±30°`.
    pub fn prepare(
        manifest: &RigManifest,
        span: f32,
        yaw: f32,
        pitch: f32,
        neck_u: f32,
        neck_v: f32,
    ) -> Self {
        let [a, b] = manifest.eye_l_center;
        let [d, e] = manifest.eye_r_center;
        let cx = (a + d) * 0.5;
        let cy = (b + e) * 0.5;
        let active = span > 0.0;
        let size = span.max(1.0);
        let angle = (b - e).atan2(a - d);
        let (s, c) = angle.sin_cos();
        let chin = manifest.face_turn.chin_height.clamp(0.5, 1.5);
        let mouth = (((manifest.mouth_center[1] - cy) * c - (manifest.mouth_center[0] - cx) * s)
            / size)
            .max(0.35);
        let lift = pitch * 0.295;
        let turn = yaw.abs().min(1.0);
        let sin_x = TURN_RAD.sin() * yaw.signum() * turn;
        let cos_x = 1.0 - (1.0 - TURN_SQUEEZE) * turn;
        let (sin_y, cos_y) = lift.sin_cos();
        let pivot_u = if active { 0.075 * yaw } else { 0.0 };
        let hair_analytic = manifest.face_turn.hair_model != "keyform";
        let profile = manifest
            .face_turn
            .profile
            .as_ref()
            .filter(|_| manifest.face_turn.contour.enabled)
            .cloned();

        Self {
            chin,
            mouth,
            eye_angle: angle,
            active,
            cx,
            cy,
            c,
            s,
            size,
            sin_x,
            cos_x,
            sin_y,
            cos_y,
            yaw,
            pitch,
            pivot_u,
            neck_u,
            neck_v,
            hair_analytic,
            profile,
        }
    }

    #[inline]
    pub fn strand_weight(&self, x: f32, y: f32) -> f32 {
        let v = (-(x - self.cx) * self.s + (y - self.cy) * self.c) / self.size;
        smooth((v + 0.55) / 1.4)
    }

    /// Converts an eye-line vertical coordinate `v` to front-view outline edges `[l0, r0]`
    /// in eye-line `u` units, plus normalized height `f` in `[0, 1]` and front width in `u`.
    #[inline]
    fn profile_row(&self, p: &Profile, v: f32) -> ([f32; 2], f32, f32, f32) {
        let y = self.cy + v * self.size * self.c;
        let [lx, rx] = if p.rows.len() < 2 {
            p.rows.first().copied().unwrap_or([self.cx - 1.0, self.cx + 1.0])
        } else {
            let index = ((y - p.top) / p.step).clamp(0.0, (p.rows.len() - 1) as f32);
            let i = (index as usize).min(p.rows.len() - 2);
            let frac = index - i as f32;
            [
                p.rows[i][0] + (p.rows[i + 1][0] - p.rows[i][0]) * frac,
                p.rows[i][1] + (p.rows[i + 1][1] - p.rows[i][1]) * frac,
            ]
        };
        let l0 = ((lx - self.cx) * self.c + (y - self.cy) * self.s) / self.size;
        let r0 = ((rx - self.cx) * self.c + (y - self.cy) * self.s) / self.size;
        let top_v = (p.top - self.cy) * self.c / self.size;
        let bot_v = (p.chin - self.cy) * self.c / self.size;
        let f = (v - top_v) / (bot_v - top_v).max(1e-3);
        let width_u = p.width / self.size;
        ([l0, r0], f, width_u, bot_v)
    }

    /// Projects a canvas point `(x, y)` through the 2.5D skull surface.
    /// `anchor` optionally locks a rigid headwear/cat-ear part to `(anchor_x, anchor_y, lift)`.
    pub fn project(
        &self,
        [x, y]: [f32; 2],
        role: PartRole,
        feature: bool,
        anchor: Option<[f32; 3]>,
    ) -> [f32; 2] {
        if self.yaw == 0.0 && self.pitch == 0.0 {
            return [x, y];
        }
        let u = ((x - self.cx) * self.c + (y - self.cy) * self.s) / self.size;
        let v = (-(x - self.cx) * self.s + (y - self.cy) * self.c) / self.size;
        let anchor_uv = anchor.map(|[ax, ay, lift]| {
            let au = ((ax - self.cx) * self.c + (ay - self.cy) * self.s) / self.size;
            let av = (-(ax - self.cx) * self.s + (ay - self.cy) * self.c) / self.size - lift;
            [au, av]
        });
        let [mut du, dv] = self.offset(u, v, role, feature, anchor_uv, false);

        // Blush is paint on the cheek: it narrows with the face instead of spilling past it.
        let face_role = matches!(
            role,
            PartRole::FaceBase | PartRole::FaceExtra | PartRole::Blush
        );
        if let Some(p) = &self.profile
            && self.yaw != 0.0
            && (face_role || role == PartRole::Ear)
        {
            let ([l0, r0], f, p_width, p_bot) = self.profile_row(p, v);
            let yaw = self.yaw;
            let w = p_width * yaw.signum();
            let near = turn_shift(&TURN_NEAR, yaw, self.pitch, f);
            let far = turn_shift(&TURN_FAR, yaw, self.pitch, f);

            // Targets are relative to the same pitch without the turn.
            let du_l_level = self.offset(l0, v, role, false, None, true)[0];
            let mut target_l = du_l_level + w * if yaw > 0.0 { near } else { far } - self.pivot_u;
            let du_r_level = self.offset(r0, v, role, false, None, true)[0];
            let mut target_r = du_r_level + w * if yaw > 0.0 { far } else { near } - self.pivot_u;

            // A turn narrows a row but never folds it.
            let w0 = r0 - l0;
            let fold = 0.35 * w0 - (w0 + target_r - target_l);
            if fold > 0.0 {
                target_l -= fold * 0.5;
                target_r += fold * 0.5;
            }

            let c_l = target_l - self.offset(l0, v, role, false, None, false)[0];
            let c_r = target_r - self.offset(r0, v, role, false, None, false)[0];

            // Wide rows reshape edges while the middle keeps its rotation; narrow rows
            // near the chin move cohesively between their edges so the tip never pinches.
            let t = (u - l0) / w0.max(1e-3);
            let mut corr = c_l * (1.0 - smooth(t / 0.65)) + c_r * smooth((t - 0.35) / 0.65);
            let narrow = 1.0 - smooth((w0 / p_width.max(1e-3) - 0.25) / 0.45);
            if narrow > 0.0 {
                let tu = (u - (l0 + r0) * 0.5) / w0.max(0.12 * p_width) + 0.5;
                corr += (c_l + (c_r - c_l) * smooth(tu) - corr) * narrow;
            }
            if !face_role {
                let outside = (l0 - u).max(u - r0).max(0.0);
                corr *= (1.0 - smooth(outside / 0.6)) * (1.0 - smooth((v - p_bot) / 0.5));
            }
            du += corr;
        }

        [
            x + (du * self.c - dv * self.s) * self.size,
            y + (du * self.s + dv * self.c) * self.size,
        ]
    }

    fn offset(
        &self,
        mut u: f32,
        mut v: f32,
        role: PartRole,
        feature: bool,
        anchor_uv: Option<[f32; 2]>,
        level_only: bool,
    ) -> [f32; 2] {
        let (sin_x, cos_x, yaw) = if level_only {
            (0.0, 1.0, 0.0)
        } else {
            (self.sin_x, self.cos_x, self.yaw)
        };

        if let Some(kind) = hair_kind_of(role) {
            let anchored = anchor_uv.is_some();
            if let Some([au, av]) = anchor_uv {
                u = au;
                v = av;
            }
            if self.hair_analytic {
                return self.analytic_hair_offset(kind, u, v, sin_x, cos_x);
            }
            let [hdu, hdv] = hair_keyform_offset(kind, u, v, yaw, self.pitch, anchored);
            return [hdu - self.neck_u, hdv - self.neck_v];
        }

        let cap = 1.0 - smooth((v + 1.0) / 0.85);
        let side = u.abs().min(1.24);
        let rim = smooth((side - 0.56) / 0.53);
        let jaw = smooth((v - 0.18) / 0.83);
        let shell = 0.32 - 0.12 * side * side;
        let temple = 0.28 + 0.06 * jaw;
        let cheek = temple + (1.0 - rim) * (0.43 - 0.28 * jaw);
        let (mut z, curvature) = if feature || role == PartRole::Blush {
            let lips_z = is_mouth_role(role);
            let z_feat = 0.83 - 0.42 * side * side - 0.12 * jaw
                + if role == PartRole::Nose {
                    0.12
                } else if lips_z {
                    0.07
                } else {
                    0.0
                };
            (z_feat, 1.0)
        } else if matches!(role, PartRole::FaceBase | PartRole::FaceExtra) {
            (cheek, 0.6)
        } else if role == PartRole::Ear {
            (cheek, 0.0)
        } else {
            (0.39, 0.0)
        };
        z += (shell - z) * cap;

        // Rotate around the skull, retaining volume at the silhouette.
        let h = v + 0.34;
        let dz = z * self.cos_y + h * self.sin_y * 0.24;
        let flatten = if feature || role == PartRole::Blush {
            1.0
        } else {
            0.42 + 0.58 * curvature * (1.0 - rim) * (1.0 - cap)
        };
        let mut du = u * (cos_x - 1.0) * flatten + dz * sin_x + self.pivot_u;

        // Lean of the face's horizontal lines; positive lowers the side toward +u.
        let tilt = -sin_x * (TILT_UP * self.sin_y.max(0.0) + TILT_DOWN * (-self.sin_y).max(0.0));
        let mut dv = h * (self.cos_y - 1.0) * 0.65 - z * self.sin_y + tilt * u * 0.74;

        let up = self.pitch.max(0.0);
        let down = (-self.pitch).max(0.0);
        let depth = self.chin;
        let lower = smooth((v / depth - 0.25) / 0.73);
        let turn = yaw;
        let cross = tilt * u;
        let a = turn.abs().min(1.0);
        let chin_lift = depth * up * a * (1.6 - 0.6 * a) * lower;

        if feature || role == PartRole::Blush {
            let nose = role == PartRole::Nose;
            let lips = is_mouth_role(role);
            if feature {
                let table = if nose {
                    &NOSE_SWAY
                } else if lips {
                    &MOUTH_SWAY
                } else {
                    &EYE_SWAY
                };
                let sway = sample_table(table, (self.pitch + 1.0) * 0.5);
                du += dz * sin_x * (sway - 1.0);
            }
            let center = if lips {
                self.mouth
            } else if nose {
                self.mouth * 0.5
            } else {
                0.0
            };
            let eye = is_eye_role(role);
            let yaw_sign = if yaw > 0.0 {
                1.0
            } else if yaw < 0.0 {
                -1.0
            } else {
                0.0
            };
            let far_eye = smooth((u * yaw_sign + 0.2) / 0.4);
            let turned = yaw.abs().min(1.0);
            let eye_open = EYE_OPEN_UP * up
                + EYE_OPEN_DOWN * down
                + turned
                    * (far_eye * (EYE_FAR_UP * up - EYE_FAR_DOWN * down)
                        + (1.0 - far_eye) * EYE_NEAR_DOWN * down);
            let foreshorten = (v - center)
                * if eye {
                    eye_open
                } else {
                    0.11 * up * up + 0.095 * down * down
                };
            let arc = (side * side).min(1.0);
            let rise = if nose {
                0.16
            } else if lips {
                0.145
            } else {
                0.125
            };
            let fall = if nose {
                0.23
            } else if lips {
                0.20
            } else {
                0.225
            };
            dv = depth * ((fall - 0.066 * arc) * down - (rise - 0.095 * arc) * up) - foreshorten
                + cross
                - 0.07 * chin_lift;
            if matches!(
                role,
                PartRole::EyeIris
                    | PartRole::EyePupil
                    | PartRole::EyeHighlightMain
                    | PartRole::EyeHighlightSub
                    | PartRole::EyeStarry
            ) {
                dv += depth * (0.022 * down - 0.012 * up);
            }
            du += turn
                * if nose {
                    0.058
                } else if lips {
                    0.04
                } else {
                    0.01
                };
            du -= u * (0.035 * up * up + 0.018 * down * down);
        } else if matches!(
            role,
            PartRole::FaceBase | PartRole::FaceExtra | PartRole::Ear
        ) {
            let cheek_band = smooth((v / depth + 0.26) / 0.70);
            let contour = smooth((v / depth - 0.55) / 0.45);
            let face_weight = (1.0 - cap)
                * (1.0 - smooth((side - 1.06) / 0.34))
                * (1.0 - smooth((v / depth - 0.96) / 0.42));
            // Looking up, the chin stays nearly put while the features rise.
            // Looking down, the chin moves less than the upper face so it never stretches into a cone.
            let jaw_y = depth
                * (down * (0.17 - 0.115 * lower) - up * (0.20 - 0.235 * lower))
                * (1.0 - 0.8 * rim)
                + if self.sin_y > 0.0 {
                    cross * (1.0 - lower)
                } else {
                    cross * (1.0 - 0.6 * lower)
                }
                - 0.09 * chin_lift;
            dv += face_weight * (jaw_y - dv);

            // Looking up rounds the lower jaw from a V into a U.
            let eye_band = smooth((v / depth + 0.45) / 0.45) * (1.0 - smooth((v / depth - 0.3) / 0.4));
            let under_jaw = smooth((v / depth - 0.2) / 0.45);
            du += face_weight
                * (u * (0.085 * up * eye_band
                    + 0.145 * up * under_jaw
                    + 0.06 * up * contour
                    - 0.035 * down * cheek_band)
                    + turn * (0.14 * contour - 0.038 * rim));

            // Far side of a turned face: cheek under eye tucks in toward cheekbone.
            let turn_sign = if turn > 0.0 {
                1.0
            } else if turn < 0.0 {
                -1.0
            } else {
                0.0
            };
            let far = smooth((u * turn_sign - 0.45) / 0.5);
            let under =
                smooth((v / depth - 0.05) / 0.3) * (1.0 - smooth((v / depth - 0.62) / 0.3));
            du -= face_weight
                * turn
                * far
                * (0.075 * under - 0.03 * (1.0 - smooth((v / depth + 0.1) / 0.3)));
        }

        if matches!(role, PartRole::FaceBase | PartRole::FaceExtra) {
            // Forehead lies under the fringe: match the fringe so skin never exposes above
            // the eyebrows or pokes past the crown.
            let under = if self.hair_analytic {
                smooth((-0.45 - v) / 0.65)
            } else {
                smooth((-0.95 - v) / 0.65)
            };
            if under > 0.0 {
                let [fdu, fdv] = if self.hair_analytic {
                    self.analytic_hair_offset(HairKind::Bangs, u, v, sin_x, cos_x)
                } else {
                    let [hdu, hdv] =
                        hair_keyform_offset(HairKind::Bangs, u, v, yaw, self.pitch, false);
                    [hdu - self.neck_u, hdv - self.neck_v]
                };
                du += (fdu - du) * under;
                dv += (fdv - dv) * under;
            }
        }

        [du, dv]
    }

    /// Fold-free analytic `HeadSolid` + `RearHair` projection for rigs declaring
    /// `faceTurn.hairModel = "analytic"` (long multi-layer hair, bangs, ahoge, side locks).
    fn analytic_hair_offset(
        &self,
        kind: HairKind,
        u: f32,
        v: f32,
        sin_x: f32,
        cos_x: f32,
    ) -> [f32; 2] {
        let u_eff = u / (1.0 + 0.18 * u * u).sqrt();
        let s_u = u.abs().min(1.6);
        let front_z =
            (0.64 * (-0.42 * s_u * s_u).exp() + 0.14) * (1.0 - 0.25 * smooth((-1.2 - v) / 1.2));
        let up = self.pitch.max(0.0);
        let down = (-self.pitch).max(0.0);
        let depth = self.chin;
        let tilt = -sin_x * (TILT_UP * self.sin_y.max(0.0) + TILT_DOWN * (-self.sin_y).max(0.0));
        // Match eyebrow/eye vertical pitch travel at bangs tips (v >= -0.30) while
        // foreshortening smoothly toward the crown (v <= -1.65) so bangs never lift
        // off the eyebrows to expose the forehead when looking up.
        let tip_t = smooth((v + 1.65) / 1.35);
        let front_dv = depth * ((0.275 - 0.060 * tip_t) * down - (0.035 + 0.080 * tip_t) * up)
            + tilt * u_eff * 0.65;

        match kind {
            HairKind::Bangs | HairKind::Headwear => {
                let du = u_eff * (cos_x - 1.0) * 0.52 + front_z * sin_x + self.pivot_u;
                [du, front_dv]
            }
            HairKind::Side => {
                // Seamless match with bangs at temples (v <= 0.3), softening smoothly down hanging locks.
                let hang = smooth((v - 0.3) / 2.4);
                let edge_z = 0.20 - 0.12 * smooth((s_u - 0.8) / 0.8);
                let z = front_z + (edge_z - front_z) * 0.48 * hang;
                let du = u_eff * (cos_x - 1.0) * (0.52 - 0.20 * hang)
                    + z * sin_x
                    + self.pivot_u * (1.0 - 0.5 * hang);
                let dv = front_dv * (1.0 - 0.55 * hang);
                [du, dv]
            }
            HairKind::Back => {
                // Behind the skull axis, smoothly tapering down waist-length hair without folding.
                let u_back = u / (1.0 + 0.16 * u * u).sqrt();
                let hang = smooth((v - 0.6) / 3.5);
                let crown = 1.0 - smooth((v + 1.55) / 0.75);
                let h = (v + 0.34).clamp(-2.2, 1.8);
                let z_rear = -0.24 * (-0.30 * u_back * u_back).exp() * (1.0 - 0.65 * hang);
                let z = z_rear + (0.35 - z_rear) * crown;
                let du = u_back * (cos_x - 1.0) * 0.26 * (1.0 - 0.65 * hang)
                    + z * sin_x
                    + self.pivot_u * 0.25 * (1.0 - hang);
                let dv = h * (self.cos_y - 1.0) * 0.35 * (1.0 - 0.75 * hang)
                    - z * self.sin_y * (1.0 - 0.65 * hang);
                [du, dv]
            }
        }
    }
}
