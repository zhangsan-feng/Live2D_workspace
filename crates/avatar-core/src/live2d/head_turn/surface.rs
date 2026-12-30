use super::{FaceTurn, Rotation};
use crate::live2d::math::{clamp01, smoothstep01};

const FRONT_DEPTH: f32 = 0.14;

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
    pitch: Rotation,
    yaw: [f32; 2],
    yaw_relief: f32,
    feature_falloff: f32,
    roll: [f32; 2],
    neutral: bool,
}

impl Surface {
    pub fn new(config: &FaceTurn, center: [f32; 2], radius: [f32; 2], angles: [f32; 3]) -> Self {
        let [yaw, pitch, roll] = angles;
        let extra = if pitch >= 0. {
            config.pitch_extra
        } else {
            config.pitch_extra_down
        };
        let eff_pitch = pitch * (1. + extra);
        let rad = config.radius.unwrap_or(radius);
        Self {
            center: config.center.unwrap_or(center),
            radius: rad,
            eye_radius: config.eye_radius,
            eye_curvature: config.eye_curvature,
            chin: config.chin_height,
            outline: config.fair_outline,
            forehead: config.forehead_up,
            perspective: config.perspective,
            neutral: yaw == 0. && pitch == 0. && roll == 0.,
            pitch: Rotation::from_degrees([0.0, eff_pitch, 0.0]),
            yaw: yaw.to_radians().sin_cos().into(),
            yaw_relief: config.yaw_relief,
            feature_falloff: config.feature_falloff,
            roll: roll.to_radians().sin_cos().into(),
        }
    }

    fn dome(&self, [x, y]: [f32; 2]) -> [f32; 2] {
        let [rx, ry] = self.radius;
        let u = ((x - self.center[0]) / rx).clamp(-2.0, 2.0);
        let v_raw = (y - self.center[1]) / ry;
        let v = v_raw.clamp(-1.6, 1.6);
        let chin = smoothstep01(0., 1., v);
        let vertical = v / (1. + (self.chin - 1.) * chin);
        let crown = self.forehead * smoothstep01(0., 1., -v);
        let relief = |r2: f32| {
            let bulge = -0.5 * r2 / (1. + self.outline * 0.65 * r2);
            rx * (bulge + crown * (1. - clamp01(r2)))
        };
        let row = vertical * vertical;
        [rx * FRONT_DEPTH + relief(row + u * u), relief(row)]
    }

    /// Facial detail is raised above the skin near the midline. Taper that
    /// relief toward the silhouette so the far eye cannot slide past the cheek.
    pub fn project_feature(
        &self,
        point: [f32; 2],
        scalp: f32,
        depth: f32,
        socket: Option<[f32; 2]>,
    ) -> [f32; 2] {
        let u = (point[0] - self.center[0]).abs() / self.radius[0];
        let edge = smoothstep01(0.55, 1.0, u);
        let relief = (depth - scalp) * (1.0 - self.feature_falloff * edge);
        self.project(point, scalp + relief, socket)
    }

    pub fn project(&self, point: [f32; 2], depth: f32, socket: Option<[f32; 2]>) -> [f32; 2] {
        if self.neutral {
            return point;
        }
        let [x, y] = point;
        let [cx, cy] = self.center;
        let [dome, vertical] = self.dome(point);
        let mut z = dome + depth * self.radius[0];
        if let Some([ex, ey]) = socket {
            let u = (x - ex) / self.eye_radius[0];
            let v = (y - ey) / self.eye_radius[1];
            let r2 = u * u + v * v;
            z -= self.eye_curvature * self.eye_radius[0] * r2 / (1. + r2);
        }
        // Clamp pitch foreshortening leverage outside the head height so long
        // back hair hanging toward the waist does not shrink vertically on nod.
        let dy_raw = y - cy;
        let y_cap = self.radius[1] * 1.45;
        let dy_head = dy_raw.clamp(-y_cap, y_cap);
        let dy_tail = dy_raw - dy_head;
        // Inverse-project the authored front view before applying the camera.
        let inv_f = self.perspective / self.radius[0];
        let rest = 1. - z * inv_f;
        let [px, py, pz] = self.pitch.apply([(x - cx) * rest, dy_head * rest, z]);
        let scale = 1. / (1. - pz * inv_f).max(0.4);
        // Turn the pitched cross-section around a common vertical axis.
        // Keep most of the vertical relief in pitch so the chin does not
        // swing sideways relative to the brow or shear the cheek line.
        let [sy, cyaw] = self.yaw;
        let lateral_depth = z - vertical * (1.0 - self.yaw_relief);
        let side = px * scale;
        let yaw_depth = lateral_depth * cyaw - side * sy;
        let yaw_scale = (1.0 - lateral_depth * inv_f) / (1.0 - yaw_depth * inv_f).max(0.4);
        // Apply roll after restoring the full vertical extent, including hair.
        let [sin, cos] = self.roll;
        let dx = (side * cyaw + lateral_depth * sy) * yaw_scale;
        let dy = py * scale + dy_tail;
        [cx + dx * cos - dy * sin, cy + dx * sin + dy * cos]
    }
}

pub fn migrate_residual(old_delta: [f32; 2], old_base: [f32; 2], new_base: [f32; 2]) -> [f32; 2] {
    std::array::from_fn(|i| old_delta[i] + old_base[i] - new_base[i])
}
