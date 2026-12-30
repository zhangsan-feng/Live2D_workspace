//! Monotonic 2.5D 3/4 face contour shaping layered cleanly over the skull
//! projection. Keeps the silhouette slender and sleek on turn/pitch while
//! shaping the near jawline, far cheek, and chin without bloating or folding.

use super::{Mapping, Profile, Settings};
use crate::live2d::math::smoothstep01 as smooth;

// Normalized yaw/pitch pose factors: [signed_turn, abs_turn, pitch_up, pitch_down].
pub(super) fn template([x, y]: [f32; 2]) -> [f32; 4] {
    let tx = x.clamp(-1.15, 1.15);
    let ty = y.clamp(-1.15, 1.15);
    let corner = 1.0 - 0.14 * (tx.abs() * ty.abs()).min(1.0);
    [
        tx * corner,
        tx.abs() * corner,
        ty.max(0.0) * corner,
        (-ty).max(0.0) * corner,
    ]
}

const SEGMENTS: usize = 64;

#[derive(Debug, Clone, Copy, Default)]
pub(super) struct Row {
    left: f32,
    right: f32,
    d_left: f32,
    d_right: f32,
    dy: f32,
}

pub(super) type Rows = [Row; SEGMENTS + 1];

fn edges(p: &Profile, y: f32) -> [f32; 2] {
    let index = ((y - p.top) / p.step).clamp(0., (p.rows.len() - 1) as f32);
    let i = (index as usize).min(p.rows.len() - 2);
    std::array::from_fn(|k| p.rows[i][k] + (p.rows[i + 1][k] - p.rows[i][k]) * (index - i as f32))
}

pub(super) fn rows(p: &Profile, cfg: Settings, pose: [f32; 4]) -> Rows {
    let [turn, abs_x, up, down] = pose;
    let dir = if turn >= 0.0 { 1.0 } else { -1.0 };
    let lower_h = (p.chin - p.eye).max(1.0);
    let total_h = (p.chin - p.top).max(1.0);
    let rx = p.width * 0.5;

    let [el, er] = edges(p, p.eye);
    let eye_width = (er - el).max(p.width * 0.5);
    let [jl, jr] = edges(p, p.jaw);
    // Taper extra jaw support on portraits whose painted jaw is already broad.
    let fullness = (jr - jl) / eye_width;
    let jaw_gain = 1.0 - 0.65 * smooth(0.72, 0.98, fullness);

    // Gentle chin midline alignment on top of the skull projection so the chin
    // tracks smoothly beneath the mouth during yaw.
    let chin_nudge = turn * (cfg.chin_shift * 0.16) * p.width * (1.0 - cfg.anchor * 0.5);

    std::array::from_fn(|i| {
        let frac = i as f32 / SEGMENTS as f32;
        let y = p.top + frac * total_h;
        let [left, right] = edges(p, y);
        let w = (right - left).max(0.0);

        // t = 0 at eye line, t = 1 at chin tip, t < 0 on forehead.
        let t = ((y - p.eye) / lower_h).clamp(-1.0, 1.0);
        // Zero contour delta above the eye/temple band so the forehead stays
        // identical to the skull projection and locked to the bangs.
        let lower_mask = smooth(-0.14, 0.22, t);
        if lower_mask <= 0.0 || (abs_x == 0.0 && up == 0.0 && down == 0.0) {
            return Row {
                left,
                right,
                d_left: 0.0,
                d_right: 0.0,
                dy: 0.0,
            };
        }

        // Taper differential width changes smoothly to zero at the chin tip so
        // narrow rows translate cleanly without folding or pinching.
        let tip_taper = smooth(0.05 * p.width, 0.36 * p.width, w);
        let lower_jaw = smooth(0.48, 0.90, t);
        let cheek_band = smooth(0.10, 0.45, t) * (1.0 - smooth(0.60, 0.95, t));
        let temple_tuck = smooth(-0.12, 0.08, t) * (1.0 - smooth(0.12, 0.38, t));

        // Near side (facing camera): sleek flattened upper cheek that opens
        // only subtly along the lower jaw diagonal (never puffy/swollen).
        let near_out = rx
            * abs_x
            * (-0.015 * cheek_band
                + (cfg.near_cheek * 0.14 + cfg.jaw_width * 0.14 * jaw_gain)
                    * lower_jaw
                    * tip_taper);

        // Far side (turning away): gently tucks inward from temple through
        // cheek into the chin so the turned face stays slender and 3/4.
        let far_out = rx
            * abs_x
            * (-0.045 * temple_tuck
                - 0.025 * cheek_band
                + (cfg.far_cheek * 0.12 - 0.025) * lower_jaw * tip_taper);

        // Pitch shaping:
        // - Looking up: only the lower chin zone rounds gently toward a U-shape,
        //   keeping mid-cheeks completely slender.
        // - Looking down: mid-cheeks narrow slightly; only the lower chin tip
        //   retains subtle anti-needle support.
        let up_round = up * cfg.pitch_roundness * 0.24 * jaw_gain * smooth(0.55, 0.92, t) * tip_taper;
        let down_shape = down
            * (-0.025 * cheek_band
                + cfg.pitch_roundness * 0.14 * jaw_gain * smooth(0.65, 0.94, t) * tip_taper);
        let sym_out = rx * (up_round + down_shape);

        let shift = chin_nudge * smooth(0.25, 0.96, t);

        let (mut d_left, mut d_right) = if dir >= 0.0 {
            // Turning right (+X): left edge is NEAR, right edge is FAR.
            (shift - near_out - sym_out, shift + far_out + sym_out)
        } else {
            // Turning left (-X): right edge is NEAR, left edge is FAR.
            (shift - far_out - sym_out, shift + near_out + sym_out)
        };

        // Guarantee monotonic non-folding width: never collapse a painted row
        // below 55% of its original width.
        let min_delta_w = -0.45 * w;
        if d_right - d_left < min_delta_w {
            let mid = 0.5 * (d_left + d_right);
            d_left = mid + 0.5 * min_delta_w;
            d_right = mid - 0.5 * min_delta_w;
        }

        // Gentle vertical refinement on top of Surface pitch:
        // - Looking up: chin holds slightly lower than lifting mouth.
        // - Looking down: chin tucks softly upward toward the neck.
        let chin_zone = smooth(0.52, 1.0, t);
        let dy = lower_h * cfg.chin_lift * (up * 0.85 - down * 0.95) * chin_zone * lower_mask;

        Row {
            left,
            right,
            d_left: d_left * lower_mask,
            d_right: d_right * lower_mask,
            dy,
        }
    })
}

pub(super) fn map(m: &Mapping, [x, y]: [f32; 2], projected: [f32; 2]) -> [f32; 2] {
    let p = &m.profile;
    let total_h = (p.chin - p.top).max(1.0);
    let frac = ((y - p.top) / total_h).clamp(0.0, 1.0);
    let index = frac * SEGMENTS as f32;
    let i = (index as usize).min(SEGMENTS - 1);
    let blend = index - i as f32;

    let eval = |row: Row| -> [f32; 2] {
        let w = row.right - row.left;
        let dx = if w <= 1e-3 {
            0.5 * (row.d_left + row.d_right)
        } else {
            let s = ((x - row.left) / w).clamp(0.0, 1.0);
            row.d_left + (row.d_right - row.d_left) * s
        };
        [dx, row.dy]
    };

    let a = eval(m.rows[i]);
    let b = eval(m.rows[i + 1]);
    [
        projected[0] + a[0] + (b[0] - a[0]) * blend,
        projected[1] + a[1] + (b[1] - a[1]) * blend,
    ]
}
