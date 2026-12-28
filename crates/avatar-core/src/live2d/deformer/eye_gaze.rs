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
        let vertical = if look[1] >= 0.0 { travel.iris_up_y } else { travel.iris_down_y };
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::live2d::math::gaze_travel;

    #[test]
    fn optical_layers_keep_their_relative_positions() {
        let center = [710.0, 385.0];
        for look in [[-1.0, 0.6], [0.0, 0.0], [1.0, -0.8]] {
            let globe = EyeGlobeTransform::new(
                center, gaze_travel(None, true), look, [0.5, -0.4], [1.0, 1.0], 1.0,
            );
            let iris = globe.apply(center[0], center[1]);
            for offset in [[2.0, -1.0], [-6.0, -8.0], [8.0, 5.0]] {
                let layer = globe.apply(center[0] + offset[0], center[1] + offset[1]);
                for axis in 0..2 {
                    assert!((layer[axis] - iris[axis] - offset[axis] * globe.scale[axis]).abs() < 0.0002);
                }
            }
        }
    }
}
