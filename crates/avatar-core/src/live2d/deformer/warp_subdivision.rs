//! Retessellate the evaluated deformation (not the texture or the source keyform).
//! Optional interpolating cubic patches are equivalent to tensor-product Bezier
//! patches with Catmull-Rom tangents; their boundary tangents are extrapolated.
use super::*;
use crate::live2d::layer_tree::warp_info::WarpSubdivision;

pub(super) fn update(
    def: &RuntimeDeformer,
    states: &mut [DeformerState],
    index: usize,
    settings: Option<WarpSubdivision>,
    rotation: [f32; 2],
) -> bool {
    let source = states[index].source_grid;
    states[index].cols = source[0];
    states[index].rows = source[1];
    states[index].resampled = false;
    let Some(settings) = settings.filter(|s| s.valid() && *s != WarpSubdivision::default()) else {
        return false;
    };
    if def.is_rotation {
        return false;
    }
    let native = |u: f32, v: f32| -> [f32; 2] {
        if def.is_cubic_bezier {
            if let (Ok(dx), Ok(dy)) = (
                def.live_dx.as_slice().try_into(),
                def.live_dy.as_slice().try_into(),
            ) {
                return eval_cubic_warp_delta(u, v, dx, dy);
            }
        }
        let (x, tx) = cell(u, source[0]);
        let (y, ty) = cell(v, source[1]);
        let k = y * (source[0] + 1) + x;
        let s = source[0] + 1;
        let sample = |data: &[f32]| {
            let val = |i| data.get(i).copied().unwrap_or(0.0);
            lerp(
                lerp(val(k), val(k + 1), tx),
                lerp(val(k + s), val(k + s + 1), tx),
                ty,
            )
        };
        [sample(&def.live_dx), sample(&def.live_dy)]
    };
    let patches = settings.bezier.map(|[nx, ny]| {
        let mut knots = Vec::with_capacity((nx + 1) * (ny + 1));
        for y in 0..=ny {
            for x in 0..=nx {
                knots.push(native(x as f32 / nx as f32, y as f32 / ny as f32));
            }
        }
        ([nx, ny], knots)
    });
    let [nx, ny] = settings.grid.unwrap_or(source);
    let mut dx = Vec::with_capacity((nx + 1) * (ny + 1));
    let mut dy = Vec::with_capacity(dx.capacity());
    for y in 0..=ny {
        for x in 0..=nx {
            let u = x as f32 / nx as f32;
            let v = y as f32 / ny as f32;
            let p = patches.as_ref().map_or_else(
                || native(u, v),
                |(size, points)| cubic_patch(points, *size, u, v),
            );
            dx.push(p[0]);
            dy.push(p[1]);
        }
    }
    states[index].cols = nx;
    states[index].rows = ny;
    states[index].resampled = true;
    update_deformer_state(states, index, &dx, &dy, rotation[0], rotation[1]);
    true
}

fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}
fn cell(t: f32, n: usize) -> (usize, f32) {
    let q = t.clamp(0.0, 1.0) * n as f32;
    let i = (q.floor() as usize).min(n - 1);
    (i, q - i as f32)
}
fn cubic(a: f32, b: f32, c: f32, d: f32, t: f32) -> f32 {
    // Cubic Bezier with control points b, b+(c-a)/6, c-(d-b)/6, c.
    let p = b + (c - a) / 6.0;
    let q = c - (d - b) / 6.0;
    lerp(
        lerp(lerp(b, p, t), lerp(p, q, t), t),
        lerp(lerp(p, q, t), lerp(q, c, t), t),
        t,
    )
}
fn cubic_patch(points: &[[f32; 2]], size: [usize; 2], u: f32, v: f32) -> [f32; 2] {
    let [nx, ny] = size;
    let (x, tx) = cell(u, nx);
    let (y, ty) = cell(v, ny);
    let mut out = [0.0; 2];
    for axis in 0..2 {
        let sample_x = |ix: isize, iy: usize| {
            let get = |x: usize| points[iy * (nx + 1) + x][axis];
            if ix < 0 {
                2.0 * get(0) - get(1)
            } else if ix > nx as isize {
                2.0 * get(nx) - get(nx - 1)
            } else {
                get(ix as usize)
            }
        };
        let sample = |ix: isize, iy: isize| {
            if iy < 0 {
                2.0 * sample_x(ix, 0) - sample_x(ix, 1)
            } else if iy > ny as isize {
                2.0 * sample_x(ix, ny) - sample_x(ix, ny - 1)
            } else {
                sample_x(ix, iy as usize)
            }
        };
        let row = |iy: isize| {
            cubic(
                sample(x as isize - 1, iy),
                sample(x as isize, iy),
                sample(x as isize + 1, iy),
                sample(x as isize + 2, iy),
                tx,
            )
        };
        out[axis] = cubic(
            row(y as isize - 1),
            row(y as isize),
            row(y as isize + 1),
            row(y as isize + 2),
            ty,
        );
    }
    out
}
