//! Spine 2D / `zipzi-eval` Transform constraint supporting local or world source/target,
//! additive or absolute blend, clamping, and all 6 property channels.
use super::LocalPose;
use avatar_core::live2d::skeleton2d::*;

fn read_property(
    local: &LocalPose,
    pose: &[BoneTransform],
    bone: usize,
    prop: TransformProperty,
    local_space: bool,
    offsets: &[f32; 6],
) -> f32 {
    use TransformProperty::*;
    let off = offsets[prop as usize];
    if local_space {
        return off
            + match prop {
                Rotate => local.angles[bone],
                X => local.translations[bone][0],
                Y => local.translations[bone][1],
                ScaleX => local.scales[bone][0],
                ScaleY => local.scales[bone][1],
                ShearY => local.shears[bone][1],
            };
    }
    let w = pose[bone];
    let [bx, by] = world_basis(w);
    let rest_axis = w.rest_axis;
    let normal = [-rest_axis[1], rest_axis[0]];
    let wa = add(mul(bx, rest_axis[0]), mul(by, rest_axis[1]));
    let wc = add(mul(bx, normal[0]), mul(by, normal[1]));
    match prop {
        X => w.head[0] + bx[0] * offsets[1] + by[0] * offsets[2],
        Y => w.head[1] + bx[1] * offsets[1] + by[1] * offsets[2],
        Rotate => {
            let sign = if cross2(wa, wc) >= 0.0 { 1.0 } else { -1.0 };
            wrap_rad(wa[1].atan2(wa[0]) - rest_axis[1].atan2(rest_axis[0]) + off * sign)
        }
        ScaleX => length(wa) + off,
        ScaleY => length(wc) + off,
        ShearY => {
            let ang_a = wa[1].atan2(wa[0]);
            let ang_c = wc[1].atan2(wc[0]);
            wrap_rad(ang_c - ang_a - std::f32::consts::FRAC_PI_2 + off)
        }
    }
}

fn blend_value(old: f32, value: f32, mix: f32, additive: bool, is_scale: bool) -> f32 {
    if additive && is_scale {
        old * (1.0 + (value - 1.0) * mix)
    } else if additive {
        old + value * mix
    } else {
        old + (value - old) * mix
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn apply_transform(
    local: &mut LocalPose,
    rig: &SkeletonRig,
    pose: &mut SkeletonPose,
    bones: &[usize],
    target: usize,
    local_source: bool,
    local_target: bool,
    additive: bool,
    clamp: bool,
    offsets: &[f32; 6],
    mappings: &[TransformMapping],
    constraint_mix: f32,
) {
    use TransformProperty::*;
    for &b in bones {
        let mut touched = false;
        if local_target {
            for m in mappings {
                let mix = (m.mix * constraint_mix).clamp(0.0, 1.0);
                if mix <= 1e-6 {
                    continue;
                }
                touched = true;
                let src = read_property(local, pose, target, m.from, local_source, offsets);
                let mut val = m.offset + (src - m.origin) * m.scale;
                if clamp {
                    val = val.clamp(m.max.min(m.offset), m.max.max(m.offset));
                }
                match m.to {
                    Rotate => {
                        let cur = local.angles[b];
                        let next = if additive {
                            cur + val * mix
                        } else {
                            cur + wrap_rad(val - cur) * mix
                        };
                        local.angles[b] = rig.bones[b].clamp(next);
                    }
                    X => {
                        local.translations[b][0] =
                            blend_value(local.translations[b][0], val, mix, additive, false);
                    }
                    Y => {
                        local.translations[b][1] =
                            blend_value(local.translations[b][1], val, mix, additive, false);
                    }
                    ScaleX => {
                        local.scales[b][0] =
                            blend_value(local.scales[b][0], val, mix, additive, true)
                                .clamp(0.1, 3.0);
                    }
                    ScaleY => {
                        local.scales[b][1] =
                            blend_value(local.scales[b][1], val, mix, additive, true)
                                .clamp(0.1, 3.0);
                    }
                    ShearY => {
                        local.shears[b][1] =
                            blend_value(local.shears[b][1], val, mix, additive, false)
                                .clamp(-std::f32::consts::FRAC_PI_2, std::f32::consts::FRAC_PI_2);
                    }
                }
            }
            if touched {
                local.publish(rig, pose);
            }
            continue;
        }

        // World-space target modification followed by exact `recover_local_channels`.
        let w = &mut pose[b];
        let rest_axis = w.rest_axis;
        let normal = [-rest_axis[1], rest_axis[0]];
        let [bx, by] = world_basis(*w);
        let mut wa = add(mul(bx, rest_axis[0]), mul(by, rest_axis[1]));
        let mut wc = add(mul(bx, normal[0]), mul(by, normal[1]));
        let mut origin = w.head;

        for m in mappings {
            let mix = (m.mix * constraint_mix).clamp(0.0, 1.0);
            if mix <= 1e-6 {
                continue;
            }
            touched = true;
            let src = read_property(local, pose, target, m.from, local_source, offsets);
            let mut val = m.offset + (src - m.origin) * m.scale;
            if clamp {
                val = val.clamp(m.max.min(m.offset), m.max.max(m.offset));
            }
            match m.to {
                X => origin[0] = blend_value(origin[0], val, mix, additive, false),
                Y => origin[1] = blend_value(origin[1], val, mix, additive, false),
                Rotate => {
                    let cur = wrap_rad(wa[1].atan2(wa[0]) - rest_axis[1].atan2(rest_axis[0]));
                    let delta = wrap_rad(val - if additive { 0.0 } else { cur }) * mix;
                    wa = rotate(wa, delta);
                    wc = rotate(wc, delta);
                }
                ScaleX => {
                    let l = length(wa);
                    if l > 1e-5 {
                        let factor = blend_value(l, val, mix, additive, true) / l;
                        wa = mul(wa, factor);
                    }
                }
                ScaleY => {
                    let l = length(wc);
                    if l > 1e-5 {
                        let factor = blend_value(l, val, mix, additive, true) / l;
                        wc = mul(wc, factor);
                    }
                }
                ShearY => {
                    let cur = wrap_rad(
                        wc[1].atan2(wc[0]) - wa[1].atan2(wa[0]) - std::f32::consts::FRAC_PI_2,
                    );
                    let delta = (if additive { val } else { wrap_rad(val - cur) }) * mix;
                    wc = rotate(wc, delta);
                }
            }
        }
        if touched {
            let map_canvas = |v: Point| add(mul(wa, dot(v, rest_axis)), mul(wc, dot(v, normal)));
            let lin = [map_canvas([1.0, 0.0]), map_canvas([0.0, 1.0])];
            let rest_vec = sub(rig.bones[b].tail, rig.bones[b].head);
            pose[b].head = origin;
            pose[b].linear = Some(lin);
            pose[b].tail = add(
                origin,
                add(mul(lin[0], rest_vec[0]), mul(lin[1], rest_vec[1])),
            );
            local.recover_bone(rig, pose, b);
            local.publish(rig, pose);
        }
    }
}
