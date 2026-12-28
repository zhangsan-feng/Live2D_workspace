//! Keyform mirroring, self-mirroring, and Bezier control-net expansion for `rig.json` parsing.

use avatar_core::live2d::{
    manifest::{KeyformPose, RigKeyforms, VertexBrush},
    params::param_default,
};

/// Returns true if the parameter's value flips sign under a horizontal mirror.
pub fn is_mirror_negate(param: &str) -> bool {
    matches!(
        param,
        "ParamAngleX"
            | "ParamAngleZ"
            | "ParamBodyAngleX"
            | "ParamBodyAngleZ"
            | "ParamBodyPosX"
            | "ParamEyeBallX"
            | "ParamMouthX"
            | "ParamHairFront"
            | "ParamHairSide1"
            | "ParamHairSide2"
            | "ParamHairBack1"
            | "ParamHairBack2"
            | "ParamHairBackOut1"
            | "ParamHairBackOut2"
            | "ParamAhoge"
            | "ParamSkirtSway"
            | "ParamSkirtSway2"
            | "ParamRibbonSway"
            | "ParamHeadRibbon1"
            | "ParamHeadRibbon2"
            | "ParamHeadPendant"
            | "ParamTailSway"
            | "ParamBustX"
            | "ParamEyeJellyX"
    )
}

/// Maps `Param(Eye|Brow|Arm)(L|R)...` to its opposite side twin.
pub fn mirror_param(id: &str) -> String {
    for prefix in ["ParamEye", "ParamBrow", "ParamArm"] {
        if let Some(rest) = id.strip_prefix(prefix) {
            if let Some(tail) = rest.strip_prefix('L') {
                return format!("{prefix}R{tail}");
            }
            if let Some(tail) = rest.strip_prefix('R') {
                return format!("{prefix}L{tail}");
            }
        }
    }
    id.to_owned()
}

/// Maps `_L` <-> `_R` tokens in an id if the twin exists in `exists`.
pub fn side_twin<F: Fn(&str) -> bool>(id: &str, exists: F) -> String {
    let bytes = id.as_bytes();
    let mut out = String::with_capacity(id.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'_' && i + 1 < bytes.len() {
            let side = bytes[i + 1];
            let at_boundary = i + 2 == bytes.len() || bytes[i + 2] == b'_';
            if (side == b'L' || side == b'R') && at_boundary {
                out.push('_');
                out.push(if side == b'L' { 'R' } else { 'L' });
                i += 2;
                continue;
            }
        }
        out.push(bytes[i] as char);
        i += 1;
    }
    if out != id && exists(&out) {
        out
    } else {
        id.to_owned()
    }
}

pub fn keyform_count(keys: &[Vec<f32>]) -> usize {
    keys.iter().map(|k| k.len()).product::<usize>().max(1)
}

pub fn keyform_index(sizes: &[usize], idx: &[usize]) -> usize {
    let mut acc = 0usize;
    for a in (0..sizes.len()).rev() {
        acc = acc * sizes[a] + idx[a];
    }
    acc
}

pub fn decode_index(sizes: &[usize], mut index: usize) -> Vec<usize> {
    let mut out = Vec::with_capacity(sizes.len());
    for &n in sizes {
        out.push(index % n);
        index /= n;
    }
    out
}

/// Mirrors one keyform pose horizontally on a `(cols x rows)` lattice (or rotation deformer).
pub fn mirror_pose(pose: &KeyformPose, cols: usize, rows: usize, rotation: bool) -> KeyformPose {
    if rotation {
        let dx0 = pose.dx.first().copied().unwrap_or(0.0);
        let dy0 = pose.dy.first().copied().unwrap_or(0.0);
        return KeyformPose {
            dx: vec![if dx0 == 0.0 { 0.0 } else { -dx0 }],
            dy: vec![dy0],
            angle: pose.angle.map(|a| if a == 0.0 { 0.0 } else { -a }),
            scale: pose.scale,
        };
    }
    let len = pose.dx.len();
    let mut dx = vec![0.0f32; len];
    let mut dy = vec![0.0f32; len];
    let stride = cols + 1;
    for r in 0..=rows {
        for c in 0..=cols {
            let src = r * stride + (cols - c);
            let dst = r * stride + c;
            if src < len && dst < len {
                dx[dst] = if pose.dx[src] == 0.0 { 0.0 } else { -pose.dx[src] };
                dy[dst] = pose.dy[src];
            }
        }
    }
    KeyformPose {
        dx,
        dy,
        angle: None,
        scale: None,
    }
}

/// Builds the mirrored keyform grid for a deformer defined via `mirrorOf`.
pub fn mirror_keyforms(
    kf: &RigKeyforms,
    cols: usize,
    rows: usize,
    rotation: bool,
) -> RigKeyforms {
    let axes: Vec<String> = kf.axes.iter().map(|a| mirror_param(a)).collect();
    let negate: Vec<bool> = kf.axes.iter().map(|a| is_mirror_negate(a)).collect();
    let keys: Vec<Vec<f32>> = kf
        .keys
        .iter()
        .enumerate()
        .map(|(a, k)| {
            if negate[a] {
                let mut v: Vec<f32> = k.iter().map(|&x| if x == 0.0 { 0.0 } else { -x }).collect();
                v.sort_by(|p, q| p.total_cmp(q));
                v
            } else {
                k.clone()
            }
        })
        .collect();
    let sizes: Vec<usize> = keys.iter().map(|k| k.len()).collect();
    let src_sizes: Vec<usize> = kf.keys.iter().map(|k| k.len()).collect();
    let total = keyform_count(&keys);
    let mut forms = Vec::with_capacity(total);
    for i in 0..total {
        let dec = decode_index(&sizes, i);
        let src_idx: Vec<usize> = dec
            .iter()
            .enumerate()
            .map(|(a, &j)| if negate[a] { src_sizes[a] - 1 - j } else { j })
            .collect();
        let src = kf.forms.get(keyform_index(&src_sizes, &src_idx)).and_then(|f| f.as_ref());
        forms.push(src.map(|p| mirror_pose(p, cols, rows, rotation)));
    }
    let defaults = axes.iter().map(|a| param_default(a)).collect();
    RigKeyforms {
        axes,
        keys,
        defaults,
        forms,
        interpolation: kf.interpolation,
    }
}

/// Fills omitted symmetric forms (`mirror: true`) from their opposite-side counterparts.
pub fn fill_self_mirror(kf: &mut RigKeyforms, cols: usize, rows: usize, rotation: bool) {
    let sizes: Vec<usize> = kf.keys.iter().map(|k| k.len()).collect();
    let orig = kf.forms.clone();
    for (i, slot) in kf.forms.iter_mut().enumerate() {
        if slot.is_some() {
            continue;
        }
        let dec = decode_index(&sizes, i);
        let mut mirror_idx = Vec::with_capacity(dec.len());
        let mut valid = true;
        for (a, &j) in dec.iter().enumerate() {
            if is_mirror_negate(&kf.axes[a]) {
                let target = -kf.keys[a][j];
                if let Some(pos) = kf.keys[a].iter().position(|&v| (v - target).abs() < 1e-4) {
                    mirror_idx.push(pos);
                } else {
                    valid = false;
                    break;
                }
            } else {
                mirror_idx.push(j);
            }
        }
        if !valid {
            continue;
        }
        let src_i = keyform_index(&sizes, &mirror_idx);
        if src_i != i {
            if let Some(src_pose) = orig.get(src_i).and_then(|f| f.as_ref()) {
                *slot = Some(mirror_pose(src_pose, cols, rows, rotation));
            }
        }
    }
}

fn binomial(n: usize, k: usize) -> f64 {
    let mut r = 1.0f64;
    for i in 1..=k {
        r = r * (n - k + i) as f64 / i as f64;
    }
    r
}

fn bernstein(n: usize, i: usize, t: f64) -> f64 {
    binomial(n, i) * t.powi(i as i32) * (1.0 - t).powi((n - i) as i32)
}

/// Expands a `(cu x cv)` Bezier control-net pose onto a `(cols x rows)` evaluation lattice.
pub fn expand_control_pose(
    pose: &KeyformPose,
    detail: Option<(&[usize], &[f32], &[f32])>,
    cols: usize,
    rows: usize,
    cu: usize,
    cv: usize,
) -> KeyformPose {
    let n = (cols + 1) * (rows + 1);
    let k = (cu + 1) * (cv + 1);
    let mut dx = vec![0.0f32; n];
    let mut dy = vec![0.0f32; n];
    for r in 0..=rows {
        let tv = r as f64 / rows as f64;
        let bv: Vec<f64> = (0..=cv).map(|j| bernstein(cv, j, tv)).collect();
        for c in 0..=cols {
            let tu = c as f64 / cols as f64;
            let bu: Vec<f64> = (0..=cu).map(|i| bernstein(cu, i, tu)).collect();
            let p = r * (cols + 1) + c;
            let mut sx = 0.0f64;
            let mut sy = 0.0f64;
            for j in 0..=cv {
                for i in 0..=cu {
                    let q = j * (cu + 1) + i;
                    if q < k && q < pose.dx.len() && q < pose.dy.len() {
                        let w = bu[i] * bv[j];
                        sx += w * pose.dx[q] as f64;
                        sy += w * pose.dy[q] as f64;
                    }
                }
            }
            dx[p] = sx as f32;
            dy[p] = sy as f32;
        }
    }
    if let Some((idx, ddx, ddy)) = detail {
        for ((&p, &ox), &oy) in idx.iter().zip(ddx.iter()).zip(ddy.iter()) {
            if p < n {
                dx[p] += ox;
                dy[p] += oy;
            }
        }
    }
    KeyformPose {
        dx,
        dy,
        angle: pose.angle,
        scale: pose.scale,
    }
}

/// Mirrors brush centers and displacement vectors across vertical axis `x = axis_x`.
pub fn mirror_brushes(brushes: &[VertexBrush], axis_x: f32) -> Vec<VertexBrush> {
    brushes
        .iter()
        .map(|b| VertexBrush {
            at: [2.0 * axis_x - b.at[0], b.at[1]],
            r: b.r,
            move_xy: [-b.move_xy[0], b.move_xy[1]],
        })
        .collect()
}
