//! Port of `remlab-live2d-studio`'s smooth cubic-arc elbow bending (`ElbowBend`)
//! and cap/cuff-preserving non-uniform axial foreshortening (`ElbowSkin`).
//!
//! Operates on already-skinned arm vertices in live canvas coordinates so:
//! 1. Bending beyond the artwork's rest elbow angle is spread along two tangent
//!    cubic-curvature half-arcs meeting at the bisector, instead of a hard crease.
//! 2. Inner arm/sleeve fibers approaching the local center of curvature smoothly
//!    gather into a soft crease (exponential asymptote) instead of self-folding.
//! 3. Beyond the tangent points (`±d`), vertices are untouched — preserving exact
//!    shoulder-cap and wrist/cuff seams.
//! 4. Foreshortened arm segments keep their round elbow cap and distal cuff near
//!    1:1 proportion, absorbing compression smoothly into the middle shaft.
use super::{AnchorFrame, Live2DVertex};
use crate::live2d::{
    math::smoothstep01,
    skeleton2d::{
        BoneTransform, Point, SkeletonRig, add, angle_between, dot, length, mul, sub,
    },
};

/// Precomputed smooth cubic-arc bend parameters for one articulated arm elbow.
#[derive(Debug, Clone, Copy)]
pub(super) struct ElbowBendCurve {
    pub joint: Point,
    pub d: f32,
    pub upper_dir: Point,
    pub lower_dir: Point,
    pub lambda: f32,
    pub curl: f32,
    pub mid: Point,
    pub cap_radius: f32,
}

/// Non-uniform axial foreshortening profile for one projected arm segment
/// (preserving the round elbow cap and distal cuff while compressing the mid-shaft).
#[derive(Debug, Clone, Copy)]
pub(super) struct SegmentFoldProfile {
    pub joint: Point,
    pub axis: Point,
    pub rest_len: f32,
    pub live_len: f32,
    pub blend: f32,
    pub shaft: f32,
    pub tip: f32,
    pub cap_radius: f32,
    /// 2.5D trapezoidal perspective taper along `axis` (`> 0` widens toward `far` end).
    pub far_taper: f32,
}

/// Unit-speed Simpson integral of the cubic tangent angle `turn * (3t² - 2t³)`
/// over `[0, x]` (matching `elbow.js::bendIntegral`).
#[inline]
fn bend_integral(x: f32, turn: f32) -> Point {
    let mut sx = 0.0f32;
    let mut sy = 0.0f32;
    for i in 0..=12 {
        let t = x * (i as f32) / 12.0;
        let a = turn * t * t * (3.0 - 2.0 * t);
        let w = if i == 0 || i == 12 {
            1.0
        } else if i % 2 == 1 {
            4.0
        } else {
            2.0
        };
        let (s, c) = a.sin_cos();
        sx += w * c;
        sy += w * s;
    }
    [sx * x / 36.0, sy * x / 36.0]
}

/// High-accuracy half-arc tangent integral over `[0, 0.5]` (matching `elbow.js::half`).
fn half_arc(curl: f32) -> Point {
    let mut x = 0.0f32;
    let mut y = 0.0f32;
    for i in 0..32 {
        let t = (i as f32 + 0.5) / 64.0;
        let a = curl * t * t * (3.0 - 2.0 * t);
        let (s, c) = a.sin_cos();
        x += c;
        y += s;
    }
    [x / 64.0, y / 64.0]
}

/// Computes `ElbowBendCurve` for an articulated `(upper, lower)` arm pair in live
/// anchor coordinates. Returns `None` when the arm is at or straighter than its
/// painted rest bend (preserving rest artwork bit-for-bit).
pub(super) fn compute_elbow_curve(
    rig: &SkeletonRig,
    pose: &[BoneTransform],
    upper: usize,
    lower: usize,
    frame: AnchorFrame,
) -> Option<ElbowBendCurve> {
    let u_bone = rig.bones.get(upper)?;
    let l_bone = rig.bones.get(lower)?;
    let u_pose = pose.get(upper)?;
    let l_pose = pose.get(lower)?;

    let live_shoulder = frame.transform(u_pose.head);
    let live_elbow = frame.transform(u_pose.tail);
    let live_wrist = frame.transform(l_pose.tail);

    let uv = sub(live_elbow, live_shoulder);
    let fv = sub(live_wrist, live_elbow);
    let ul = length(uv);
    let fl = length(fv);
    if ul < 8.0 || fl < 8.0 {
        return None;
    }

    let u_dir = mul(uv, 1.0 / ul);
    let f_dir = mul(fv, 1.0 / fl);
    let turn = angle_between(u_dir, f_dir);
    let a = turn.abs();

    let rest_u = sub(u_bone.tail, u_bone.head);
    let rest_l = sub(l_bone.tail, l_bone.head);
    let rest_ul = length(rest_u);
    let rest_fl = length(rest_l);
    if rest_ul < 8.0 || rest_fl < 8.0 {
        return None;
    }
    let painted = angle_between(rest_u, rest_l);
    let want = if turn * painted > 0.0 {
        a - painted.abs()
    } else {
        a
    };
    if want <= 1e-3 {
        return None;
    }

    // Match slender bare/fitted anime arm half-width (~8.5% of segment length,
    // ~20-26 px on a 260-300 px limb) so elbows curve smoothly without bulging.
    let cap_radius = (0.085 * rest_ul.min(rest_fl)).clamp(12.0, 28.0);
    let radius = cap_radius * 1.04;
    let c = (a * 0.5).cos();
    let s = (a * 0.5).sin();

    let arc_len = |d: f32, curl: f32| -> f32 {
        let [hx, hy] = half_arc(curl);
        let denom = (hx * c + hy * s).max(1e-5);
        d * c / denom
    };

    // Shrink the curve gently past 120°..165° so a deeply folded arm keeps its
    // clean ball-joint silhouette instead of rounding off the elbow tip.
    let fold = ((a - 2.09) / 0.785).clamp(0.0, 1.0);
    let keep = 1.0 - fold * fold * (3.0 - 2.0 * fold);
    let max_d = (0.42 * ul).min(0.42 * fl).min(cap_radius * 3.0) * keep;
    if max_d <= 0.5 {
        return None;
    }

    let mut curl = want;
    let mut d = 1.5 * want * radius / arc_len(1.0, want).max(1e-5);
    if !(d <= max_d) {
        d = max_d;
        let mut lo = 0.0f32;
        let mut hi = want;
        for _ in 0..24 {
            let mid = 0.5 * (lo + hi);
            if arc_len(d, mid) > 1.5 * mid * radius {
                lo = mid;
            } else {
                hi = mid;
            }
        }
        curl = lo;
    }
    if d <= 0.5 || curl <= 1e-4 {
        return None;
    }

    let lambda = arc_len(d, curl);
    let [hx, hy] = half_arc(curl);
    let sign = turn.signum();
    let n = [-u_dir[1], u_dir[0]];
    let mid = [
        live_elbow[0] - d * u_dir[0] + lambda * (hx * u_dir[0] + sign * hy * n[0]),
        live_elbow[1] - d * u_dir[1] + lambda * (hx * u_dir[1] + sign * hy * n[1]),
    ];

    Some(ElbowBendCurve {
        joint: live_elbow,
        d,
        upper_dir: u_dir,
        lower_dir: f_dir,
        lambda,
        curl: curl * sign,
        mid,
        cap_radius,
    })
}

/// Applies `remlab`'s `ElbowBend` vertex remap to one skinned arm vertex.
#[inline]
pub(super) fn apply_elbow_bend_point(pos: Point, is_upper: bool, curve: &ElbowBendCurve) -> Point {
    let dir = if is_upper {
        curve.upper_dir
    } else {
        curve.lower_dir
    };
    let side = [-dir[1], dir[0]];
    let rel = sub(pos, curve.joint);
    let s = dot(rel, dir);
    let mut l = dot(rel, side);

    if (is_upper && s <= -curve.d) || (!is_upper && s >= curve.d) {
        return pos;
    }

    let sense = if is_upper { 1.0f32 } else { -1.0f32 };
    let tau = (curve.d + sense * s) / (2.0 * curve.d);
    let near = tau.min(0.5).max(0.0);

    // Inner-fiber crease squeezing: prevent folding over the local center of curvature.
    let rate = 6.0 * curve.curl.abs() * near * (1.0 - near) / curve.lambda.max(1e-4);
    let sign = curve.curl.signum();
    let inner = l * sign;
    let m = 0.985 / rate.max(1e-6);
    let b = 0.93 * m;
    if inner > b {
        let squeezed = b + (m - b) * (1.0 - (-(inner - b) / (m - b).max(1e-5)).exp());
        let cap_fade = if tau < 0.5 {
            1.0
        } else {
            1.0 - smoothstep01(0.0, curve.cap_radius * 0.72, s.abs())
        };
        l = (inner + (squeezed - inner) * cap_fade) * sign;
    }

    if tau >= 0.5 {
        // Ball-joint cap: rigid disc about `mid`, aligned with the curve bisector.
        let a = 0.5 * curve.curl * sense;
        let (sa, ca) = a.sin_cos();
        let t = [ca * dir[0] + sa * side[0], ca * dir[1] + sa * side[1]];
        return [
            curve.mid[0] + s * t[0] - l * t[1],
            curve.mid[1] + s * t[1] + l * t[0],
        ];
    }

    let arc = mul(bend_integral(tau, curve.curl), curve.lambda);
    let a = curve.curl * tau * tau * (3.0 - 2.0 * tau) * sense;
    let (sa, ca) = a.sin_cos();
    let t = [ca * dir[0] + sa * side[0], ca * dir[1] + sa * side[1]];
    let origin = sub(curve.joint, mul(dir, sense * curve.d));
    let on_arc = add(
        origin,
        [
            sense * (arc[0] * dir[0] + sense * arc[1] * side[0]),
            sense * (arc[0] * dir[1] + sense * arc[1] * side[1]),
        ],
    );
    [on_arc[0] - l * t[1], on_arc[1] + l * t[0]]
}

/// Computes non-uniform foreshortening profile for a projected arm segment so its
/// round elbow cap and distal cuff stay well-proportioned when foreshortened.
pub(super) fn compute_fold_profile(
    rig: &SkeletonRig,
    pose: &[BoneTransform],
    bone_idx: usize,
    is_upper: bool,
    frame: AnchorFrame,
) -> Option<SegmentFoldProfile> {
    let bone = rig.bones.get(bone_idx)?;
    let tf = pose.get(bone_idx)?;
    let proj = tf.projection?;
    let ratio = proj.along_scale;
    // Axis points from elbow toward far end (shoulder for upper arm, wrist for forearm).
    // For upper arm, tail is the elbow (`u = 0`), so positive `across_taper` widens `u = 0` (`-far_taper`).
    // For forearm, tail is the wrist (`u = 1`), so positive `across_taper` widens `u = 1` (`+far_taper`).
    let far_taper = if is_upper {
        -proj.across_taper
    } else {
        proj.across_taper
    }
    .clamp(-0.24, 0.28);
    if (ratio >= 0.88 || ratio <= 0.08) && far_taper.abs() < 0.008 {
        return None;
    }
    let rest_len = length(sub(bone.tail, bone.head));
    let live_head = frame.transform(tf.head);
    let live_tail = frame.transform(tf.tail);
    let live_vec = sub(live_tail, live_head);
    let live_len = length(live_vec);
    if rest_len < 12.0 || live_len < 6.0 {
        return None;
    }

    // Joint is the elbow end (tail of upper arm, head of forearm).
    // Axis points FROM the elbow TOWARD the far end (shoulder or wrist).
    let (joint, far) = if is_upper {
        (live_tail, live_head)
    } else {
        (live_head, live_tail)
    };
    let axis = mul(sub(far, joint), 1.0 / live_len);
    let t = ((0.88 - ratio) / 0.56).clamp(0.0, 1.0);
    let blend = if ratio <= 0.08 {
        0.0
    } else {
        t * t * (3.0 - 2.0 * t)
    };
    let clamped_ratio = ratio.clamp(0.12, 0.96);
    let tip = (clamped_ratio + blend * (1.0 - clamped_ratio) * 0.28).clamp(clamped_ratio, 0.96);
    // Reserve ~36% of the segment near the wrist cuff/shoulder for gentler `tip` slope so
    // wrist ribbons stay crisp while extra foreshortening absorbs cleanly into the mid-shaft.
    let tip_frac = 0.36f32;
    let shaft = ((clamped_ratio - tip_frac * tip) / (1.0 - tip_frac)).clamp(0.12, clamped_ratio);
    let cap_radius = (0.18 * rest_len).clamp(14.0, 80.0);

    Some(SegmentFoldProfile {
        joint,
        axis,
        rest_len,
        live_len,
        blend,
        shaft,
        tip,
        cap_radius,
        far_taper,
    })
}

/// Redistributes uniform foreshortening along a projected arm segment so the
/// elbow cap (`s ≈ 0`) and distal cuff (`s ≈ live_len`) retain natural proportions
/// while preserving exact endpoint positions (`0 -> 0` and `live_len -> live_len`).
#[inline]
fn apply_fold_profile_point(pos: Point, p: &SegmentFoldProfile) -> Point {
    let rel = sub(pos, p.joint);
    let s_live = dot(rel, p.axis);
    let side = [-p.axis[1], p.axis[0]];
    let lat = dot(rel, side);

    let mut out_s = s_live;
    if s_live <= 0.0 {
        // Keep the elbow ball cap (behind the elbow pivot) uncrushed:
        if p.blend > 1e-4 && s_live < 0.0 {
            let ratio = (p.live_len / p.rest_len).clamp(0.15, 1.0);
            let rest_s = s_live / ratio;
            let uncrushed = rest_s * (-rest_s.abs() / p.cap_radius.max(12.0)).exp();
            out_s = s_live + (uncrushed - s_live) * p.blend;
        }
    } else if s_live < p.live_len && p.blend > 1e-4 {
        // Normalized distance `u ∈ [0, 1]` along the segment from elbow toward far end.
        let u = s_live / p.live_len;
        let trans_start = 0.44f32;
        let trans_len = 0.45f32;
        let q = ((u - trans_start) / trans_len).clamp(0.0, 1.0);
        let area =
            trans_len * q * q * q * (1.0 - 0.5 * q) + (u - (trans_start + trans_len)).max(0.0);
        let denom =
            p.shaft + (p.tip - p.shaft) * (trans_len * 0.5 + (1.0 - trans_start - trans_len));
        let mapped_u = if denom > 1e-4 {
            ((p.shaft * u + (p.tip - p.shaft) * area) / denom).clamp(0.0, 1.0)
        } else {
            u
        };
        let blended_u = u + (mapped_u - u) * p.blend;
        out_s = blended_u * p.live_len;
    }

    // 2.5D trapezoidal perspective width taper: widen smoothly toward the camera-facing end
    // (`u = 1` wrist on forearm, `u = 0` elbow on upper arm) while preserving exact endpoints (`lat = 0`).
    let mut out_lat = lat;
    if p.far_taper.abs() > 1e-4 {
        let u = (s_live / p.live_len).clamp(0.0, 1.0);
        let lat_mul = (1.0 + p.far_taper * (u - 0.5)).clamp(0.82, 1.24);
        out_lat = lat * lat_mul;
    }

    add(
        add(p.joint, mul(p.axis, out_s)),
        mul(side, out_lat),
    )
}

/// Applies non-uniform foreshortening (when projected) followed by smooth cubic-arc
/// `ElbowBend` to all vertices of an upper-arm or forearm layer (zero heap allocations).
pub(super) fn refine_arm_vertices(
    vertices: &mut [Live2DVertex],
    is_upper: bool,
    fold: Option<&SegmentFoldProfile>,
    bend: Option<&ElbowBendCurve>,
    shoulder_attachment: Option<super::ShoulderAttachment>,
    rest_positions: &[f32],
) {
    if fold.is_none() && bend.is_none() {
        return;
    }
    for (idx, v) in vertices.iter_mut().enumerate() {
        let sw = shoulder_attachment
            .map(|att| {
                let off = idx * 2;
                att.motion_weight([rest_positions[off], rest_positions[off + 1]])
            })
            .unwrap_or(1.0);
        if sw <= 1e-4 {
            continue;
        }
        let orig = v.position;
        let mut p = orig;
        if let Some(f) = fold {
            p = apply_fold_profile_point(p, f);
        }
        if let Some(c) = bend {
            p = apply_elbow_bend_point(p, is_upper, c);
        }
        if sw < 0.999 {
            v.position = [orig[0] + (p[0] - orig[0]) * sw, orig[1] + (p[1] - orig[1]) * sw];
        } else {
            v.position = p;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::live2d::skeleton2d::{BoneParamDriver, TreeBone, forward};

    #[test]
    fn elbow_bend_preserves_rest_pose_and_smooths_bent_elbow_without_moving_endpoints() {
        let mut rig = SkeletonRig::default();
        let mut upper = TreeBone::new("upper".into(), None, [100., 100.], [100., 350.]);
        upper.driver = Some(BoneParamDriver::symmetric("ParamArmR", 1.2));
        let mut lower = TreeBone::new("lower".into(), Some(0), [100., 350.], [100., 600.]);
        lower.driver = Some(BoneParamDriver::symmetric("ParamElbowR", 1.6));
        rig.bones.extend([upper, lower]);

        let frame = AnchorFrame::default();
        let mut rest_pose = Vec::new();
        forward(&rig, &[0.0, 0.0], &mut rest_pose);
        assert!(compute_elbow_curve(&rig, &rest_pose, 0, 1, frame).is_none());

        // 90-degree elbow bend
        let mut bent_pose = Vec::new();
        forward(&rig, &[0.0, 1.57], &mut bent_pose);
        let curve = compute_elbow_curve(&rig, &bent_pose, 0, 1, frame)
            .expect("90-deg bend should produce smooth curve");
        assert!(curve.d > 20.0);

        // Shoulder and wrist endpoints (outside ±d) must remain untouched.
        let shoulder = apply_elbow_bend_point(bent_pose[0].head, true, &curve);
        let wrist = apply_elbow_bend_point(bent_pose[1].tail, false, &curve);
        assert!(length(sub(shoulder, bent_pose[0].head)) < 1e-4);
        assert!(length(sub(wrist, bent_pose[1].tail)) < 1e-4);

        // Both upper and lower centerlines meet seamlessly at `curve.mid` at the joint!
        let u_joint = apply_elbow_bend_point(bent_pose[0].tail, true, &curve);
        let l_joint = apply_elbow_bend_point(bent_pose[1].head, false, &curve);
        assert!(
            length(sub(u_joint, l_joint)) < 1e-3,
            "upper and lower elbow caps must coincide: {u_joint:?} vs {l_joint:?}"
        );
        assert!(length(sub(u_joint, curve.mid)) < 1e-3);
    }

    #[test]
    fn fold_profile_preserves_segment_endpoints_exactly() {
        let p = SegmentFoldProfile {
            joint: [100., 200.],
            axis: [0., 1.],
            rest_len: 250.,
            live_len: 125.,
            blend: 1.0,
            shaft: 0.42,
            tip: 0.65,
            cap_radius: 45.,
            far_taper: 0.16,
        };
        let at_elbow = apply_fold_profile_point([100., 200.], &p);
        let at_wrist = apply_fold_profile_point([100., 325.], &p);
        assert!(length(sub(at_elbow, [100., 200.])) < 1e-4);
        assert!(length(sub(at_wrist, [100., 325.])) < 1e-4);
        // Trapezoidal perspective widens the near wrist side (`u=1`) vs far elbow (`u=0`).
        let elbow_edge = apply_fold_profile_point([120., 200.], &p);
        let wrist_edge = apply_fold_profile_point([120., 325.], &p);
        assert!(wrist_edge[0] - 100.0 > elbow_edge[0] - 100.0 + 2.0);
        let mid = apply_fold_profile_point([100., 262.5], &p);
        assert!(mid[1] > 200.0 && mid[1] < 325.0);
    }
}
