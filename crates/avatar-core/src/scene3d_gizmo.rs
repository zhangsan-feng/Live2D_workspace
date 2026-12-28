//! 3D object transforms (position/rotation/scale), viewport ray picking, and XYZ axis gizmo geometry.

use crate::scene3d::{OrbitCamera, Vec3, add, cross, dot, scale, sub};

/// Focal scale matching `scene3d.wgsl` (`1 / tan(45° / 2)`).
pub const PROJ_FOCAL: f32 = 2.4142136;

/// World coordinate axis for interactive gizmo dragging and selection.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Axis3D {
    X,
    Y,
    Z,
}

impl Axis3D {
    pub const ALL: [Self; 3] = [Self::X, Self::Y, Self::Z];

    pub fn index(self) -> usize {
        match self {
            Self::X => 0,
            Self::Y => 1,
            Self::Z => 2,
        }
    }

    pub fn unit(self) -> Vec3 {
        match self {
            Self::X => [1.0, 0.0, 0.0],
            Self::Y => [0.0, 1.0, 0.0],
            Self::Z => [0.0, 0.0, 1.0],
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::X => "X",
            Self::Y => "Y",
            Self::Z => "Z",
        }
    }

    pub fn color(self) -> [f32; 3] {
        match self {
            Self::X => [0.98, 0.28, 0.32],
            Self::Y => [0.34, 0.88, 0.34],
            Self::Z => [0.30, 0.62, 1.0],
        }
    }
}

/// Active manipulation mode when dragging the selected object's XYZ gizmo.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum TransformOp3D {
    #[default]
    Move,
    Rotate,
    Scale,
}

/// Per-object 3D world transform (Z-up, XYZ Euler rotation in degrees).
#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Transform3D {
    pub position: [f32; 3],
    pub rotation_deg: [f32; 3],
    pub scale: [f32; 3],
}

impl Default for Transform3D {
    fn default() -> Self {
        Self {
            position: [0.0, 0.0, 0.0],
            rotation_deg: [0.0, 0.0, 0.0],
            scale: [1.0, 1.0, 1.0],
        }
    }
}

impl Transform3D {
    pub fn is_identity(self) -> bool {
        self.position.iter().all(|v| v.abs() < 1e-6)
            && self.rotation_deg.iter().all(|v| v.abs() < 1e-5)
            && self.scale.iter().all(|v| (*v - 1.0).abs() < 1e-6)
    }

    /// 3x3 rotation matrix rows for XYZ Euler degrees (`Rz * Ry * Rx`).
    pub fn rotation_rows(self) -> [Vec3; 3] {
        let (sx, cx) = self.rotation_deg[0].to_radians().sin_cos();
        let (sy, cy) = self.rotation_deg[1].to_radians().sin_cos();
        let (sz, cz) = self.rotation_deg[2].to_radians().sin_cos();
        [
            [cy * cz, cz * sx * sy - cx * sz, cx * cz * sy + sx * sz],
            [cy * sz, cx * cz + sx * sy * sz, cx * sy * sz - cz * sx],
            [-sy, cy * sx, cx * cy],
        ]
    }

    pub fn apply_point(self, p: Vec3) -> Vec3 {
        let scaled = [p[0] * self.scale[0], p[1] * self.scale[1], p[2] * self.scale[2]];
        let r = self.rotation_rows();
        [
            dot(r[0], scaled) + self.position[0],
            dot(r[1], scaled) + self.position[1],
            dot(r[2], scaled) + self.position[2],
        ]
    }

    pub fn apply_normal(self, n: Vec3) -> Vec3 {
        let inv_s = [
            if self.scale[0].abs() > 1e-5 { 1.0 / self.scale[0] } else { 1.0 },
            if self.scale[1].abs() > 1e-5 { 1.0 / self.scale[1] } else { 1.0 },
            if self.scale[2].abs() > 1e-5 { 1.0 / self.scale[2] } else { 1.0 },
        ];
        let sn = [n[0] * inv_s[0], n[1] * inv_s[1], n[2] * inv_s[2]];
        let r = self.rotation_rows();
        let v = [dot(r[0], sn), dot(r[1], sn), dot(r[2], sn)];
        let len = dot(v, v).sqrt();
        if len > 1e-6 { scale(v, 1.0 / len) } else { n }
    }

    /// Transforms an axis-aligned local bounding box into a conservative world AABB.
    pub fn transform_bounds(self, min: Vec3, max: Vec3) -> (Vec3, Vec3) {
        let mut out_min = [f32::INFINITY; 3];
        let mut out_max = [f32::NEG_INFINITY; 3];
        for xi in 0..2 {
            for yi in 0..2 {
                for zi in 0..2 {
                    let corner = self.apply_point([
                        if xi == 0 { min[0] } else { max[0] },
                        if yi == 0 { min[1] } else { max[1] },
                        if zi == 0 { min[2] } else { max[2] },
                    ]);
                    for i in 0..3 {
                        out_min[i] = out_min[i].min(corner[i]);
                        out_max[i] = out_max[i].max(corner[i]);
                    }
                }
            }
        }
        (out_min, out_max)
    }
}

/// Projects a 3D world point to 2D viewport coordinates (top-left origin, matching `scene3d.wgsl`).
pub fn project_to_viewport(cam: OrbitCamera, point: Vec3, viewport: [f32; 2]) -> Option<[f32; 2]> {
    let w = viewport[0];
    let h = viewport[1];
    if w <= 1.0 || h <= 1.0 {
        return None;
    }
    let aspect = (w / h).max(0.01);
    let (eye, right, up, forward) = cam.basis();
    let d = sub(point, eye);
    let x = dot(d, right);
    let y = dot(d, up);
    let z = dot(d, forward);
    let (ndc_x, ndc_y) = if cam.orthographic {
        let dist = cam.distance.max(1e-4);
        (x * (PROJ_FOCAL / aspect) / dist, y * PROJ_FOCAL / dist)
    } else {
        if z <= 1e-4 {
            return None;
        }
        ((x * (PROJ_FOCAL / aspect)) / z, (y * PROJ_FOCAL) / z)
    };
    Some([(ndc_x * 0.5 + 0.5) * w, (0.5 - ndc_y * 0.5) * h])
}

/// Builds a 3D picking ray `(origin, unit_dir)` from a 2D viewport point.
pub fn screen_pick_ray(cam: OrbitCamera, pos: [f32; 2], viewport: [f32; 2]) -> Option<(Vec3, Vec3)> {
    let w = viewport[0];
    let h = viewport[1];
    if w <= 1.0 || h <= 1.0 {
        return None;
    }
    let aspect = (w / h).max(0.01);
    let ndc_x = (pos[0] / w) * 2.0 - 1.0;
    let ndc_y = 1.0 - (pos[1] / h) * 2.0;
    let (eye, right, up, forward) = cam.basis();
    if cam.orthographic {
        let ox = ndc_x * cam.distance * aspect / PROJ_FOCAL;
        let oy = ndc_y * cam.distance / PROJ_FOCAL;
        let origin = add(eye, add(scale(right, ox), scale(up, oy)));
        Some((origin, forward))
    } else {
        let raw_dir = add(
            forward,
            add(
                scale(right, ndc_x * aspect / PROJ_FOCAL),
                scale(up, ndc_y / PROJ_FOCAL),
            ),
        );
        let len = dot(raw_dir, raw_dir).sqrt().max(1e-6);
        Some((eye, scale(raw_dir, 1.0 / len)))
    }
}

/// Ray-vs-AABB intersection returning nearest positive hit distance `t`.
pub fn ray_intersect_aabb(origin: Vec3, dir: Vec3, min: Vec3, max: Vec3) -> Option<f32> {
    let mut tmin = 0.0_f32;
    let mut tmax = f32::INFINITY;
    for i in 0..3 {
        if dir[i].abs() < 1e-7 {
            if origin[i] < min[i] || origin[i] > max[i] {
                return None;
            }
        } else {
            let inv = 1.0 / dir[i];
            let mut t1 = (min[i] - origin[i]) * inv;
            let mut t2 = (max[i] - origin[i]) * inv;
            if t1 > t2 {
                std::mem::swap(&mut t1, &mut t2);
            }
            tmin = tmin.max(t1);
            tmax = tmax.min(t2);
            if tmin > tmax {
                return None;
            }
        }
    }
    (tmax >= 0.0).then_some(tmin)
}

/// Computes a comfortable world-space gizmo arm length scaled to camera distance.
pub fn gizmo_arm_length(cam: OrbitCamera, pivot: Vec3) -> f32 {
    let (eye, _, _, _) = cam.basis();
    let d = sub(pivot, eye);
    let dist = dot(d, d).sqrt().max(0.2);
    (dist * 0.16).clamp(0.18, 2.5)
}

fn dist_point_to_segment_2d(p: [f32; 2], a: [f32; 2], b: [f32; 2]) -> f32 {
    let ab = [b[0] - a[0], b[1] - a[1]];
    let len_sq = ab[0] * ab[0] + ab[1] * ab[1];
    let t = if len_sq > 1e-5 {
        (((p[0] - a[0]) * ab[0] + (p[1] - a[1]) * ab[1]) / len_sq).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let cx = a[0] + ab[0] * t;
    let cy = a[1] + ab[1] * t;
    ((p[0] - cx).powi(2) + (p[1] - cy).powi(2)).sqrt()
}

/// Hit-tests the 3D XYZ transform gizmo arrows at `pivot`, returning the closest axis within `threshold_px`.
pub fn hit_test_gizmo_axis(
    cam: OrbitCamera,
    pivot: Vec3,
    pos: [f32; 2],
    viewport: [f32; 2],
    threshold_px: f32,
) -> Option<Axis3D> {
    let origin_2d = project_to_viewport(cam, pivot, viewport)?;
    let arm = gizmo_arm_length(cam, pivot);
    let mut best: Option<(Axis3D, f32)> = None;
    for axis in Axis3D::ALL {
        let tip_3d = add(pivot, scale(axis.unit(), arm));
        let Some(tip_2d) = project_to_viewport(cam, tip_3d, viewport) else {
            continue;
        };
        let d = dist_point_to_segment_2d(pos, origin_2d, tip_2d);
        if d <= threshold_px && best.is_none_or(|(_, bd)| d < bd) {
            best = Some((axis, d));
        }
    }
    best.map(|(axis, _)| axis)
}

/// Converts a 2D mouse delta `[dx, dy]` into signed world units along `axis` at `pivot`.
pub fn screen_delta_along_axis(
    cam: OrbitCamera,
    pivot: Vec3,
    axis: Axis3D,
    delta_px: [f32; 2],
    viewport: [f32; 2],
) -> f32 {
    let Some(p0) = project_to_viewport(cam, pivot, viewport) else {
        return 0.0;
    };
    let Some(p1) = project_to_viewport(cam, add(pivot, axis.unit()), viewport) else {
        return 0.0;
    };
    let sv = [p1[0] - p0[0], p1[1] - p0[1]];
    let len_sq = sv[0] * sv[0] + sv[1] * sv[1];
    if len_sq < 4.0 {
        return 0.0;
    }
    ((delta_px[0] * sv[0] + delta_px[1] * sv[1]) / len_sq).clamp(-5.0, 5.0)
}

/// Generates X-Ray Blender-style XYZ arrow gizmo + orange selection corner brackets.
pub fn transform_gizmo_segments(
    cam: OrbitCamera,
    bounds: (Vec3, Vec3),
    active_axis: Option<Axis3D>,
) -> Vec<(Vec3, Vec3, [f32; 3])> {
    let (min, max) = bounds;
    let pivot = scale(add(min, max), 0.5);
    let arm = gizmo_arm_length(cam, pivot);
    let head = arm * 0.19;
    let rad = arm * 0.065;
    let mut out = Vec::with_capacity(96);

    // Subtle orange selection corner ticks around the selected character's bounding box
    let sel_col = [1.0, 0.56, 0.16];
    let ext = sub(max, min);
    let corner_len = [
        (ext[0] * 0.18).clamp(0.05, 0.25),
        (ext[1] * 0.18).clamp(0.05, 0.25),
        (ext[2] * 0.14).clamp(0.05, 0.25),
    ];
    for xi in 0..2 {
        for yi in 0..2 {
            for zi in 0..2 {
                let c = [
                    if xi == 0 { min[0] } else { max[0] },
                    if yi == 0 { min[1] } else { max[1] },
                    if zi == 0 { min[2] } else { max[2] },
                ];
                let sx = if xi == 0 { 1.0 } else { -1.0 };
                let sy = if yi == 0 { 1.0 } else { -1.0 };
                let sz = if zi == 0 { 1.0 } else { -1.0 };
                out.push((c, [c[0] + sx * corner_len[0], c[1], c[2]], sel_col));
                out.push((c, [c[0], c[1] + sy * corner_len[1], c[2]], sel_col));
                out.push((c, [c[0], c[1], c[2] + sz * corner_len[2]], sel_col));
            }
        }
    }

    // Center white/orange pivot marker
    let p_rad = arm * 0.05;
    let center_col = [1.0, 0.92, 0.72];
    for axis in Axis3D::ALL {
        let u = scale(axis.unit(), p_rad);
        out.push((sub(pivot, u), add(pivot, u), center_col));
    }

    // Three world axes: Red X, Green Y, Blue Z with 3D cone arrowheads + billboard X/Y/Z labels
    let (_, cam_right, cam_up, _) = cam.basis();
    let glyph_sz = arm * 0.11;
    let push_glyph = |out: &mut Vec<(Vec3, Vec3, [f32; 3])>,
                      center: Vec3,
                      axis: Axis3D,
                      col: [f32; 3]| {
        let pt = |gx: f32, gy: f32| {
            add(
                center,
                add(
                    scale(cam_right, gx * glyph_sz),
                    scale(cam_up, gy * glyph_sz),
                ),
            )
        };
        match axis {
            Axis3D::X => {
                out.push((pt(-0.7, 1.0), pt(0.7, -1.0), col));
                out.push((pt(0.7, 1.0), pt(-0.7, -1.0), col));
            }
            Axis3D::Y => {
                out.push((pt(-0.75, 1.0), pt(0.0, 0.05), col));
                out.push((pt(0.75, 1.0), pt(0.0, 0.05), col));
                out.push((pt(0.0, 0.05), pt(0.0, -1.0), col));
            }
            Axis3D::Z => {
                out.push((pt(-0.7, 1.0), pt(0.7, 1.0), col));
                out.push((pt(0.7, 1.0), pt(-0.7, -1.0), col));
                out.push((pt(-0.7, -1.0), pt(0.7, -1.0), col));
            }
        }
    };

    for axis in Axis3D::ALL {
        let dir = axis.unit();
        let col = if active_axis == Some(axis) {
            [1.0, 0.96, 0.40]
        } else {
            axis.color()
        };
        let tip = add(pivot, scale(dir, arm));
        out.push((pivot, tip, col));

        let ref_v = if dir[2].abs() < 0.9 {
            [0.0, 0.0, 1.0]
        } else {
            [1.0, 0.0, 0.0]
        };
        let u = cross(ref_v, dir);
        let v = cross(dir, u);
        let base = add(pivot, scale(dir, arm - head));
        let ring = [
            add(base, scale(u, rad)),
            add(base, scale(v, rad)),
            add(base, scale(u, -rad)),
            add(base, scale(v, -rad)),
        ];
        for i in 0..4 {
            out.push((tip, ring[i], col));
            out.push((ring[i], ring[(i + 1) % 4], col));
        }
        let label_pos = add(pivot, scale(dir, arm + glyph_sz * 1.9));
        push_glyph(&mut out, label_pos, axis, col);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn transform_moves_rotates_scales_and_ray_picks() {
        let t = Transform3D {
            position: [1.0, -0.5, 0.25],
            rotation_deg: [0.0, 0.0, 90.0],
            scale: [2.0, 1.0, 1.0],
        };
        let p = t.apply_point([1.0, 0.0, 0.0]);
        assert!((p[0] - 1.0).abs() < 1e-4);
        assert!((p[1] - 1.5).abs() < 1e-4);
        assert!((p[2] - 0.25).abs() < 1e-4);

        let mut cam = OrbitCamera::default();
        cam.target = [0.0, 0.0, 0.85];
        cam.yaw = -std::f32::consts::FRAC_PI_2;
        cam.pitch = 0.0;
        cam.distance = 3.0;
        let vp = [1280.0, 720.0];
        let screen = project_to_viewport(cam, cam.target, vp).unwrap();
        assert!((screen[0] - 640.0).abs() < 1.0);
        assert!((screen[1] - 360.0).abs() < 1.0);

        let (ro, rd) = screen_pick_ray(cam, screen, vp).unwrap();
        assert!(ray_intersect_aabb(ro, rd, [-0.5, -0.5, 0.0], [0.5, 0.5, 1.7]).is_some());
        let z_tip = project_to_viewport(
            cam,
            add(cam.target, [0.0, 0.0, gizmo_arm_length(cam, cam.target) * 0.8]),
            vp,
        )
        .unwrap();
        assert_eq!(hit_test_gizmo_axis(cam, cam.target, z_tip, vp, 16.0), Some(Axis3D::Z));
    }
}
