//! Grip anchor bindings (topological sort, grid sampling, rigid/pendulum/blend) & seam glue solver.

use std::collections::{HashMap, HashSet};

use super::{
    manifest::{GlueStrength, PartBounds, PartGrip, PartGripMode, PartMeta},
    math::clamp01,
    params::Live2DParams,
};

/// Rectangular mesh grid view used for exact barycentric sampling by grip bindings.
#[derive(Debug, Clone)]
pub struct PartGridMeta {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub cols: usize,
    pub rows: usize,
    pub u_breaks: Option<Vec<f32>>,
    pub v_breaks: Option<Vec<f32>>,
}

#[inline]
pub fn resolve_effective_grip_mode(grip: &PartGrip, is_pendant: bool) -> PartGripMode {
    if let Some(m) = grip.mode {
        return m;
    }
    if grip.at2.is_some() {
        return PartGripMode::Rigid;
    }
    if is_pendant {
        PartGripMode::Pendulum
    } else {
        PartGripMode::Blend
    }
}

/// Inserts pivot and grip coordinates as explicit axis breakpoints so grid interpolation is exact.
pub fn grip_axis_breaks(
    existing: Option<Vec<f32>>,
    count: usize,
    start: f32,
    length: f32,
    pivot: f32,
    grip: f32,
) -> Vec<f32> {
    let mut pts = existing.unwrap_or_else(|| {
        (0..=count).map(|i| i as f32 / count.max(1) as f32).collect()
    });
    if length > 1e-6 {
        pts.push(clamp01((pivot - start) / length));
        pts.push(clamp01((grip - start) / length));
    }
    pts.sort_by(|a, b| a.total_cmp(b));
    pts.dedup_by(|a, b| (*a - *b).abs() < 1e-6);
    pts
}

fn locate_axis(t: f32, n: usize, breaks: Option<&[f32]>) -> (usize, f32) {
    let Some(br) = breaks else {
        let s = t * n as f32;
        let i = (s.floor() as isize).clamp(0, (n.saturating_sub(1)) as isize) as usize;
        return (i, (s - i as f32).clamp(0.0, 1.0));
    };
    let mut i = 0usize;
    while i + 1 < n && br[i + 1] < t {
        i += 1;
    }
    let span = br[i + 1] - br[i];
    let f = if span > 1e-6 {
        clamp01((t - br[i]) / span)
    } else {
        0.0
    };
    (i, f)
}

/// Samples a deformed rectangular grid at rest canvas point `(px, py)` matching the triangle split.
pub fn sample_grid(grid: &PartGridMeta, positions: &[f32], px: f32, py: f32) -> [f32; 2] {
    let u = clamp01((px - grid.x) / grid.w.max(1e-6));
    let v = clamp01((py - grid.y) / grid.h.max(1e-6));
    let (c, fu) = locate_axis(u, grid.cols, grid.u_breaks.as_deref());
    let (r, fv) = locate_axis(v, grid.rows, grid.v_breaks.as_deref());
    let stride = grid.cols + 1;
    let i00 = (r * stride + c) * 2;
    let i10 = i00 + 2;
    let i01 = i00 + stride * 2;
    let i11 = i01 + 2;
    if i11 + 1 >= positions.len() {
        return [px, py];
    }
    let w11 = (fu + fv - 1.0).max(0.0);
    let w00 = (1.0 - fu - fv).max(0.0);
    let w10 = fu - w11;
    let w01 = fv - w11;
    [
        positions[i00] * w00 + positions[i10] * w10 + positions[i01] * w01 + positions[i11] * w11,
        positions[i00 + 1] * w00
            + positions[i10 + 1] * w10
            + positions[i01 + 1] * w01
            + positions[i11 + 1] * w11,
    ]
}

/// Samples live position `[tx, ty]` and local unit rotation `[cos, sin]` on a target grid.
pub fn sample_grid_rigid_frame(
    grid: &PartGridMeta,
    positions: &[f32],
    gx: f32,
    gy: f32,
) -> [f32; 4] {
    let [tx, ty] = sample_grid(grid, positions, gx, gy);
    let step = (0.05 * grid.w.min(grid.h)).clamp(2.0, 8.0);
    let right_room = grid.x + grid.w - gx;
    let left_room = gx - grid.x;
    let down_room = grid.y + grid.h - gy;
    let up_room = gy - grid.y;
    let (ex, ey) = if right_room >= left_room && right_room > 0.001 {
        (step.min(right_room), 0.0)
    } else if left_room > 0.001 {
        (-step.min(left_room), 0.0)
    } else if down_room >= up_room && down_room > 0.001 {
        (0.0, step.min(down_room))
    } else if up_room > 0.001 {
        (0.0, -step.min(up_room))
    } else {
        (0.0, 0.0)
    };
    let e_len = ex.hypot(ey);
    if e_len <= 1e-4 {
        return [tx, ty, 1.0, 0.0];
    }
    let [px, py] = sample_grid(grid, positions, gx + ex, gy + ey);
    let dx = px - tx;
    let dy = py - ty;
    let d_len = dx.hypot(dy);
    if d_len <= 1e-6 {
        return [tx, ty, 1.0, 0.0];
    }
    let ux0 = ex / e_len;
    let uy0 = ey / e_len;
    let ux1 = dx / d_len;
    let uy1 = dy / d_len;
    let cos_t = ux1 * ux0 + uy1 * uy0;
    let sin_t = uy1 * ux0 - ux1 * uy0;
    [tx, ty, cos_t, sin_t]
}

/// Returns indices of parts with `grip` in topological dependency order (targets before sources).
pub fn resolve_grip_order(parts: &[PartMeta]) -> Vec<usize> {
    let mut by_id = HashMap::with_capacity(parts.len());
    for (idx, p) in parts.iter().enumerate() {
        by_id.insert(p.id.as_str(), idx);
    }
    let mut state = vec![0u8; parts.len()];
    let mut ordered = Vec::new();

    fn visit(
        idx: usize,
        parts: &[PartMeta],
        by_id: &HashMap<&str, usize>,
        state: &mut [u8],
        ordered: &mut Vec<usize>,
    ) {
        if state[idx] != 0 {
            return;
        }
        state[idx] = 1;
        if let Some(grip) = &parts[idx].grip {
            if let Some(&t1) = by_id.get(grip.part.as_str())
                && t1 != idx
            {
                visit(t1, parts, by_id, state, ordered);
            }
            if let Some(p2) = &grip.part2
                && let Some(&t2) = by_id.get(p2.as_str())
                && t2 != idx
            {
                visit(t2, parts, by_id, state, ordered);
            }
            ordered.push(idx);
        }
        state[idx] = 2;
    }

    for idx in 0..parts.len() {
        if parts[idx].grip.is_some() {
            visit(idx, parts, &by_id, &mut state, &mut ordered);
        }
    }
    ordered
}

pub fn apply_grip_offset_in_place(
    deformed: &mut [f32],
    base: &[f32],
    root_x: f32,
    root_y: f32,
    grip_x: f32,
    grip_y: f32,
    dx: f32,
    dy: f32,
) {
    if dx.abs() < 1e-4 && dy.abs() < 1e-4 {
        return;
    }
    let ax = grip_x - root_x;
    let ay = grip_y - root_y;
    let len2 = ax * ax + ay * ay;
    for i in (0..base.len()).step_by(2) {
        let w = if len2 < 1e-6 {
            1.0
        } else {
            let t = clamp01(((base[i] - root_x) * ax + (base[i + 1] - root_y) * ay) / len2);
            t * t * (3.0 - 2.0 * t)
        };
        if w > 0.0 {
            deformed[i] += dx * w;
            deformed[i + 1] += dy * w;
        }
    }
}

pub fn apply_rigid_grip_offset_in_place(deformed: &mut [f32], dx: f32, dy: f32) {
    if dx.abs() < 1e-4 && dy.abs() < 1e-4 {
        return;
    }
    for i in (0..deformed.len()).step_by(2) {
        deformed[i] += dx;
        deformed[i + 1] += dy;
    }
}

pub fn deform_pendant_rest_in_place(
    base: &[f32],
    deformed: &mut [f32],
    pivot_x: f32,
    pivot_y: f32,
    theta: f32,
) {
    if theta.abs() < 1e-6 {
        deformed.copy_from_slice(base);
        return;
    }
    let (s, c) = theta.sin_cos();
    for i in (0..base.len()).step_by(2) {
        let rx = base[i] - pivot_x;
        let ry = base[i + 1] - pivot_y;
        deformed[i] = pivot_x + rx * c - ry * s;
        deformed[i + 1] = pivot_y + rx * s + ry * c;
    }
}

#[allow(clippy::too_many_arguments)]
pub fn apply_rigid_se2_grip_from_rest(
    deformed: &mut [f32],
    base: &[f32],
    ax: f32,
    ay: f32,
    tx: f32,
    ty: f32,
    cos_t: f32,
    sin_t: f32,
    scale: f32,
) {
    let a = cos_t * scale;
    let b = sin_t * scale;
    for i in (0..base.len()).step_by(2) {
        let rx = base[i] - ax;
        let ry = base[i + 1] - ay;
        deformed[i] = tx + a * rx - b * ry;
        deformed[i + 1] = ty + b * rx + a * ry;
    }
}

#[allow(clippy::too_many_arguments)]
pub fn apply_similarity_grip_from_rest(
    deformed: &mut [f32],
    base: &[f32],
    ax1: f32,
    ay1: f32,
    ax2: f32,
    ay2: f32,
    tx1: f32,
    ty1: f32,
    tx2: f32,
    ty2: f32,
) {
    let sx = ax2 - ax1;
    let sy = ay2 - ay1;
    let s2 = sx * sx + sy * sy;
    if s2 < 1e-4 {
        let dx = tx1 - ax1;
        let dy = ty1 - ay1;
        for i in (0..base.len()).step_by(2) {
            deformed[i] = base[i] + dx;
            deformed[i + 1] = base[i + 1] + dy;
        }
        return;
    }
    let tx = tx2 - tx1;
    let ty = ty2 - ty1;
    let mut a = (tx * sx + ty * sy) / s2;
    let mut b = (ty * sx - tx * sy) / s2;
    let scale = a.hypot(b);
    if scale <= 1e-6 {
        a = 0.45;
        b = 0.0;
    } else if scale < 0.45 {
        let f = 0.45 / scale;
        a *= f;
        b *= f;
    } else if scale > 2.2 {
        let f = 2.2 / scale;
        a *= f;
        b *= f;
    }
    for i in (0..base.len()).step_by(2) {
        let rx = base[i] - ax1;
        let ry = base[i + 1] - ay1;
        deformed[i] = tx1 + a * rx - b * ry;
        deformed[i + 1] = ty1 + b * rx + a * ry;
    }
}

/// Finds vertex index pairs `(iA, iB)` between two parts within `near` pixels at rest.
pub fn build_glue_pairs(
    rest_a: &[f32],
    rest_b: &[f32],
    near: f32,
    within: Option<PartBounds>,
) -> Vec<(usize, usize)> {
    let in_box = |x: f32, y: f32| match within {
        None => true,
        Some(w) => x >= w.x && x <= w.x + w.w && y >= w.y && y <= w.y + w.h,
    };
    let near2 = near * near;
    let na = rest_a.len() / 2;
    let nb = rest_b.len() / 2;
    let mut seen = HashSet::new();
    let mut pairs = Vec::new();

    for i in 0..na {
        let (x, y) = (rest_a[2 * i], rest_a[2 * i + 1]);
        if !in_box(x, y) {
            continue;
        }
        let mut best = None;
        let mut bd = near2;
        for j in 0..nb {
            let (qx, qy) = (rest_b[2 * j], rest_b[2 * j + 1]);
            if !in_box(qx, qy) {
                continue;
            }
            let d = (qx - x) * (qx - x) + (qy - y) * (qy - y);
            if d <= bd {
                bd = d;
                best = Some(j);
            }
        }
        if let Some(j) = best
            && seen.insert((i, j))
        {
            pairs.push((i, j));
        }
    }
    for j in 0..nb {
        let (x, y) = (rest_b[2 * j], rest_b[2 * j + 1]);
        if !in_box(x, y) {
            continue;
        }
        let mut best = None;
        let mut bd = near2;
        for i in 0..na {
            let (qx, qy) = (rest_a[2 * i], rest_a[2 * i + 1]);
            if !in_box(qx, qy) {
                continue;
            }
            let d = (qx - x) * (qx - x) + (qy - y) * (qy - y);
            if d <= bd {
                bd = d;
                best = Some(i);
            }
        }
        if let Some(i) = best
            && seen.insert((i, j))
        {
            pairs.push((i, j));
        }
    }
    pairs
}

pub fn glue_strength_at(strength: &GlueStrength, params: &Live2DParams) -> f32 {
    match strength {
        GlueStrength::Constant(v) => *v,
        GlueStrength::Curve { param, keys, values } => {
            if keys.is_empty() || values.is_empty() {
                return 0.0;
            }
            let v = params.get(param);
            if v <= keys[0] {
                return values[0];
            }
            if v >= keys[keys.len() - 1] {
                return values[values.len() - 1];
            }
            let mut k = 0usize;
            while k + 2 < keys.len() && v > keys[k + 1] {
                k += 1;
            }
            let t = (v - keys[k]) / (keys[k + 1] - keys[k]).max(1e-6);
            values[k] * (1.0 - t) + values[k + 1] * t
        }
    }
}
