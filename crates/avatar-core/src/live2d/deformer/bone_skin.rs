//! Additive linear-blend skinning in the already-deformed layer coordinate frame.
use super::Live2DVertex;
use crate::live2d::bones::{BoneBinding, MAX_BONES};

fn rotate(v: [f32; 2], angle: f32) -> [f32; 2] {
    let (s, c) = angle.sin_cos();
    [c * v[0] - s * v[1], s * v[0] + c * v[1]]
}
fn sub(a: [f32; 2], b: [f32; 2]) -> [f32; 2] {
    [a[0] - b[0], a[1] - b[1]]
}
fn add(a: [f32; 2], b: [f32; 2]) -> [f32; 2] {
    [a[0] + b[0], a[1] + b[1]]
}

/// Map a UV joint into the existing FFD pose, interpolating nearby vertex displacement.
fn anchor(uv: [f32; 2], rest: &[f32], verts: &[Live2DVertex], bounds: [f32; 4]) -> [f32; 2] {
    let mut nearest = [(f32::INFINITY, 0); 4];
    for (i, v) in verts.iter().enumerate() {
        let d = sub(uv, v.uv);
        let d = d[0] * d[0] + d[1] * d[1];
        if d < 1e-10 {
            return v.position;
        }
        if let Some(k) = nearest.iter().position(|p| d < p.0) {
            for j in (k + 1..4).rev() {
                nearest[j] = nearest[j - 1];
            }
            nearest[k] = (d, i);
        }
    }
    let mut delta = [0.0; 2];
    let mut sum = 0.0;
    for (d, i) in nearest.into_iter().filter(|p| p.0.is_finite()) {
        let w = 1.0 / d;
        let v = sub(verts[i].position, [rest[i * 2], rest[i * 2 + 1]]);
        delta[0] += v[0] * w;
        delta[1] += v[1] * w;
        sum += w;
    }
    [
        bounds[0] + uv[0] * bounds[2] + delta[0] / sum.max(1e-6),
        bounds[1] + uv[1] * bounds[3] + delta[1] / sum.max(1e-6),
    ]
}

pub(super) fn skin(
    b: &BoneBinding,
    angles: &[f32; MAX_BONES],
    rest: &[f32],
    verts: &mut [Live2DVertex],
    bounds: [f32; 4],
) {
    if !b.enabled || verts.is_empty() || angles.iter().all(|v| v.abs() < 1e-7) {
        return;
    }
    let n = b.bone_count();
    let mut anchors = [[0.0; 2]; MAX_BONES + 1];
    let mut posed = anchors;
    for (i, uv) in b.joints.iter().enumerate() {
        anchors[i] = anchor(*uv, rest, verts, bounds);
    }
    posed[0] = anchors[0];
    for i in 0..n {
        posed[i + 1] = add(posed[i], rotate(sub(anchors[i + 1], anchors[i]), angles[i]));
    }
    for v in verts {
        let base = v.position;
        let w = b.weights_at(v.uv);
        for i in 0..n {
            if w[i] <= 0.0 {
                continue;
            }
            let moved = add(posed[i], rotate(sub(base, anchors[i]), angles[i]));
            v.position[0] += (moved[0] - base[0]) * w[i];
            v.position[1] += (moved[1] - base[1]) * w[i];
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::live2d::bones::WEIGHT_POINTS;
    #[test]
    fn skin_preserves_pinned_root_and_uses_deformed_anchor() {
        let mut weights = vec![[0.0; MAX_BONES]; WEIGHT_POINTS];
        for w in &mut weights[5..] {
            w[0] = 1.0;
        }
        let b = BoneBinding {
            joints: vec![[0.5, 0.0], [0.5, 1.0]],
            rotations: [0.0; MAX_BONES],
            weights,
            enabled: true,
            dynamic: true,
            stiffness: 26.0,
            damping: 4.8,
            wind: 0.45,
            gravity: 9.8,
            limit: 0.85,
        };
        let mut verts = [
            Live2DVertex {
                position: [15.0, 20.0],
                uv: [0.5, 0.0],
            },
            Live2DVertex {
                position: [15.0, 30.0],
                uv: [0.5, 1.0],
            },
        ];
        let mut pose = [0.0; MAX_BONES];
        pose[0] = std::f32::consts::FRAC_PI_2;
        skin(
            &b,
            &pose,
            &[5.0, 0.0, 5.0, 10.0],
            &mut verts,
            [0.0, 0.0, 10.0, 10.0],
        );
        assert_eq!(verts[0].position, [15.0, 20.0]);
        assert!((verts[1].position[0] - 5.0).abs() < 1e-4);
        assert!((verts[1].position[1] - 20.0).abs() < 1e-4);
        assert_eq!(verts[1].uv, [0.5, 1.0]);
    }
}
