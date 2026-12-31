//! Cubic Bezier path constraint ported from `zipzi-eval/src/constraints/path.rs`.
//! Samples paths by arc length in canvas space so bone chains flow seamlessly along curves.
use super::LocalPose;
use avatar_core::live2d::skeleton2d::*;

type V = [f64; 2];

#[inline]
fn len64(v: V) -> f64 {
    v[0].hypot(v[1])
}

#[inline]
fn sub64(a: V, b: V) -> V {
    [a[0] - b[0], a[1] - b[1]]
}

#[inline]
fn angle_rad64(v: V) -> f64 {
    v[1].atan2(v[0])
}

#[derive(Clone, Debug)]
struct Cubic([V; 4]);

impl Cubic {
    fn at(&self, t: f64) -> (V, f64) {
        let lerp = |a: V, b: V| [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t];
        let [a, b, c, d] = self.0;
        let left = lerp(lerp(a, b), lerp(b, c));
        let right = lerp(lerp(b, c), lerp(c, d));
        (lerp(left, right), angle_rad64(sub64(right, left)))
    }

    fn distances<const N: usize>(&self) -> [f64; N] {
        let mut total = 0.0;
        let mut prev = self.0[0];
        std::array::from_fn(|i| {
            let p = self.at((i + 1) as f64 / N as f64).0;
            total += len64(sub64(p, prev));
            prev = p;
            total
        })
    }
}

fn interval(distance: f64, ends: &[f64]) -> (usize, f64) {
    let i = ends.partition_point(|&v| v < distance).min(ends.len() - 1);
    let start = if i == 0 { 0.0 } else { ends[i - 1] };
    let width = ends[i] - start;
    (
        i,
        if width > 0.0 {
            (distance - start) / width
        } else {
            0.0
        },
    )
}

struct EvaluatedPath {
    curves: Vec<Cubic>,
    ends: Vec<f64>,
    closed: bool,
    speed: bool,
}

impl EvaluatedPath {
    fn new(points: &[V], closed: bool, speed: bool) -> Option<Self> {
        let count = (points.len() / 3).saturating_sub(usize::from(!closed));
        if count == 0 || points.len() % 3 != 0 {
            return None;
        }
        let curves: Vec<Cubic> = (0..count)
            .map(|i| {
                Cubic(std::array::from_fn(|k| {
                    points[(3 * i + 1 + k) % points.len()]
                }))
            })
            .collect();
        let mut total = 0.0;
        let ends: Vec<f64> = curves
            .iter()
            .map(|c| {
                total += c.distances::<4>()[3];
                total
            })
            .collect();
        if total < 1e-9 {
            return None;
        }
        Some(Self {
            curves,
            ends,
            closed,
            speed,
        })
    }

    fn length(&self) -> f64 {
        *self.ends.last().unwrap()
    }

    fn sample_cached(&self, mut d: f64, cache: &mut Option<(usize, [f64; 10])>) -> (V, f64) {
        let total = self.length();
        if self.closed {
            d = d.rem_euclid(total);
        }
        if d < 0.0 || d > total {
            let (p, r) = if d < 0.0 {
                self.curves[0].at(0.0)
            } else {
                self.curves[self.curves.len() - 1].at(1.0)
            };
            let ext = if d < 0.0 { d } else { d - total };
            let (s, c) = r.sin_cos();
            return ([p[0] + c * ext, p[1] + s * ext], r);
        }
        let (i, mut t) = interval(d, &self.ends);
        let c = &self.curves[i];
        if self.speed {
            let fine = match cache {
                Some((idx, fine)) if *idx == i => fine,
                _ => &mut cache.insert((i, c.distances::<10>())).1,
            };
            let (j, f) = interval(t * fine[9], fine);
            t = (j as f64 + f) / 10.0;
        }
        c.at(t)
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn apply_path(
    local: &mut LocalPose,
    rig: &SkeletonRig,
    pose: &mut SkeletonPose,
    bones: &[usize],
    anchor_bone: Option<usize>,
    points: &[Point],
    closed: bool,
    constant_speed: bool,
    position_percent: bool,
    position: f32,
    spacing_mode: PathSpacing,
    spacing: f32,
    rotation_mode: PathRotation,
    offset_deg: f32,
    mix_rotate: f32,
    mix_x: f32,
    mix_y: f32,
    constraint_mix: f32,
) {
    let mr = f64::from((mix_rotate * constraint_mix).clamp(0.0, 1.0));
    let mx = f64::from((mix_x * constraint_mix).clamp(0.0, 1.0));
    let my = f64::from((mix_y * constraint_mix).clamp(0.0, 1.0));
    if mr <= 1e-6 && mx <= 1e-6 && my <= 1e-6 {
        return;
    }

    let world_pts: Vec<V> = points
        .iter()
        .map(|&p| {
            let wp = match anchor_bone {
                Some(anchor) => pose[anchor].transform(p),
                None => p,
            };
            [f64::from(wp[0]), f64::from(wp[1])]
        })
        .collect();

    let Some(path) = EvaluatedPath::new(&world_pts, closed, constant_speed) else {
        return;
    };
    let total = path.length();
    let mut cache = None;
    let mut d = f64::from(position) * if position_percent { total } else { 1.0 };
    let space = f64::from(spacing);
    let n = bones.len() + usize::from(rotation_mode != PathRotation::Tangent);

    let lengths: Vec<f64> = bones
        .iter()
        .map(|&b| f64::from(length(sub(pose[b].tail, pose[b].head))))
        .collect();
    let sum: f64 = lengths[..n.saturating_sub(1).min(lengths.len())].iter().sum();

    let mut samples = Vec::with_capacity(n);
    samples.push(path.sample_cached(d, &mut cache));
    for (i, &b) in bones.iter().take(n.saturating_sub(1)).enumerate() {
        let setup = f64::from(length(sub(rig.bones[b].tail, rig.bones[b].head)));
        d += match spacing_mode {
            PathSpacing::Percent => space * total,
            PathSpacing::Proportional => {
                if sum > 0.0 {
                    total * space * (if setup < 1e-5 { space } else { lengths[i] }) / sum
                } else {
                    0.0
                }
            }
            _ if setup < 1e-5 => space,
            PathSpacing::Length => (setup + space).max(0.0) * lengths[i] / setup,
            PathSpacing::Fixed => space * lengths[i] / setup,
        };
        samples.push(path.sample_cached(d, &mut cache));
    }

    let offset_rad = f64::from(offset_deg.to_radians());
    let mut pos = samples[0].0;

    for (i, &b) in bones.iter().enumerate() {
        let rest_vec = sub(rig.bones[b].tail, rig.bones[b].head);
        let rest_len = f64::from(length(rest_vec).max(1e-4));
        let rest_axis = pose[b].rest_axis;
        let normal = [-rest_axis[1], rest_axis[0]];
        let [bx, by] = world_basis(pose[b]);
        let mut wa = add(mul(bx, rest_axis[0]), mul(by, rest_axis[1]));
        let mut wc = add(mul(bx, normal[0]), mul(by, normal[1]));

        let mut origin = [f64::from(pose[b].head[0]), f64::from(pose[b].head[1])];
        origin[0] += (pos[0] - origin[0]) * mx;
        origin[1] += (pos[1] - origin[1]) * my;

        let next = samples.get(i + 1).copied().unwrap_or(samples[i]);
        let delta = sub64(next.0, pos);
        let dist = len64(delta);
        pos = next.0;

        if rotation_mode == PathRotation::ChainScale && lengths[i] > 1e-4 {
            let factor = (1.0 + mr * (dist / lengths[i] - 1.0)) as f32;
            wa = mul(wa, factor.clamp(0.25, 3.0));
        }
        if mr > 0.0 {
            let orient = if rotation_mode == PathRotation::Tangent {
                samples[i].1
            } else if dist < 1e-9 {
                next.1
            } else {
                angle_rad64(delta)
            };
            let cur_ang = f64::from(wa[1].atan2(wa[0]));
            let r = orient - cur_ang;
            if rotation_mode == PathRotation::Chain && offset_rad.abs() < 1e-7 {
                let turned = rotate(wa, r as f32);
                let tip = [f64::from(turned[0]) * rest_len, f64::from(turned[1]) * rest_len];
                pos[0] += (tip[0] - delta[0]) * mr;
                pos[1] += (tip[1] - delta[1]) * mr;
            }
            let rot = (wrap_rad((r + offset_rad) as f32) as f64 * mr) as f32;
            wa = rotate(wa, rot);
            wc = rotate(wc, rot);
        }

        let map_canvas = |v: Point| add(mul(wa, dot(v, rest_axis)), mul(wc, dot(v, normal)));
        let lin = [map_canvas([1.0, 0.0]), map_canvas([0.0, 1.0])];
        pose[b].head = [origin[0] as f32, origin[1] as f32];
        pose[b].linear = Some(lin);
        pose[b].tail = add(
            pose[b].head,
            add(mul(lin[0], rest_vec[0]), mul(lin[1], rest_vec[1])),
        );
        local.recover_bone(rig, pose, b);
        local.publish(rig, pose);
    }
}
