//! Multi-axis keyform compilation, nested warp/rotation deformers, and blend shapes.

use super::{
    manifest::{Head9AxisDeformer, KeyformInterpolation, RigKeyforms, VertexShape},
    params::Live2DParams,
};

/// Compiled multi-axis keyform table ready for allocation-free per-frame evaluation.
#[derive(Debug, Clone)]
pub struct CompiledKeyforms {
    pub axes: Vec<String>,
    pub keys: Vec<Vec<f32>>,
    pub def_idx: Vec<isize>,
    pub sizes: Vec<usize>,
    pub n: usize,
    pub dx: Vec<Vec<f32>>,
    pub dy: Vec<Vec<f32>>,
    pub angle: Vec<f32>,
    pub scale_m1: Vec<f32>,
    pub synth: Vec<bool>,
    pub extended: bool,
}

fn keyform_index(sizes: &[usize], idx: &[usize]) -> usize {
    let mut index = 0usize;
    for a in (0..sizes.len()).rev() {
        index = index * sizes[a] + idx[a];
    }
    index
}

fn decode_index(sizes: &[usize], mut index: usize, out: &mut [usize]) {
    for a in 0..sizes.len() {
        out[a] = index % sizes[a];
        index /= sizes[a];
    }
}

/// Compiles a `RigKeyforms` grid, synthesizing omitted diagonal corners from axis lines.
pub fn compile_keyforms(kf: &RigKeyforms, point_count: usize) -> CompiledKeyforms {
    let m = kf.axes.len();
    let sizes: Vec<usize> = kf.keys.iter().map(Vec::len).collect();
    let total: usize = sizes.iter().product::<usize>().max(1);
    let def_idx: Vec<isize> = kf
        .keys
        .iter()
        .enumerate()
        .map(|(a, ks)| {
            let def = kf.defaults.get(a).copied().unwrap_or(0.0);
            ks.iter()
                .position(|&v| (v - def).abs() < 1e-5)
                .map_or(-1, |i| i as isize)
        })
        .collect();

    let zeros = vec![0.0f32; point_count];
    let mut dx = vec![zeros.clone(); total];
    let mut dy = vec![zeros.clone(); total];
    let mut angle = vec![0.0f32; total];
    let mut scale_m1 = vec![0.0f32; total];
    let mut synth = vec![false; total];
    let mut idx = vec![0usize; m];

    for f in 0..total {
        if let Some(Some(form)) = kf.forms.get(f) {
            dx[f] = form.dx.clone();
            dy[f] = form.dy.clone();
            dx[f].resize(point_count, 0.0);
            dy[f].resize(point_count, 0.0);
            angle[f] = form.angle.unwrap_or(0.0);
            scale_m1[f] = form.scale.unwrap_or(1.0) - 1.0;
            continue;
        }
        decode_index(&sizes, f, &mut idx);
        let mut off = 0usize;
        for a in 0..m {
            if idx[a] as isize != def_idx[a] {
                off += 1;
            }
        }
        if off > 1 && def_idx.iter().all(|&d| d >= 0) {
            synth[f] = true;
        }
    }

    if def_idx.iter().all(|&d| d >= 0) {
        let def_usize: Vec<usize> = def_idx.iter().map(|&d| d as usize).collect();
        let base = keyform_index(&sizes, &def_usize);
        let mut line_idx = vec![0usize; m];
        for f in 0..total {
            if !synth[f] {
                continue;
            }
            decode_index(&sizes, f, &mut idx);
            let mut lines = Vec::new();
            for a in 0..m {
                if idx[a] == def_usize[a] {
                    continue;
                }
                for b in 0..m {
                    line_idx[b] = if b == a { idx[a] } else { def_usize[b] };
                }
                lines.push(keyform_index(&sizes, &line_idx));
            }
            if lines.is_empty() {
                continue;
            }
            let k = (lines.len() - 1) as f32;
            let mut sx = vec![0.0f32; point_count];
            let mut sy = vec![0.0f32; point_count];
            for i in 0..point_count {
                let mut vx = 0.0f32;
                let mut vy = 0.0f32;
                for &li in &lines {
                    vx += dx[li][i];
                    vy += dy[li][i];
                }
                sx[i] = vx - k * dx[base][i];
                sy[i] = vy - k * dy[base][i];
            }
            dx[f] = sx;
            dy[f] = sy;
            let va: f32 = lines.iter().map(|&li| angle[li]).sum();
            let vs: f32 = lines.iter().map(|&li| scale_m1[li]).sum();
            angle[f] = va - k * angle[base];
            scale_m1[f] = vs - k * scale_m1[base];
        }
    }

    CompiledKeyforms {
        axes: kf.axes.clone(),
        keys: kf.keys.clone(),
        def_idx,
        sizes,
        n: point_count,
        dx,
        dy,
        angle,
        scale_m1,
        synth,
        extended: kf.interpolation == KeyformInterpolation::Extended,
    }
}

fn add_parabola(k: &[f32], i0: usize, v: f32, s: f32, w: &mut [f32; 4], off: usize) {
    let a = k[i0];
    let b = k[i0 + 1];
    let c = k[i0 + 2];
    w[off] += s * ((v - b) * (v - c)) / ((a - b) * (a - c));
    w[off + 1] += s * ((v - a) * (v - c)) / ((b - a) * (b - c));
    w[off + 2] += s * ((v - a) * (v - b)) / ((c - a) * (c - b));
}

fn locate_extended(
    c: &CompiledKeyforms,
    params: &Live2DParams,
    lo: &mut [usize],
    cnt: &mut [usize],
    weights: &mut [[f32; 4]],
) {
    for a in 0..c.axes.len() {
        let k = &c.keys[a];
        let nk = k.len();
        weights[a] = [0.0; 4];
        if nk <= 1 {
            lo[a] = 0;
            cnt[a] = 1;
            weights[a][0] = 1.0;
            continue;
        }
        let v = params.get(&c.axes[a]).clamp(k[0], k[nk - 1]);
        let mut s = 0usize;
        while s < nk - 2 && k[s + 1] <= v {
            s += 1;
        }
        let t = (v - k[s]) / (k[s + 1] - k[s]).max(1e-6);
        if nk == 2 {
            lo[a] = 0;
            cnt[a] = 2;
            weights[a][0] = 1.0 - t;
            weights[a][1] = t;
            continue;
        }
        let has_left = s >= 1;
        let has_right = s + 2 <= nk - 1;
        let base = if has_left { s - 1 } else { s };
        lo[a] = base;
        cnt[a] = if has_left && has_right { 4 } else { 3 };
        if has_left && has_right {
            add_parabola(k, s - 1, v, 1.0 - t, &mut weights[a], 0);
            add_parabola(k, s, v, t, &mut weights[a], 1);
        } else {
            add_parabola(k, base, v, 1.0, &mut weights[a], 0);
        }
    }
}

fn locate_linear(
    c: &CompiledKeyforms,
    params: &Live2DParams,
    near: &mut [usize],
    far: &mut [usize],
    t_far: &mut [f32],
) {
    for a in 0..c.axes.len() {
        let k = &c.keys[a];
        let nk = k.len();
        if nk <= 1 {
            near[a] = 0;
            far[a] = 0;
            t_far[a] = 0.0;
            continue;
        }
        let d = c.def_idx[a];
        let v = params.get(&c.axes[a]).clamp(k[0], k[nk - 1]);
        let mut s = 0usize;
        while s < nk - 2 && k[s + 1] <= v {
            s += 1;
        }
        let span = (k[s + 1] - k[s]).max(1e-6);
        if d >= 0 && (s + 1) as isize <= d {
            near[a] = s + 1;
            far[a] = s;
            t_far[a] = (k[s + 1] - v) / span;
        } else {
            near[a] = s;
            far[a] = s + 1;
            t_far[a] = (v - k[s]) / span;
        }
    }
}

/// Evaluates control-point deltas into `out_dx`/`out_dy`. Returns `true` if any delta is non-zero.
pub fn eval_keyforms_into(
    c: &CompiledKeyforms,
    params: &Live2DParams,
    out_dx: &mut [f32],
    out_dy: &mut [f32],
) -> bool {
    let m = c.axes.len().min(3);
    if m == 0 || c.n == 0 {
        out_dx.fill(0.0);
        out_dy.fill(0.0);
        return false;
    }

    if c.extended {
        let mut lo = [0usize; 3];
        let mut cnt = [1usize; 3];
        let mut weights = [[0.0f32; 4]; 3];
        locate_extended(c, params, &mut lo[..m], &mut cnt[..m], &mut weights[..m]);
        out_dx.fill(0.0);
        out_dy.fill(0.0);
        let combos: usize = cnt[..m].iter().product();
        let mut idx = [0usize; 3];
        for q in 0..combos {
            let mut r = q;
            let mut w = 1.0f32;
            for a in 0..m {
                let j = r % cnt[a];
                r /= cnt[a];
                idx[a] = lo[a] + j;
                w *= weights[a][j];
            }
            if w == 0.0 {
                continue;
            }
            let f = keyform_index(&c.sizes, &idx[..m]);
            let fx = &c.dx[f];
            let fy = &c.dy[f];
            for i in 0..c.n {
                out_dx[i] += w * fx[i];
                out_dy[i] += w * fy[i];
            }
        }
        return (0..c.n).any(|i| out_dx[i].abs() > 1e-5 || out_dy[i].abs() > 1e-5);
    }

    let mut near = [0usize; 3];
    let mut far = [0usize; 3];
    let mut t_far = [0.0f32; 3];
    locate_linear(c, params, &mut near[..m], &mut far[..m], &mut t_far[..m]);
    let mut idx = [0usize; 3];

    if m == 2 && near[0] as isize == c.def_idx[0] && near[1] as isize == c.def_idx[1] {
        idx[0] = far[0];
        idx[1] = far[1];
        let corner = keyform_index(&c.sizes, &idx[..2]);
        if c.synth[corner] {
            let tx = t_far[0];
            let ty = t_far[1];
            let g0 = keyform_index(&c.sizes, &[near[0], near[1]]);
            let gx = keyform_index(&c.sizes, &[far[0], near[1]]);
            let gy = keyform_index(&c.sizes, &[near[0], far[1]]);
            let w0 = 1.0 - tx - ty;
            let mut non_zero = false;
            for i in 0..c.n {
                let dx = c.dx[g0][i] * w0 + c.dx[gx][i] * tx + c.dx[gy][i] * ty;
                let dy = c.dy[g0][i] * w0 + c.dy[gx][i] * tx + c.dy[gy][i] * ty;
                out_dx[i] = dx;
                out_dy[i] = dy;
                if !non_zero && (dx.abs() > 1e-5 || dy.abs() > 1e-5) {
                    non_zero = true;
                }
            }
            return non_zero;
        }
    }

    let corners = 1usize << m;
    let mut non_zero = false;
    for i in 0..c.n {
        let mut sx = 0.0f32;
        let mut sy = 0.0f32;
        for mask in 0..corners {
            let mut w = 1.0f32;
            for a in 0..m {
                let is_far = ((mask >> a) & 1) != 0;
                idx[a] = if is_far { far[a] } else { near[a] };
                w *= if is_far { t_far[a] } else { 1.0 - t_far[a] };
            }
            let f = keyform_index(&c.sizes, &idx[..m]);
            sx += c.dx[f][i] * w;
            sy += c.dy[f][i] * w;
        }
        out_dx[i] = sx;
        out_dy[i] = sy;
        if !non_zero && (sx.abs() > 1e-5 || sy.abs() > 1e-5) {
            non_zero = true;
        }
    }
    non_zero
}

/// Evaluates rotation deformer `(angle_deg, scale)`.
pub fn eval_keyforms_rotation(c: &CompiledKeyforms, params: &Live2DParams) -> [f32; 2] {
    let m = c.axes.len().min(3);
    if m == 0 {
        return [0.0, 1.0];
    }
    if c.extended {
        let mut lo = [0usize; 3];
        let mut cnt = [1usize; 3];
        let mut weights = [[0.0f32; 4]; 3];
        locate_extended(c, params, &mut lo[..m], &mut cnt[..m], &mut weights[..m]);
        let combos: usize = cnt[..m].iter().product();
        let mut idx = [0usize; 3];
        let mut va = 0.0f32;
        let mut vs = 0.0f32;
        for q in 0..combos {
            let mut r = q;
            let mut w = 1.0f32;
            for a in 0..m {
                let j = r % cnt[a];
                r /= cnt[a];
                idx[a] = lo[a] + j;
                w *= weights[a][j];
            }
            let f = keyform_index(&c.sizes, &idx[..m]);
            va += w * c.angle[f];
            vs += w * c.scale_m1[f];
        }
        return [va, 1.0 + vs];
    }

    let mut near = [0usize; 3];
    let mut far = [0usize; 3];
    let mut t_far = [0.0f32; 3];
    locate_linear(c, params, &mut near[..m], &mut far[..m], &mut t_far[..m]);
    let mut idx = [0usize; 3];
    let corners = 1usize << m;
    let mut va = 0.0f32;
    let mut vs = 0.0f32;
    for mask in 0..corners {
        let mut w = 1.0f32;
        for a in 0..m {
            let is_far = ((mask >> a) & 1) != 0;
            idx[a] = if is_far { far[a] } else { near[a] };
            w *= if is_far { t_far[a] } else { 1.0 - t_far[a] };
        }
        let f = keyform_index(&c.sizes, &idx[..m]);
        va += w * c.angle[f];
        vs += w * c.scale_m1[f];
    }
    [va, 1.0 + vs]
}

/// Live evaluated deformer lattice or rigid rotation transform.
#[derive(Debug, Clone)]
pub struct DeformerState {
    pub(crate) head_angles_only: bool,
    pub is_rotation: bool,
    pub parent: Option<usize>,
    pub cols: usize,
    pub rows: usize,
    pub(crate) source_grid: [usize; 2],
    pub(crate) resampled: bool,
    pub bx: f32,
    pub by: f32,
    pub bw: f32,
    pub bh: f32,
    pub final_x: Vec<f32>,
    pub final_y: Vec<f32>,
    pub ox0: f32,
    pub oy0: f32,
    pub ox: f32,
    pub oy: f32,
    pub m00: f32,
    pub m01: f32,
    pub m10: f32,
    pub m11: f32,
}

impl DeformerState {
    pub fn from_deformer(def: &Head9AxisDeformer, parent: Option<usize>) -> Self {
        let cols = if def.is_rotation {
            1
        } else {
            def.lattice.map_or(3, |l| l[0])
        };
        let rows = if def.is_rotation {
            1
        } else {
            def.lattice.map_or(3, |l| l[1])
        };
        let n = if def.is_rotation {
            0
        } else {
            (cols + 1) * (rows + 1)
        };
        let origin = def.origin.unwrap_or([
            def.bounds.x + def.bounds.w * 0.5,
            def.bounds.y + def.bounds.h * 0.5,
        ]);
        Self {
            head_angles_only: !def.keyforms.axes.is_empty() && def.keyforms.axes.iter().all(|axis| {
                matches!(axis.as_str(), "ParamAngleX" | "ParamAngleY" | "ParamAngleZ")
            }),
            is_rotation: def.is_rotation,
            parent,
            cols,
            rows,
            source_grid: [cols, rows],
            resampled: false,
            bx: def.bounds.x,
            by: def.bounds.y,
            bw: def.bounds.w.max(1e-6),
            bh: def.bounds.h.max(1e-6),
            final_x: vec![0.0; n],
            final_y: vec![0.0; n],
            ox0: origin[0],
            oy0: origin[1],
            ox: origin[0],
            oy: origin[1],
            m00: 1.0,
            m01: 0.0,
            m10: 0.0,
            m11: 1.0,
        }
    }
}

/// Updates `states[index]` from live deltas and its already-updated parent.
pub fn update_deformer_state(
    states: &mut [DeformerState],
    index: usize,
    live_dx: &[f32],
    live_dy: &[f32],
    angle_deg: f32,
    scale: f32,
) {
    let parent = states[index].parent;
    if states[index].is_rotation {
        let mut ox = states[index].ox0 + live_dx.first().copied().unwrap_or(0.0);
        let mut oy = states[index].oy0 + live_dy.first().copied().unwrap_or(0.0);
        let mut parent_angle = 0.0f32;
        if let Some(p) = parent {
            let [px, py] = map_deformer_point(states, p, ox, oy);
            let [qx, qy] = map_deformer_point(states, p, ox + 10.0, oy);
            parent_angle = (qy - py).atan2(qx - px);
            ox = px;
            oy = py;
        }
        let a = angle_deg.to_radians() + parent_angle;
        let (s, c) = a.sin_cos();
        let st = &mut states[index];
        st.ox = ox;
        st.oy = oy;
        st.m00 = c * scale;
        st.m01 = -s * scale;
        st.m10 = s * scale;
        st.m11 = c * scale;
        return;
    }

    let cols = states[index].cols;
    let rows = states[index].rows;
    let bx = states[index].bx;
    let by = states[index].by;
    let bw = states[index].bw;
    let bh = states[index].bh;
    let n = (cols + 1) * (rows + 1);
    let mut fx = vec![0.0f32; n];
    let mut fy = vec![0.0f32; n];

    let mut k = 0usize;
    for j in 0..=rows {
        let y_base = by + bh * (j as f32 / rows as f32);
        for i in 0..=cols {
            let mut x = bx + bw * (i as f32 / cols as f32) + live_dx.get(k).copied().unwrap_or(0.0);
            let mut y = y_base + live_dy.get(k).copied().unwrap_or(0.0);
            if let Some(p) = parent {
                let mapped = map_deformer_point(states, p, x, y);
                x = mapped[0];
                y = mapped[1];
            }
            fx[k] = x;
            fy[k] = y;
            k += 1;
        }
    }
    states[index].final_x = fx;
    states[index].final_y = fy;
}

/// Maps a rest-space canvas point `(x, y)` through deformer `index`.
#[inline]
pub fn map_deformer_point(states: &[DeformerState], index: usize, x: f32, y: f32) -> [f32; 2] {
    let st = &states[index];
    if st.is_rotation {
        let dx = x - st.ox0;
        let dy = y - st.oy0;
        return [
            st.ox + st.m00 * dx + st.m01 * dy,
            st.oy + st.m10 * dx + st.m11 * dy,
        ];
    }
    let cols = st.cols;
    let rows = st.rows;
    let fu = ((x - st.bx) / st.bw) * cols as f32;
    let fv = ((y - st.by) / st.bh) * rows as f32;
    let i = (fu.floor() as isize).clamp(0, (cols - 1) as isize) as usize;
    let j = (fv.floor() as isize).clamp(0, (rows - 1) as isize) as usize;
    let tu = fu - i as f32;
    let tv = fv - j as f32;
    let stride = cols + 1;
    let k00 = j * stride + i;
    let k10 = k00 + 1;
    let k01 = k00 + stride;
    let k11 = k01 + 1;
    let w00 = (1.0 - tu) * (1.0 - tv);
    let w10 = tu * (1.0 - tv);
    let w01 = (1.0 - tu) * tv;
    let w11 = tu * tv;
    [
        st.final_x[k00] * w00
            + st.final_x[k10] * w10
            + st.final_x[k01] * w01
            + st.final_x[k11] * w11,
        st.final_y[k00] * w00
            + st.final_y[k10] * w10
            + st.final_y[k01] * w01
            + st.final_y[k11] * w11,
    ]
}

/// Evaluates elliptical soft brush weights and optional raw offsets into `out` (`[dx0, dy0, ...]`).
pub fn add_vertex_shape_into(shape: &VertexShape, rest: &[f32], out: &mut [f32]) {
    for b in &shape.brushes {
        if b.r[0] <= 0.0 || b.r[1] <= 0.0 {
            continue;
        }
        let inv_rx = 1.0 / b.r[0];
        let inv_ry = 1.0 / b.r[1];
        for i in (0..rest.len()).step_by(2) {
            let dx = (rest[i] - b.at[0]) * inv_rx;
            let dy = (rest[i + 1] - b.at[1]) * inv_ry;
            let q = dx * dx + dy * dy;
            if q < 1.0 {
                let f = 1.0 - q;
                let w = f * f;
                out[i] += w * b.move_xy[0];
                out[i + 1] += w * b.move_xy[1];
            }
        }
    }
    if let Some(o) = &shape.offsets {
        for k in 0..o.idx.len() {
            let vi = o.idx[k] * 2;
            if vi + 1 < out.len() {
                out[vi] += o.dx[k];
                out[vi + 1] += o.dy[k];
            }
        }
    }
}

/// Piecewise-linear segment `(k0, k1, t)` for blend key evaluation.
#[inline]
pub fn blend_segment(keys: &[f32], v: f32) -> (usize, usize, f32) {
    let n = keys.len();
    if n <= 1 || !v.is_finite() || v <= keys[0] {
        return (0, 0, 0.0);
    }
    if v >= keys[n - 1] {
        return (n - 1, n - 1, 0.0);
    }
    let mut k = 0usize;
    while k < n - 2 && v > keys[k + 1] {
        k += 1;
    }
    let t = (v - keys[k]) / (keys[k + 1] - keys[k]).max(1e-6);
    (k, k + 1, t)
}

#[inline]
pub fn eval_blend_scalar(keys: &[f32], values: &[f32], v: f32) -> f32 {
    if keys.is_empty() || values.is_empty() {
        return 0.0;
    }
    let (k0, k1, t) = blend_segment(keys, v);
    let a = values.get(k0).copied().unwrap_or(0.0);
    let b = values.get(k1).copied().unwrap_or(a);
    a + (b - a) * t
}
