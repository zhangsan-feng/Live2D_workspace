//! Local head projection, then a single rigid rotation in the neck frame.
use super::{FrameKinematics, rotate_2d};
use crate::live2d::{
    head_turn::SkullSurface,
    manifest::RigManifest,
    math::{project_simple_head_point, simple_head_layer_depth, smoothstep01},
    params::Live2DParams,
    roles::{PartRole, is_eye_role, is_mouth_role},
};

const SIMPLE_FACE_PITCH_RELIEF: f32 = 0.18;

impl FrameKinematics {
    pub(super) fn prepare_head(&mut self, manifest: &RigManifest, p: &Live2DParams) {
        let hr = manifest.head_range.unwrap_or_default();
        let mut total_head_roll = self.body_roll_at_head + self.az_rad;
        let face = &manifest.face_turn;
        if self.turn_on && face.version == 2 {
            let [yaw, pitch, roll] = face.projection_angles(p);
            let fitted = face.profile.as_ref().filter(|_| face.contour.enabled);
            // The artwork only supplies a frontal surface. Avoid projecting
            // beyond the calibrated turn when multiple drivers add angles.
            let limit = |angle: f32| {
                if fitted.is_some() && angle.abs() > 30. {
                    angle.signum() * (30. + 5. * ((angle.abs() - 30.) / 5.).tanh())
                } else {
                    angle
                }
            };
            let (yaw, pitch) = (limit(yaw * hr.x), limit(pitch * hr.y));
            let center = [self.head_base_x, self.head_base_y - self.simple_span];
            let radius = [self.simple_span * 1.2, self.simple_span * 1.5];
            // Project yaw/pitch in head space, then rotate all layers together.
            let surface =
                crate::live2d::head_turn::Surface::new(face, center, radius, [yaw, pitch, 0.0]);
            if let Some(profile) = fitted {
                let parallax = manifest
                    .head9axis
                    .as_ref()
                    .filter(|c| !c.deformers.is_empty())
                    .map_or(1.0, |c| c.parallax_scale);
                let extra = if pitch >= 0.0 {
                    face.pitch_extra
                } else {
                    face.pitch_extra_down
                };
                let skull_yaw = (yaw / 30.0) * parallax;
                let skull_pitch = (pitch / 30.0) * (1.0 + extra) * parallax;
                let neck_u = self.neck_follow_x / self.simple_span.max(1.0);
                self.skull = Some(SkullSurface::prepare(
                    manifest,
                    self.simple_span,
                    skull_yaw,
                    skull_pitch,
                    neck_u,
                    0.0,
                ));
                self.contour = Some(crate::live2d::head_turn::contour::Mapping::new(
                    profile.clone(),
                    face.contour,
                    [yaw / 30., pitch / 30.],
                ));
            } else {
                // The joint belongs to the skull. A skin point close to the chin
                // slides over the neck and cannot be the origin of the whole turn.
                self.projected_pivot = surface.project(manifest.head_pivot, self.scalp_depth, None);
            }
            self.surface = Some(surface);
            total_head_roll = (roll * hr.z).to_radians();
        }
        let (shr, chr) = total_head_roll.sin_cos();
        self.cos_head_roll = chr;
        self.sin_head_roll = shr;
        self.head_own_roll = total_head_roll - self.body_roll_at_head;
    }

    #[inline]
    pub fn apply_head_transform(&self, x: f32, y: f32, role: PartRole) -> [f32; 2] {
        if let Some(skull) = &self.skull {
            let feature = is_eye_role(role)
                || is_mouth_role(role)
                || matches!(role, PartRole::Brow | PartRole::Nose | PartRole::Glasses);
            return self.place(skull.project([x, y], role, feature, None));
        }
        let depth = self.depth.unwrap_or_else(|| simple_head_layer_depth(role));
        if let Some(surface) = self.surface {
            if matches!(role, PartRole::Brow | PartRole::Nose)
                || is_mouth_role(role)
                || is_eye_role(role)
            {
                let point = surface.project_feature([x, y], self.scalp_depth, depth, None);
                return self.place(point);
            }
            return self.place(surface.project([x, y], depth, None));
        }
        let mut proj = project_simple_head_point(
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
        // The legacy dome has no vertical curvature. Give the forehead and
        // chin a common pitch component that vanishes at the neck joint.
        if matches!(
            role,
            PartRole::FaceBase
                | PartRole::FaceExtra
                | PartRole::Blush
                | PartRole::Brow
                | PartRole::Nose
        ) || is_eye_role(role)
            || is_mouth_role(role)
        {
            let relief = smoothstep01(0.0, self.simple_span, self.head_base_y - y);
            proj[1] -= self.simple_pitch * self.simple_span * SIMPLE_FACE_PITCH_RELIEF * relief;
        }
        self.place(proj)
    }

    #[inline]
    pub(in crate::live2d::deformer) fn apply_head_transform_anchored(
        &self,
        x: f32,
        y: f32,
        role: PartRole,
        anchor: [f32; 3],
    ) -> [f32; 2] {
        if let Some(skull) = &self.skull {
            return self.place(skull.project([x, y], role, false, Some(anchor)));
        }
        self.apply_head_transform(x, y, role)
    }

    /// Base layers in the same frame, before the authored deformer residual.
    pub fn compare_head_bases(&self, point: [f32; 2], role: PartRole) -> [[f32; 2]; 2] {
        let mut legacy = self.clone();
        legacy.surface = None;
        legacy.skull = None;
        [
            legacy.apply_head_transform(point[0], point[1], role),
            self.apply_head_transform(point[0], point[1], role),
        ]
    }

    pub(in crate::live2d::deformer) fn place(&self, proj: [f32; 2]) -> [f32; 2] {
        let [px, py] = if self.skull.is_some() {
            [self.head_base_x, self.head_base_y]
        } else if self.surface.is_some() {
            self.projected_pivot
        } else {
            [self.head_base_x, self.head_base_y]
        };
        let [rx, ry] = self.rotate_head_vector(proj[0] - px, proj[1] - py);
        [self.live_head_x + rx, self.live_head_y + ry]
    }

    #[inline]
    pub(in crate::live2d::deformer) fn rotate_head_vector(&self, dx: f32, dy: f32) -> [f32; 2] {
        [
            dx * self.cos_head_roll - dy * self.sin_head_roll,
            dx * self.sin_head_roll + dy * self.cos_head_roll,
        ]
    }

    /// Project each eye as a coherent local plane (or through `SkullSurface`).
    #[inline]
    pub(in crate::live2d::deformer) fn apply_eye_transform_role(
        &self,
        x: f32,
        y: f32,
        is_left: bool,
        role: PartRole,
    ) -> [f32; 2] {
        if let Some(skull) = &self.skull {
            return self.place(skull.project([x, y], role, true, None));
        }
        let [ex, ey] = self.eye_centers[if is_left { 0 } else { 1 }];
        if let Some(surface) = self.surface {
            let depth = self
                .eye_depth
                .unwrap_or_else(|| simple_head_layer_depth(PartRole::EyeSclera));
            let point = surface.project_feature([x, y], self.scalp_depth, depth, Some([ex, ey]));
            return self.place(point);
        }
        let [cx, cy] = self.apply_head_transform(ex, ey, PartRole::EyeSclera);
        let [dx, dy] = self.rotate_head_vector((x - ex) * self.simple_cos_yaw, y - ey);
        [cx + dx, cy + dy]
    }

    #[inline]
    pub fn strand_root(&self, anchor: [f32; 2], tangent: [f32; 2]) -> ([f32; 2], f32) {
        let [dx, dy] = tangent;
        let length = dx.hypot(dy);
        let position = self.apply_head_transform(anchor[0], anchor[1], PartRole::HairSide);
        let end = self.apply_head_transform(
            anchor[0] + dx / length,
            anchor[1] + dy / length,
            PartRole::HairSide,
        );
        let angle = (end[1] - position[1]).atan2(end[0] - position[0]) - dy.atan2(dx);
        (position, angle)
    }

    pub fn relax_hair(&self, x: f32, y: f32, rest_y: f32) -> [f32; 2] {
        if self.hang_span <= 0.0 {
            return [x, y];
        }
        let below = (rest_y - self.neck_base_y).max(0.0);
        if let Some(hang) = self.hair_hang {
            let weight = (below / (4.0 * self.hang_span)).min(1.0);
            let w = hang * weight * weight * (3.0 - 2.0 * weight);
            rotate_2d(
                x,
                y,
                self.live_head_x,
                self.live_head_y,
                -self.head_own_roll * w,
            )
        } else {
            let weight = (below / (2.0 * self.hang_span)).min(1.0);
            [
                x + below * self.sin_head_roll * weight * 0.58,
                y + below * (1.0 - self.cos_head_roll) * weight * 0.58,
            ]
        }
    }
}
