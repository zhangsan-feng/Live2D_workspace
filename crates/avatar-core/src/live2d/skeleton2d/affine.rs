//! Full 2D affine bone basis composition and inheritance modes ported from `zipzi-eval`.
//! Supports `Normal`, `OnlyTranslation`, `NoRotationOrReflection`, `NoScale`, and
//! `NoScaleOrReflection`, plus per-bone shear and exact local recovery after world-space constraints.
use super::core::{BoneTransform, Point, add, dot, length, mul, rotate, sub};
use serde::{Deserialize, Serialize};

/// How a child bone composes its local axes with its parent transform (matches Spine / `zipzi-eval`).
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BoneInherit {
    #[default]
    Normal,
    OnlyTranslation,
    NoRotationOrReflection,
    NoScale,
    NoScaleOrReflection,
}

#[inline]
pub fn cross2(a: Point, b: Point) -> f32 {
    a[0] * b[1] - a[1] * b[0]
}

#[inline]
pub fn wrap_rad(a: f32) -> f32 {
    let mut r = a % std::f32::consts::TAU;
    if r > std::f32::consts::PI {
        r -= std::f32::consts::TAU;
    } else if r < -std::f32::consts::PI {
        r += std::f32::consts::TAU;
    }
    r
}

/// Returns the bone's 2x2 world linear basis `[x_axis, y_axis]` (columns in canvas space,
/// acting on bind-space canvas displacements around `rest_head`).
pub fn world_basis(pose: BoneTransform) -> [Point; 2] {
    if let Some(linear) = pose.linear {
        return linear;
    }
    [
        pose.transform_vector([1.0, 0.0]),
        pose.transform_vector([0.0, 1.0]),
    ]
}

/// Composes the 2x2 linear transform mapping bind-canvas displacements to posed canvas
/// displacements, respecting `BoneInherit`, bone-local `[along, across]` scale, `[shear_x, shear_y]`,
/// and `local_angle`.
pub fn compose_generic_basis(
    rest_axis: Point,
    local_angle: f32,
    scale: Point,
    shear: Point,
    inherit: BoneInherit,
    parent: Option<BoneTransform>,
) -> [Point; 2] {
    let normal = [-rest_axis[1], rest_axis[0]];
    let parent_basis = parent.and_then(|p| {
        let [px, py] = world_basis(p);
        let det = cross2(px, py);
        match inherit {
            BoneInherit::OnlyTranslation => None,
            BoneInherit::Normal => Some([px, py]),
            BoneInherit::NoRotationOrReflection => {
                let len_sq = dot(px, px);
                if len_sq > 1e-10 {
                    let sx = len_sq.sqrt();
                    let sy = det.abs() / sx;
                    Some([[sx, 0.0], [0.0, sy]])
                } else {
                    Some([[0.0, 0.0], [-py[0], py[1]]])
                }
            }
            BoneInherit::NoScale | BoneInherit::NoScaleOrReflection => {
                // Keep parent's orientation along this bone's rest axis, stripping parent scale.
                let dir = add(mul(px, rest_axis[0]), mul(py, rest_axis[1]));
                let l = length(dir);
                let ux = if l > 1e-6 {
                    mul(dir, 1.0 / l)
                } else {
                    rest_axis
                };
                let sign = if inherit == BoneInherit::NoScale && det < 0.0 {
                    -1.0
                } else {
                    1.0
                };
                let uy = [-ux[1] * sign, ux[0] * sign];
                // Convert back to a canvas-space map taking `rest_axis -> ux` and `normal -> uy`.
                let map = |v: Point| {
                    let a = dot(v, rest_axis);
                    let b = dot(v, normal);
                    add(mul(ux, a), mul(uy, b))
                };
                Some([map([1.0, 0.0]), map([0.0, 1.0])])
            }
        }
    });

    let x_dir = mul(rotate(rest_axis, local_angle + shear[0]), scale[0]);
    let y_dir = mul(rotate(normal, local_angle + shear[1]), scale[1]);

    let apply_local = |v: Point| {
        let along = dot(v, rest_axis);
        let across = dot(v, normal);
        let mapped = add(mul(x_dir, along), mul(y_dir, across));
        match parent_basis {
            Some([px, py]) => add(mul(px, mapped[0]), mul(py, mapped[1])),
            None => mapped,
        }
    };
    [apply_local([1.0, 0.0]), apply_local([0.0, 1.0])]
}

/// Recovers `(local_angle, local_translation, local_scale, local_shear)` from a modified
/// world-space `BoneTransform` relative to its parent, matching `zipzi-eval`'s `recover_local`.
pub fn recover_local_channels(
    bone_head: Point,
    rest_axis: Point,
    inherit: BoneInherit,
    world: BoneTransform,
    parent: Option<BoneTransform>,
) -> (f32, Point, Point, Point) {
    let normal = [-rest_axis[1], rest_axis[0]];
    let local_tr = sub(
        parent.map_or(world.head, |p| p.inverse_point(world.head)),
        bone_head,
    );
    let [wx, wy] = world_basis(world);
    let world_along = add(mul(wx, rest_axis[0]), mul(wy, rest_axis[1]));
    let world_across = add(mul(wx, normal[0]), mul(wy, normal[1]));

    let parent_basis = parent.and_then(|p| {
        let [px, py] = world_basis(p);
        let det = cross2(px, py);
        match inherit {
            BoneInherit::OnlyTranslation => None,
            BoneInherit::Normal => Some([px, py]),
            BoneInherit::NoRotationOrReflection => {
                let len_sq = dot(px, px);
                if len_sq > 1e-10 {
                    let sx = len_sq.sqrt();
                    let sy = det.abs() / sx;
                    Some([[sx, 0.0], [0.0, sy]])
                } else {
                    None
                }
            }
            BoneInherit::NoScale | BoneInherit::NoScaleOrReflection => {
                let dir = add(mul(px, rest_axis[0]), mul(py, rest_axis[1]));
                let l = length(dir);
                let ux = if l > 1e-6 {
                    mul(dir, 1.0 / l)
                } else {
                    rest_axis
                };
                let sign = if inherit == BoneInherit::NoScale && det < 0.0 {
                    -1.0
                } else {
                    1.0
                };
                let uy = [-ux[1] * sign, ux[0] * sign];
                let map = |v: Point| add(mul(ux, dot(v, rest_axis)), mul(uy, dot(v, normal)));
                Some([map([1.0, 0.0]), map([0.0, 1.0])])
            }
        }
    });

    let inv_parent = |v: Point| match parent_basis {
        Some([px, py]) => {
            let det = cross2(px, py);
            if det.abs() < 1e-10 {
                [0.0, 0.0]
            } else {
                [cross2(v, py) / det, cross2(px, v) / det]
            }
        }
        None => v,
    };

    let lx = inv_parent(world_along);
    let ly = inv_parent(world_across);
    let angle_of = |v: Point| v[1].atan2(v[0]);
    let rest_ang = angle_of(rest_axis);
    let local_rot = wrap_rad(angle_of(lx) - rest_ang);
    let reflected = cross2(lx, ly) < 0.0;
    let scale_x = length(lx).clamp(0.05, 4.0);
    let scale_y = (if reflected { -length(ly) } else { length(ly) }).clamp(-4.0, 4.0);
    let expected_y_ang = rest_ang + local_rot + if reflected {
        -std::f32::consts::FRAC_PI_2
    } else {
        std::f32::consts::FRAC_PI_2
    };
    let shear_y = wrap_rad(angle_of(ly) - expected_y_ang);
    (local_rot, local_tr, [scale_x, scale_y], [0.0, shear_y])
}
