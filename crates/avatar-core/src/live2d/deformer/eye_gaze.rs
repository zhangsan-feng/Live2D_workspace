//! Shared local transform for the optical layers of one eye.

use crate::live2d::manifest::EyeGazeConfig;

#[derive(Clone, Copy)]
pub(super) struct EyeGlobeTransform {
    center: [f32; 2],
    shift: [f32; 2],
    scale: [f32; 2],
}

impl EyeGlobeTransform {
    pub(super) fn new(
        center: [f32; 2],
        travel: EyeGazeConfig,
        look: [f32; 2],
        jelly: [f32; 2],
        gaze_scale: [f32; 2],
        eye_open: f32,
    ) -> Self {
        let [jx, jy] = jelly;
        let vertical = if look[1] >= 0.0 {
            travel.iris_up_y
        } else {
            travel.iris_down_y
        };
        let wide_scale = 1.0 - (eye_open - 1.02).max(0.0) * 0.2;
        // The iris is the reference surface: the pupil and highlights must not
        // drift across it or spring in the opposite direction.
        Self {
            center,
            shift: [
                look[0] * travel.iris_x * gaze_scale[0] + jx * gaze_scale[0].max(0.55),
                -look[1] * vertical * gaze_scale[1] + jy * gaze_scale[1].max(0.55),
            ],
            scale: [
                wide_scale * (1.0 + jx * 0.035 - jy * 0.026),
                wide_scale * (1.0 - jx * 0.026 + jy * 0.039),
            ],
        }
    }

    #[inline]
    pub(super) fn apply(self, x: f32, y: f32) -> [f32; 2] {
        [
            self.center[0] + (x - self.center[0]) * self.scale[0] + self.shift[0],
            self.center[1] + (y - self.center[1]) * self.scale[1] + self.shift[1],
        ]
    }
}

#[derive(Clone, Copy, Default)]
pub(super) struct EyeMotion {
    previous: Option<f32>,
    pub squeeze: f32,
    lag: [f32; 3],
}

impl EyeMotion {
    pub fn settling(&self) -> bool {
        self.squeeze.abs() > 0.0001 || self.lag.iter().any(|v| v.abs() > 0.001)
    }

    pub fn advance(&mut self, open: f32, dt: f32) {
        if dt == 0. && self.previous.is_some() {
            return;
        }
        if !(0.0..=0.2).contains(&dt) || self.previous.is_none() {
            *self = Self {
                previous: Some(open),
                ..Default::default()
            };
            return;
        }
        let velocity = (self.previous.replace(open).unwrap() - open) / dt;
        let impulse = (velocity / 10.).clamp(-1., 1.);
        self.squeeze += (0.025 * impulse - self.squeeze) * (1. - (-dt / 0.024).exp());
        for (lag, tau) in self.lag.iter_mut().zip([0.032, 0.055, 0.08]) {
            *lag += (impulse - *lag) * (1. - (-dt / tau).exp());
        }
    }
}

impl EyeGlobeTransform {
    pub fn with_inertia(
        mut self,
        role: crate::live2d::roles::PartRole,
        motion: EyeMotion,
        margin: [f32; 2],
    ) -> Self {
        use crate::live2d::roles::PartRole::*;
        self.scale[1] *= 1. - motion.squeeze;
        let offset = match role {
            EyeHighlightMain => motion.lag[0] * 0.55,
            EyeHighlightSub => motion.lag[1] * 0.75,
            EyeStarry => motion.lag[2] * 0.45,
            _ => 0.,
        };
        // Limit the relative motion in iris-local space before gaze and head projection.
        self.shift[1] += (-offset).clamp(-margin[0], margin[1]) * self.scale[1];
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::live2d::math::gaze_travel;

    #[test]
    fn jelly_layers_lag_and_recover_while_closed() {
        use crate::live2d::roles::PartRole::*;
        let mut motion = EyeMotion::default();
        motion.advance(1., 0.);
        motion.advance(0., 0.05);
        assert!(motion.settling());
        assert!((0.01..=0.03).contains(&motion.squeeze));
        let base = EyeGlobeTransform::new(
            [0.; 2],
            gaze_travel(None, true),
            [0.; 2],
            [0.; 2],
            [1.; 2],
            1.,
        );
        let iris = base.with_inertia(EyeIris, motion, [1.; 2]);
        assert_eq!(
            iris.scale,
            base.with_inertia(EyePupil, motion, [1.; 2]).scale
        );
        let offsets = [EyeHighlightMain, EyeHighlightSub, EyeStarry]
            .map(|role| base.with_inertia(role, motion, [1.; 2]).shift[1]);
        assert!(offsets.iter().all(|v| v.abs() < 1.));
        let edge = base.with_inertia(EyeHighlightMain, motion, [0., 1.]);
        assert_eq!(edge.shift, iris.shift);
        assert!(offsets[0] != offsets[1] && offsets[1] != offsets[2]);
        for _ in 0..60 {
            motion.advance(0., 0.01);
        }
        assert!(motion.lag.iter().all(|v| v.abs() < 0.001));
        assert!(!motion.settling());
        motion.advance(1., 0.05);
        assert!(motion.squeeze < 0.);
        motion.advance(0., -1.);
        assert_eq!(motion.squeeze, 0.);
    }

    #[test]
    fn optical_layers_keep_their_relative_positions() {
        let center = [710.0, 385.0];
        for look in [[-1.0, 0.6], [0.0, 0.0], [1.0, -0.8]] {
            let globe = EyeGlobeTransform::new(
                center,
                gaze_travel(None, true),
                look,
                [0.5, -0.4],
                [1.0, 1.0],
                1.0,
            );
            let iris = globe.apply(center[0], center[1]);
            for offset in [[2.0, -1.0], [-6.0, -8.0], [8.0, 5.0]] {
                let layer = globe.apply(center[0] + offset[0], center[1] + offset[1]);
                for axis in 0..2 {
                    assert!(
                        (layer[axis] - iris[axis] - offset[axis] * globe.scale[axis]).abs()
                            < 0.0002
                    );
                }
            }
        }
    }
}
