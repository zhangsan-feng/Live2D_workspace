//! Reference-measured 3/4 face outline shift tables and facial sway curves
//! ported directly from `.upstream/langcore-live2d-studio/src/engine/webglRenderer.ts`.

/// Head yaw at `ParamAngleX = 30`. The far eye keeps about half its width.
pub const TURN_RAD: f32 = 0.66;

/// Width of a fully turned face relative to the front view (linear foreshortening).
pub const TURN_SQUEEZE: f32 = 0.717;

/// Tilt of the eye line per unit turn and pitch when turned and pitched at once.
pub const TILT_UP: f32 = 0.154;
pub const TILT_DOWN: f32 = 0.906;

/// Vertical eye squeeze about the eye line per unit of pitch.
pub const EYE_OPEN_UP: f32 = -0.016;
pub const EYE_OPEN_DOWN: f32 = 0.111;
pub const EYE_FAR_UP: f32 = 0.064;
pub const EYE_FAR_DOWN: f32 = 0.075;
pub const EYE_NEAR_DOWN: f32 = 0.032;

/// How far above its root, in eye spans, a cat ear meets the crown it moves with.
pub const CAT_EAR_SEAT: f32 = 0.5;

/// Normalized forehead-to-chin heights matching `TURN_NEAR` and `TURN_FAR`.
pub const TURN_ROWS: [f32; 15] = [
    0.0, 0.1, 0.2, 0.3, 0.4, 0.5, 0.6, 0.7, 0.8, 0.85, 0.9, 0.94, 0.97, 0.99, 1.0,
];

/// Near-side edge shift toward the turn, in units of front face width.
/// Rows: AngleY -30, -15, 0, 15, 30, each at AngleX 15 then 30.
pub const TURN_NEAR: [[f32; 15]; 10] = [
    [0.172, 0.173, 0.176, 0.166, 0.134, 0.109, 0.101, 0.097, 0.094, 0.092, 0.088, 0.097, 0.111, 0.128, 0.133],
    [0.268, 0.33, 0.34, 0.331, 0.286, 0.228, 0.205, 0.198, 0.189, 0.188, 0.179, 0.199, 0.232, 0.257, 0.275],
    [0.117, 0.143, 0.151, 0.149, 0.13, 0.108, 0.09, 0.081, 0.083, 0.087, 0.09, 0.105, 0.113, 0.13, 0.136],
    [0.182, 0.276, 0.298, 0.294, 0.268, 0.219, 0.181, 0.163, 0.169, 0.177, 0.181, 0.206, 0.23, 0.263, 0.282],
    [0.055, 0.114, 0.13, 0.131, 0.124, 0.107, 0.082, 0.063, 0.072, 0.08, 0.092, 0.104, 0.119, 0.131, 0.145],
    [0.111, 0.228, 0.26, 0.262, 0.251, 0.214, 0.163, 0.127, 0.143, 0.158, 0.179, 0.205, 0.231, 0.265, 0.282],
    [0.013, 0.065, 0.082, 0.087, 0.087, 0.073, 0.058, 0.046, 0.053, 0.06, 0.069, 0.078, 0.099, 0.126, 0.139],
    [0.009, 0.124, 0.163, 0.175, 0.175, 0.153, 0.121, 0.095, 0.099, 0.109, 0.119, 0.133, 0.175, 0.233, 0.273],
    [-0.056, 0.016, 0.038, 0.048, 0.049, 0.042, 0.034, 0.034, 0.038, 0.043, 0.046, 0.048, 0.081, 0.125, 0.14],
    [-0.108, 0.03, 0.07, 0.096, 0.102, 0.096, 0.076, 0.068, 0.064, 0.067, 0.07, 0.057, 0.073, 0.163, 0.226],
];

/// Far-side edge shift toward the turn, in units of front face width.
/// Rows: AngleY -30, -15, 0, 15, 30, each at AngleX 15 then 30.
pub const TURN_FAR: [[f32; 15]; 10] = [
    [0.13, 0.056, 0.025, 0.012, 0.007, 0.012, 0.017, 0.041, 0.062, 0.072, 0.081, 0.091, 0.108, 0.121, 0.127],
    [0.216, 0.115, 0.08, 0.065, 0.062, 0.067, 0.071, 0.114, 0.148, 0.159, 0.177, 0.196, 0.225, 0.249, 0.264],
    [0.054, 0.034, 0.011, 0.002, 0.002, 0.005, 0.01, 0.033, 0.056, 0.063, 0.072, 0.084, 0.107, 0.121, 0.13],
    [0.126, 0.08, 0.056, 0.049, 0.05, 0.057, 0.06, 0.097, 0.136, 0.143, 0.163, 0.185, 0.22, 0.248, 0.266],
    [0.037, 0.006, -0.005, -0.006, -0.004, 0.002, 0.007, 0.023, 0.05, 0.056, 0.061, 0.081, 0.104, 0.121, 0.129],
    [0.081, 0.033, 0.028, 0.032, 0.037, 0.048, 0.051, 0.08, 0.125, 0.131, 0.139, 0.173, 0.213, 0.251, 0.266],
    [-0.022, -0.042, -0.048, -0.048, -0.039, -0.034, -0.021, 0.004, 0.034, 0.039, 0.041, 0.063, 0.096, 0.117, 0.129],
    [-0.029, -0.061, -0.059, -0.049, -0.032, -0.022, -0.005, 0.049, 0.093, 0.097, 0.11, 0.15, 0.208, 0.249, 0.267],
    [-0.038, -0.079, -0.086, -0.083, -0.067, -0.063, -0.046, -0.017, 0.015, 0.024, 0.03, 0.048, 0.078, 0.113, 0.132],
    [-0.088, -0.141, -0.133, -0.116, -0.09, -0.077, -0.046, 0.02, 0.06, 0.067, 0.087, 0.13, 0.192, 0.248, 0.272],
];

/// Feature yaw sway multiplier by pitch (AngleY -30..30) relative to level head.
pub const EYE_SWAY: [f32; 5] = [1.11, 1.02, 0.955, 0.79, 0.63];
pub const NOSE_SWAY: [f32; 5] = [1.13, 1.05, 0.99, 0.88, 0.79];
pub const MOUTH_SWAY: [f32; 5] = [1.08, 1.04, 0.99, 0.93, 0.875];

#[inline]
pub fn sample_rows(t: &[f32; 15], f: f32) -> f32 {
    let f = f.clamp(0.0, 1.0);
    let mut i = 0usize;
    while i < TURN_ROWS.len() - 2 && TURN_ROWS[i + 1] < f {
        i += 1;
    }
    let g0 = TURN_ROWS[i];
    let g1 = TURN_ROWS[i + 1];
    t[i] + (t[i + 1] - t[i]) * (f - g0) / (g1 - g0)
}

/// Edge shift toward the turn at height `f`, for `|yaw|` and `pitch` in `[-1, 1]`.
#[inline]
pub fn turn_shift(t: &[[f32; 15]; 10], yaw: f32, pitch: f32, f: f32) -> f32 {
    let a = yaw.abs().min(1.0);
    let pt = (pitch.clamp(-1.0, 1.0) + 1.0) * 2.0;
    let pi = (pt.floor() as usize).min(3);
    let pf = pt - pi as f32;
    let at = |row: usize| -> f32 {
        let half = sample_rows(&t[row * 2], f);
        if a <= 0.5 {
            half * a * 2.0
        } else {
            half + (sample_rows(&t[row * 2 + 1], f) - half) * (a * 2.0 - 1.0)
        }
    };
    let v0 = at(pi);
    let v1 = at(pi + 1);
    v0 + (v1 - v0) * pf
}

#[inline]
pub fn sample_table(t: &[f32; 5], f: f32) -> f32 {
    let x = f.clamp(0.0, 1.0) * (t.len() - 1) as f32;
    let i = (x.floor() as usize).min(t.len() - 2);
    t[i] + (t[i + 1] - t[i]) * (x - i as f32)
}
