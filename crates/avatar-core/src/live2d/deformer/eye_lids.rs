use super::eye_gaze::EyeMotion;
use crate::live2d::{
    manifest::{EyeLids, LidCurves},
    roles::PartRole,
};

fn mix(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

fn smooth(t: f32) -> f32 {
    let t = t.clamp(0., 1.);
    t * t * (3. - 2. * t)
}

// Piecewise linear control arcs with a normalized cumulative length table.
#[derive(Clone, Copy)]
struct Arc {
    y: [f32; 9],
    length: [f32; 9],
    step: f32,
}

impl Arc {
    fn new(y: [f32; 9], step: f32) -> Self {
        let mut length = [0.; 9];
        for i in 1..9 {
            length[i] = length[i - 1] + step.hypot(y[i] - y[i - 1]);
        }
        let total = length[8];
        for v in &mut length {
            *v /= total;
        }
        Self { y, length, step }
    }
    fn at(&self, x: f32) -> (f32, f32, f32) {
        let u = (x / self.step).clamp(0., 8.);
        let i = (u as usize).min(7);
        let t = u - i as f32;
        (
            mix(self.y[i], self.y[i + 1], t),
            (self.y[i + 1] - self.y[i]) / self.step,
            mix(self.length[i], self.length[i + 1], t),
        )
    }
    fn x_at(&self, s: f32) -> f32 {
        let i = self
            .length
            .partition_point(|v| *v <= s)
            .saturating_sub(1)
            .min(7);
        self.step * (i as f32 + (s - self.length[i]) / (self.length[i + 1] - self.length[i]))
    }
}

#[derive(Clone, Copy)]
pub(super) struct Lids<'a> {
    curves: &'a LidCurves,
    upper: Arc,
    lower: Arc,
    rest_lower: Arc,
    target: Arc,
    closed: Arc,
    open: f32,
    fade: f32,
    width: f32,
    high: f32,
    overlap_gain: f32,
    pub motion: EyeMotion,
}

impl<'a> Lids<'a> {
    pub fn new(cfg: &'a EyeLids, left: bool, open: f32, smile: f32, motion: EyeMotion) -> Self {
        let open = open.clamp(0., 1.);
        let curves = if left { &cfg.left } else { &cfg.right };
        let step = (curves.corners[1] - curves.corners[0]) / 8.;
        let [high, low] = cfg.switch_window;
        let fade = smooth((open - low) / (high - low));
        let line: [f32; 9] =
            std::array::from_fn(|i| mix(curves.neutral[i], curves.smile[i], smile));
        let upper = std::array::from_fn(|i| mix(line[i], curves.upper[i], open));
        let lower = std::array::from_fn(|i| {
            let span = curves.lower[i] - curves.upper[i];
            let lift = cfg.lower_stroke * smile * open * span;
            let adjustment = (0.15 - cfg.lower_stroke) * span * open * (1. - open);
            mix(line[i], curves.lower[i], open) - lift + adjustment
        });
        Self {
            curves,
            upper: Arc::new(curves.upper, step),
            lower: Arc::new(lower, step),
            rest_lower: Arc::new(curves.lower, step),
            target: Arc::new(upper, step),
            closed: Arc::new(curves.closed_source, step),
            open,
            fade,
            high,
            overlap_gain: cfg.overlap_gain,
            width: mix(curves.closed_width, 1., smooth((open - high) / (1. - high))),
            motion,
        }
    }

    pub fn opacity(&self, role: PartRole, base: f32, star: f32, other: f32) -> f32 {
        use PartRole::*;
        let gain = 1. + self.overlap_gain * self.fade * (1. - self.fade);
        match role {
            EyeLashesUpper => base * (self.fade * gain).min(1.),
            EyeClosed => base * ((1. - self.fade) * gain).min(1.),
            EyeLashesLower => base * smooth(self.open / 0.25),
            EyeCrease => base * (0.3 + 0.7 * self.fade),
            EyeSclera | EyeIris | EyePupil | EyeHighlightMain | EyeHighlightSub | EyeGeneric => {
                if self.open <= 0. {
                    0.
                } else {
                    base
                }
            }
            EyeStarry => {
                if self.open <= 0. {
                    0.
                } else {
                    base * star
                }
            }
            _ => other,
        }
    }

    pub fn map(&self, role: PartRole, x: f32, y: f32, u: f32) -> Option<[f32; 2]> {
        use PartRole::*;
        let origin = self.curves.corners[0];
        let local = x - origin;
        let (upper, _, s) = self.upper.at(local);
        let target = self.target.at(local).0;
        let lower = self.lower.at(local).0;
        let rest_lower = self.rest_lower.at(local).0;
        match role {
            EyeSclera => {
                let t = (y - upper) / (rest_lower - upper).max(1.);
                Some([x, mix(target, lower, t)])
            }
            EyeLashesLower => Some([x, y + lower - rest_lower]),
            EyeCrease => Some([x, target + (y - upper) * (0.68 + 0.32 * self.open)]),
            EyeLashesUpper | EyeClosed => {
                let source = if role == EyeClosed {
                    self.closed
                } else {
                    self.upper
                };
                let (rest, slope, arc) = source.at(local);
                let ink = if role == EyeClosed {
                    &self.curves.closed_ink
                } else {
                    &self.curves.upper_ink
                };
                let rest = if ink.len() > 1 {
                    let index = u.clamp(0., 1.) * (ink.len() - 1) as f32;
                    let i = (index as usize).min(ink.len() - 2);
                    mix(ink[i], ink[i + 1], index - i as f32)
                } else {
                    rest
                };
                let distance = (y - rest) * if role == EyeClosed { 1. } else { self.width };
                // Resolve the source normal and its tangential component. Keep the
                // latter on the same frame so the open drawing is an identity map.
                let source_angle = slope.atan();
                let d = distance * source_angle.cos();
                let tangent = distance * source_angle.sin();
                // Both drawings use the closed arc's registration during the handoff.
                let shared = self.closed.at(local).2;
                let blend = smooth((self.open - self.high) / (1. - self.high));
                let registered = self.target.at(local).2;
                let s_target = mix(
                    registered,
                    mix(shared, arc, blend),
                    self.curves.arc_strength,
                );
                let mapped = self.target.x_at(s_target);
                let (height, normal, _) = self.target.at(mapped);
                // Dampen rotation at the corners and away from the ink stroke.
                let limit = self.curves.normal_limit * (4. * s * (1. - s)).clamp(0., 1.);
                let turn = (normal.atan() - source_angle).clamp(-limit, limit);
                let (sin, cos) = (source_angle + turn).sin_cos();
                let dx = (tangent * cos - d * sin).clamp(-5. * limit, 5. * limit);
                let dy = tangent * sin + d * cos;
                let tail = self.curves.tail * s.powi(3) * self.motion.squeeze * 12. * self.fade;
                let weight = if role == EyeClosed {
                    let i = (s * 8.).min(7.999);
                    let k = i as usize;
                    let region = mix(
                        self.curves.closed_weights[k],
                        self.curves.closed_weights[k + 1],
                        i - k as f32,
                    );
                    let detail = smooth((-distance - 10.) / 12.);
                    mix(1., region, detail)
                } else {
                    1.
                };
                let mapped_x = mapped + local
                    - local.clamp(self.upper.step.min(0.) * 8., self.upper.step.max(0.) * 8.);
                Some([
                    mix(x, origin + mapped_x + dx, weight),
                    mix(y, height + dy + tail, weight),
                ])
            }
            _ => None,
        }
    }
}
