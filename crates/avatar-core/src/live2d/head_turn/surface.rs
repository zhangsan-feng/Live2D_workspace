use super::{FaceTurn, Rotation};
use crate::live2d::math::smoothstep01;

#[derive(Debug, Clone, Copy)]
pub struct Surface {
    center: [f32; 2],
    radius: [f32; 2],
    eye_radius: [f32; 2],
    eye_curvature: f32,
    chin: f32,
    outline: f32,
    forehead: f32,
    perspective: f32,
    rotation: Rotation,
    neutral: bool,
}

impl Surface {
    pub fn new(config: &FaceTurn, center: [f32; 2], radius: [f32; 2], angles: [f32; 3]) -> Self {
        let [yaw, pitch, _] = angles;
        let extra = if pitch >= 0. {
            config.pitch_extra
        } else {
            config.pitch_extra_down
        };
        Self {
            center: config.center.unwrap_or(center),
            radius: config.radius.unwrap_or(radius),
            eye_radius: config.eye_radius,
            eye_curvature: config.eye_curvature,
            chin: config.chin_height,
            outline: config.fair_outline,
            forehead: config.forehead_up,
            perspective: config.perspective,
            neutral: yaw == 0. && pitch == 0.,
            rotation: Rotation::from_degrees([yaw, pitch * (1. + extra), 0.]),
        }
    }

    fn dome(&self, [x, y]: [f32; 2]) -> f32 {
        let [rx, ry] = self.radius;
        let u = (x - self.center[0]) / rx;
        let v = (y - self.center[1]) / ry;
        let chin = smoothstep01(0., 1., v);
        let vertical = v / (1. + (self.chin - 1.) * chin);
        let r2 = u * u + vertical * vertical;
        // Smoothly flatten the silhouette beyond the fitted ellipsoid.
        let bulge = 1. - 0.5 * r2 / (1. + self.outline * 0.65 * r2);
        rx * (bulge + self.forehead * smoothstep01(0., 1., -v))
    }

    pub fn project(&self, point: [f32; 2], depth: f32, socket: Option<[f32; 2]>) -> [f32; 2] {
        if self.neutral {
            return point;
        }
        let [x, y] = point;
        let [cx, cy] = self.center;
        let mut z = self.dome(point) + depth * self.radius[0];
        if let Some([ex, ey]) = socket {
            let u = (x - ex) / self.eye_radius[0];
            let v = (y - ey) / self.eye_radius[1];
            let r2 = u * u + v * v;
            z -= self.eye_curvature * self.eye_radius[0] * r2 / (1. + r2);
        }
        // Inverse-project the authored front view before applying the camera.
        let inv_f = self.perspective / self.radius[0];
        let rest = 1. - z * inv_f;
        let [qx, qy, qz] = self.rotation.apply([(x - cx) * rest, (y - cy) * rest, z]);
        let scale = 1. / (1. - qz * inv_f).max(0.4);
        [cx + qx * scale, cy + qy * scale]
    }
}

pub fn migrate_residual(old_delta: [f32; 2], old_base: [f32; 2], new_base: [f32; 2]) -> [f32; 2] {
    std::array::from_fn(|i| old_delta[i] + old_base[i] - new_base[i])
}
