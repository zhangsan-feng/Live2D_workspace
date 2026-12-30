#[derive(Debug, Clone, Copy, PartialEq)]
pub struct KeepOutZone {
    pub center: [f32; 2],
    pub radius: [f32; 2],
}

impl KeepOutZone {
    #[inline]
    pub fn contains(&self, point: [f32; 2]) -> bool {
        if self.radius[0] <= 1e-4 || self.radius[1] <= 1e-4 {
            return false;
        }
        let nx = (point[0] - self.center[0]) / self.radius[0];
        let ny = (point[1] - self.center[1]) / self.radius[1];
        nx * nx + ny * ny < 1.0
    }

    /// Stops penetrating motion at its first contact with the ellipse. Use the
    /// authored radius for overlapping vertices so their original silhouette
    /// is preserved, without a discontinuity at the exclusion boundary.
    #[inline]
    pub fn push_out(&self, rest: [f32; 2], point: [f32; 2]) -> [f32; 2] {
        if self.radius[0] <= 1e-4 || self.radius[1] <= 1e-4 {
            return point;
        }
        let start = std::array::from_fn::<_, 2, _>(|i| {
            (rest[i] - self.center[i]) / self.radius[i]
        });
        let delta = std::array::from_fn::<_, 2, _>(|i| {
            (point[i] - rest[i]) / self.radius[i]
        });
        let start2 = start[0] * start[0] + start[1] * start[1];
        let radius2 = start2.min(1.0);
        let a = delta[0] * delta[0] + delta[1] * delta[1];
        let b = start[0] * delta[0] + start[1] * delta[1];
        if a <= 1e-12 || b >= 0.0 || radius2 <= 1e-8 {
            return point;
        }
        let c = (start2 - radius2).max(0.0);
        let discriminant = b * b - a * c;
        if discriminant <= 0.0 {
            return point;
        }
        // Stable form of the first root. Unlike radial projection of the end
        // point, this cannot fling a vertex to the opposite side of the eye.
        let hit = c / (-b + discriminant.sqrt());
        if hit >= 1.0 {
            return point;
        }
        // Allow the authored overlap to move freely near the center, but blend
        // continuously to full contact protection at the ellipse boundary.
        let weight = crate::live2d::math::smoothstep01(0.0, 0.65, start2.sqrt());
        let t = 1.0 - (1.0 - (hit - 1e-4).max(0.0)) * weight;
        std::array::from_fn(|i| rest[i] + (point[i] - rest[i]) * t)
    }
}

/// Precomputed per-vertex binding to the nearest rest segment of a 2D strand chain.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct StrandVertexBind {
    pub seg: u16,
    pub t: f32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct StrandSpec {
    pub anchor: [f32; 2],
    /// Rest vectors from the preceding joint, expressed in canvas pixels.
    pub rest: Vec<[f32; 2]>,
    pub damping: f32,
    pub restore: f32,
    pub gravity: [f32; 2],
    pub wind: [f32; 2],
    pub angle_limit: f32,
    pub compress: bool,
    pub compression_gain: f32,
    pub compression_limit: f32,
    pub depth: f32,
    pub keep_out: Vec<KeepOutZone>,
    pub channels: Vec<Channel>,
    pub output_scales: Vec<f32>,
}

impl StrandSpec {
    /// Precomputes nearest rest-segment `(seg, t)` bindings for a flat `[x0, y0, ...]` mesh.
    pub fn bind_vertices(&self, base_positions: &[f32]) -> Vec<StrandVertexBind> {
        let mut out = Vec::with_capacity(base_positions.len() / 2);
        for xy in base_positions.chunks_exact(2) {
            let mut start = self.anchor;
            let mut nearest = f32::INFINITY;
            let mut best = StrandVertexBind { seg: 0, t: 0.0 };
            for (i, &[dx, dy]) in self.rest.iter().enumerate() {
                let x = xy[0] - start[0];
                let y = xy[1] - start[1];
                let len2 = (dx * dx + dy * dy).max(1e-6);
                let t = ((x * dx + y * dy) / len2).clamp(0.0, 1.0);
                let dist = (x - t * dx).powi(2) + (y - t * dy).powi(2);
                if dist < nearest {
                    nearest = dist;
                    best = StrandVertexBind { seg: i as u16, t };
                }
                start[0] += dx;
                start[1] += dy;
            }
            out.push(best);
        }
        out
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Channel {
    X(usize),
    Y,
    Compression,
}

#[derive(Debug, Clone, PartialEq)]
pub struct StrandMotion {
    pub anchor: [f32; 2],
    pub rest: Vec<[f32; 2]>,
    pub offsets: Vec<[f32; 2]>,
    /// Solved positions in model space before the optional elastic channel.
    pub positions: Vec<[f32; 2]>,
    pub compression: f32,
    pub keep_out: Vec<KeepOutZone>,
}

impl StrandMotion {
    /// O(1) evaluation using a precomputed vertex segment binding.
    #[inline]
    pub fn offset_bound(&self, bind: StrandVertexBind) -> [f32; 2] {
        let i = bind.seg as usize;
        if i + 1 >= self.offsets.len() {
            return [0.0, 0.0];
        }
        let t = bind.t;
        let a = self.offsets[i];
        let b = self.offsets[i + 1];
        [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t]
    }

    /// Interpolate on the nearest rest segment, keeping the root fixed.
    pub fn offset(&self, point: [f32; 2]) -> [f32; 2] {
        let mut start = self.anchor;
        let mut nearest = f32::INFINITY;
        let mut result = [0.; 2];
        for (i, &[dx, dy]) in self.rest.iter().enumerate() {
            let x = point[0] - start[0];
            let y = point[1] - start[1];
            let t = ((x * dx + y * dy) / (dx * dx + dy * dy)).clamp(0., 1.);
            let distance = (x - t * dx).powi(2) + (y - t * dy).powi(2);
            if distance < nearest {
                nearest = distance;
                result = std::array::from_fn(|j| {
                    self.offsets[i][j] * (1. - t) + self.offsets[i + 1][j] * t
                });
            }
            start[0] += dx;
            start[1] += dy;
        }
        result
    }

    /// Keeps displaced vertices out of configured elliptical exclusion zones.
    #[inline]
    pub fn apply_keep_out(&self, rest: [f32; 2], mut local: [f32; 2]) -> [f32; 2] {
        for zone in &self.keep_out {
            local = zone.push_out(rest, local);
        }
        local
    }
}
