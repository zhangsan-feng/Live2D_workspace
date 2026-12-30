//! Bound the deformation of forehead and cheek-lock meshes after projection
//! and seam attachment. Retain the driven root and rigid swing, then keep as
//! much of the elastic deformation as the original mesh dimensions allow.

use crate::live2d::{
    deformer::{anchors::UnifiedAnchors, part_deform::RuntimePart},
    grip_glue::sample_grid,
    roles::PartRole,
};

const MAX_WIDTH_STRETCH: f32 = 1.025;
const MAX_LENGTH_STRETCH: f32 = 1.10;
const MAX_DIAGONAL_STRETCH: f32 = 1.065;

type Point = [f32; 2];

pub(in crate::live2d::deformer) fn preserve_fringe(
    parts: &mut [RuntimePart],
    fringe: &[usize],
    scale: f32,
) {
    for &index in fringe {
        preserve(&mut parts[index], scale);
    }
}

pub(in crate::live2d::deformer) fn preserve_side_locks(
    parts: &mut [RuntimePart],
    anchors: &UnifiedAnchors,
    scale: f32,
) {
    let Some(face) = anchors.face_base_bounds else {
        return;
    };
    let eye_y = anchors.eye_center_y;
    for part in parts {
        let b = part.meta.bounds;
        if part.role != PartRole::HairSide
            || anchors.face_base_z.is_some_and(|z| part.meta.z_index <= z)
            || b.h > face.h * 0.9
            || b.y >= eye_y + face.h * 0.2
            || b.y + b.h <= eye_y - face.h * 0.35
        {
            continue;
        }
        preserve(part, scale);
    }
}

fn point(buffer: &[f32], i: usize) -> Point {
    [buffer[i * 2], buffer[i * 2 + 1]]
}

fn sub(a: Point, b: Point) -> Point {
    [a[0] - b[0], a[1] - b[1]]
}

fn dot(a: Point, b: Point) -> f32 {
    a[0] * b[0] + a[1] * b[1]
}

fn cross(a: Point, b: Point) -> f32 {
    a[0] * b[1] - a[1] * b[0]
}

fn for_each_edge(cols: usize, rows: usize, mut visit: impl FnMut(usize, usize, f32)) {
    let stride = cols + 1;
    for r in 0..=rows {
        for c in 0..=cols {
            let i = r * stride + c;
            if c < cols {
                visit(i, i + 1, MAX_WIDTH_STRETCH);
            }
            if r < rows {
                visit(i, i + stride, MAX_LENGTH_STRETCH);
                if c < cols {
                    visit(i + 1, i + stride, MAX_DIAGONAL_STRETCH);
                }
            }
        }
    }
}

fn is_rectangular_grid(part: &RuntimePart) -> bool {
    let grid = &part.grid;
    let cols = grid.cols;
    let rows = grid.rows;
    let stride = cols + 1;
    if cols == 0
        || rows == 0
        || part.base_positions.len() != 2 * stride * (rows + 1)
        || part.deformed_positions.len() != part.base_positions.len()
    {
        return false;
    }
    // Authored triangle meshes may coincidentally have the same vertex count.
    // Only apply the row/column constraint to actual axis-aligned rest grids.
    let base = &part.base_positions;
    for r in 0..=rows {
        for c in 0..=cols {
            let p = point(base, r * stride + c);
            if (p[0] - point(base, c)[0]).abs() > 1e-3
                || (p[1] - point(base, r * stride)[1]).abs() > 1e-3
            {
                return false;
            }
        }
    }
    true
}

fn preserve(part: &mut RuntimePart, scale: f32) {
    if !part.meta.visible || part.meta.turn.legacy || !is_rectangular_grid(part) {
        return;
    }
    let grid = &part.grid;
    let scale = scale.max(0.01);
    let base = &part.base_positions;
    let live = &mut part.deformed_positions;
    let mut stretched = false;
    for_each_edge(grid.cols, grid.rows, |i, j, limit| {
        let rest = sub(point(base, j), point(base, i));
        let moved = sub(point(live, j), point(live, i));
        stretched |= dot(moved, moved) > dot(rest, rest) * (scale * limit).powi(2);
    });
    if !stretched {
        return;
    }

    // Keep the authored root at its final animated position. Fit a single
    // rotation about it to preserve the pendulum's coherent swing.
    let root = [
        part.meta.pivot[0].clamp(grid.x, grid.x + grid.w),
        part.meta.pivot[1].clamp(grid.y, grid.y + grid.h),
    ];
    let live_root = sample_grid(grid, live, root[0], root[1]);
    let mut a = 0.0;
    let mut b = 0.0;
    for (rest, moved) in base.chunks_exact(2).zip(live.chunks_exact(2)) {
        let r = sub([rest[0], rest[1]], root);
        let m = sub([moved[0], moved[1]], live_root);
        a += dot(r, m);
        b += cross(r, m);
    }
    let (s, c) = b.atan2(a).sin_cos();
    let rotate = |[x, y]: Point| [scale * (c * x - s * y), scale * (s * x + c * y)];

    // Every edge is rigid + t * elastic. Solve the positive root of its
    // squared-length inequality, using one common t for the entire mesh so
    // adjacent triangles and feathered tiles cannot develop new wrinkles.
    let mut mix = 1.0_f32;
    for_each_edge(grid.cols, grid.rows, |i, j, limit| {
        let rest = sub(point(base, j), point(base, i));
        let moved = sub(point(live, j), point(live, i));
        let max2 = dot(rest, rest) * (scale * limit).powi(2);
        if dot(moved, moved) <= max2 {
            return;
        }
        let rigid = rotate(rest);
        let delta = sub(moved, rigid);
        let qa = dot(delta, delta);
        if qa <= 1e-8 {
            return;
        }
        let qb = dot(rigid, delta);
        let qc = (dot(rigid, rigid) - max2).min(0.0);
        let discriminant = (qb * qb - qa * qc).max(0.0).sqrt();
        let hit = if qb >= 0.0 {
            -qc / (qb + discriminant).max(1e-8)
        } else {
            (-qb + discriminant) / qa
        };
        mix = mix.min(hit.clamp(0.0, 1.0));
    });
    for (rest, moved) in base.chunks_exact(2).zip(live.chunks_exact_mut(2)) {
        let rigid = rotate(sub([rest[0], rest[1]], root));
        for i in 0..2 {
            let target = live_root[i] + rigid[i];
            moved[i] = target + (moved[i] - target) * mix;
        }
    }
}
