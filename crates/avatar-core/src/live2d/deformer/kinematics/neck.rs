//! Collar-pinned neck centerline and the overlap with the head mesh.

use super::FrameKinematics;
use crate::live2d::{math::smoothstep01, roles::PartRole};

impl FrameKinematics {
    pub(super) fn prepare_neck(&mut self) {
        let neck_uw = ((self.body_pivot_y - self.neck_base_y) / self.upper_span).clamp(0.0, 1.05);
        let neck_roll_w = (0.32 + 0.68 * neck_uw).min(1.0);
        self.live_body_roll_at_neck = self.bz_rad * 0.52 * neck_roll_w;
        self.body_roll_at_head = self.live_body_roll_at_neck;

        // The collar is the fixed end of the neck. Use the same rigid frame
        // for the centerline and both sides of the neck mesh.
        self.live_collar = self.eval_body_point(self.neck_base_x, self.neck_collar_y, 1.0, true);
        let dx = self.head_base_x - self.neck_base_x;
        let follow = self.neck_follow_x.atan2(dx.hypot(self.neck_span));
        self.neck_roll = self.az_rad * 0.32 + follow;
        (self.neck_sin, self.neck_cos) = (self.body_roll_at_head + self.neck_roll).sin_cos();
        self.live_head_x = self.live_collar[0] + dx * self.neck_cos + self.neck_span * self.neck_sin;
        self.live_head_y = self.live_collar[1] + dx * self.neck_sin - self.neck_span * self.neck_cos;
        let neck_t = ((self.neck_collar_y - self.neck_base_y) / self.neck_span).clamp(0.0, 1.0);
        self.live_neck_x = self.live_collar[0] + (self.live_head_x - self.live_collar[0]) * neck_t;
        self.live_neck_y = self.live_collar[1] + (self.live_head_y - self.live_collar[1]) * neck_t;
    }

    /// Keep the shoulders outside the neck field and pin the collar.
    #[inline]
    pub fn neck_attachment_weight(&self, x: f32, y: f32) -> f32 {
        let t = ((self.neck_collar_y - y) / self.neck_span).clamp(0.0, 1.0);
        t * self.neck_lateral_weight(x, t)
    }

    fn neck_lateral_weight(&self, x: f32, t: f32) -> f32 {
        let center_x = self.neck_base_x + (self.head_base_x - self.neck_base_x) * t;
        1.0 - smoothstep01(
            self.neck_half_width,
            self.neck_half_width * 1.5,
            (x - center_x).abs(),
        )
    }

    #[inline]
    pub fn apply_neck_deform(&self, x: f32, y: f32) -> [f32; 2] {
        let body = self.eval_body_point(x, y, 1.0, true);
        let t = ((self.neck_collar_y - y) / self.neck_span).clamp(0.0, 1.0);
        let lateral = self.neck_lateral_weight(x, t);
        if t <= 0.0 || lateral <= 0.0 {
            return body;
        }
        // Translate every column by the same rotated centerline vector.
        // The collar cross-section stays in body space, so tilting the head
        // cannot stretch one side of the neck and compress the other.
        let collar_x = x - (self.head_base_x - self.neck_base_x) * t;
        let collar = self.eval_body_point(collar_x, self.neck_collar_y, 1.0, true);
        let mut neck = [
            collar[0] + (self.live_head_x - self.live_collar[0]) * t,
            collar[1] + (self.live_head_y - self.live_collar[1]) * t,
        ];
        if y < self.head_base_y {
            // Blend into the face only in the overlap above the joint.
            let dy = y - self.head_base_y;
            neck[0] -= dy * self.neck_sin;
            neck[1] += dy * self.neck_cos;
            let blend = smoothstep01(0.0, self.neck_span, self.head_base_y - y);
            let head = self.apply_head_transform(x, y, PartRole::FaceBase);
            for i in 0..2 {
                neck[i] += (head[i] - neck[i]) * blend;
            }
        }
        std::array::from_fn(|i| body[i] + (neck[i] - body[i]) * lateral)
    }
}
