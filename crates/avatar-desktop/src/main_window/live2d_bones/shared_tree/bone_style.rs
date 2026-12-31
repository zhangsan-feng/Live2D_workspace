//! Vector glyph, palette and joint socket rendering shared by bone previews.
use super::bone_canvas::{BoneVisualRole, DrawConfig};
use avatar_core::live2d::skeleton2d::Point;
use nsh_core::canvas::{LineCap, LineJoin};
use nsh_core::prelude::*;
use std::f32::consts::TAU;

struct BonePalette {
    fill: Rgba,
    stroke: Rgba,
    joint_fill: Rgba,
    joint_stroke: Rgba,
    halo: Rgba,
    line_width: f32,
    width_scale: f32,
    dashed: bool,
}

fn palette_for(role: BoneVisualRole, compact: bool, subdued: bool) -> BonePalette {
    match role {
        BoneVisualRole::Driven => BonePalette {
            fill: if subdued {
                rgba(0x10b98126)
            } else {
                rgba(0x10b9814a)
            },
            stroke: if subdued {
                rgba(0x059669a8)
            } else {
                rgba(0x059669f5)
            },
            joint_fill: rgba(0xfffffff2),
            joint_stroke: rgba(0x047857ff),
            halo: rgba(0x0f172a80),
            line_width: if compact { 1.35 } else { 1.75 },
            width_scale: if subdued { 0.85 } else { 1.05 },
            dashed: false,
        },
        BoneVisualRole::Control => BonePalette {
            fill: if subdued {
                rgba(0x0ea5e924)
            } else {
                rgba(0x0ea5e944)
            },
            stroke: if subdued {
                rgba(0x0284c7a0)
            } else {
                rgba(0x0284c7f0)
            },
            joint_fill: rgba(0xf0f9fff2),
            joint_stroke: rgba(0x0369a1ff),
            halo: rgba(0x0f172a78),
            line_width: if compact { 1.2 } else { 1.6 },
            width_scale: if subdued { 0.80 } else { 0.96 },
            dashed: false,
        },
        BoneVisualRole::Dynamic => {
            if subdued {
                BonePalette {
                    fill: rgba(0x8b5cf61c),
                    stroke: rgba(0x7c3aed6e),
                    joint_fill: rgba(0xf5f3ffaa),
                    joint_stroke: rgba(0x6d28d980),
                    halo: rgba(0x0f172a28),
                    line_width: if compact { 0.85 } else { 1.1 },
                    width_scale: 0.56,
                    dashed: false,
                }
            } else {
                BonePalette {
                    fill: rgba(0x8b5cf642),
                    stroke: rgba(0x7c3aedf0),
                    joint_fill: rgba(0xf5f3fff2),
                    joint_stroke: rgba(0x6d28d9ff),
                    halo: rgba(0x0f172a78),
                    line_width: if compact { 1.25 } else { 1.6 },
                    width_scale: 0.88,
                    dashed: false,
                }
            }
        }
        BoneVisualRole::Selected => BonePalette {
            fill: rgba(0xf59e0b68),
            stroke: rgba(0xea580cff),
            joint_fill: rgba(0xffffffff),
            joint_stroke: rgba(0xc2410cff),
            halo: rgba(0x0f172ac0),
            line_width: if compact { 1.75 } else { 2.2 },
            width_scale: 1.12,
            dashed: false,
        },
        BoneVisualRole::Ghost => BonePalette {
            fill: rgba(0x94a3b818),
            stroke: rgba(0x64748b82),
            joint_fill: rgba(0x94a3b830),
            joint_stroke: rgba(0x64748b82),
            halo: rgba(0x00000000),
            line_width: if compact { 0.85 } else { 1.1 },
            width_scale: 0.85,
            dashed: true,
        },
    }
}

/// Draws a single classic Spine / Blender tapered arrow/kite bone from `head` to `tail`.
pub(crate) fn draw_bone(
    p: Painter,
    head: Point,
    tail: Point,
    role: BoneVisualRole,
    cfg: DrawConfig,
) -> Painter {
    draw_bone_styled(p, head, tail, role, cfg, false, false)
}

pub(super) fn draw_bone_styled(
    mut p: Painter,
    head: Point,
    tail: Point,
    role: BoneVisualRole,
    cfg: DrawConfig,
    subdued: bool,
    parent_badge: bool,
) -> Painter {
    if !head[0].is_finite() || !head[1].is_finite() || !tail[0].is_finite() || !tail[1].is_finite()
    {
        return p;
    }
    let pal = palette_for(role, cfg.compact, subdued);
    let dx = tail[0] - head[0];
    let dy = tail[1] - head[1];
    let len = dx.hypot(dy);
    if !len.is_finite() {
        return p;
    }
    let selected = role == BoneVisualRole::Selected;

    let min_joint = (if cfg.compact { 2.0_f32 } else { 3.1_f32 }) * pal.width_scale.max(0.65);
    let max_joint = (if cfg.compact { 3.8_f32 } else { 5.8_f32 }) * pal.width_scale.max(0.65);
    let joint_r = (len * if cfg.compact { 0.13 } else { 0.10 }).clamp(min_joint, max_joint)
        + if selected { 0.55 } else { 0.0 };

    p = p.save().line_join(LineJoin::Round).line_cap(LineCap::Round);
    if pal.dashed {
        p = p.line_dash(&[px(3.0), px(2.5)]);
    }

    if len < 2.0 {
        let r = joint_r * 1.35;
        p = trace_diamond(p, head, r);
        p = stroke_and_fill(p, &pal, cfg.with_halo);
    } else {
        let ux = dx / len;
        let uy = dy / len;
        let nx = -uy;
        let ny = ux;

        let collar_max = len * 0.42;
        let collar_min = (joint_r * 1.05).min(collar_max);
        let collar_t = (len * 0.21).clamp(collar_min, collar_max);
        let max_half_w = (if cfg.compact {
            if selected { 6.2_f32 } else { 5.2_f32 }
        } else if selected {
            11.5_f32
        } else {
            9.2_f32
        }) * pal.width_scale;
        let min_half_w = ((if cfg.compact { 2.0_f32 } else { 3.2_f32 }) * pal.width_scale)
            .min(len * 0.36)
            .min(max_half_w);
        let half_w = (len * if cfg.compact { 0.145 } else { 0.12 } * pal.width_scale)
            .clamp(min_half_w, max_half_w);

        let left = [
            head[0] + ux * collar_t + nx * half_w,
            head[1] + uy * collar_t + ny * half_w,
        ];
        let right = [
            head[0] + ux * collar_t - nx * half_w,
            head[1] + uy * collar_t - ny * half_w,
        ];

        p = p
            .begin_path()
            .move_to(head[0], head[1])
            .line_to(left[0], left[1])
            .line_to(tail[0], tail[1])
            .line_to(right[0], right[1])
            .close_path();
        p = stroke_and_fill(p, &pal, cfg.with_halo);

        if !pal.dashed && pal.width_scale >= 0.72 && len >= if cfg.compact { 18.0 } else { 28.0 } {
            let ridge_start = [head[0] + ux * joint_r, head[1] + uy * joint_r];
            let ridge_end = [tail[0] - ux * 2.0, tail[1] - uy * 2.0];
            p = p
                .begin_path()
                .move_to(ridge_start[0], ridge_start[1])
                .line_to(ridge_end[0], ridge_end[1])
                .stroke_color(if selected {
                    rgba(0xffffffb0)
                } else {
                    rgba(0xffffff4c)
                })
                .line_width(if selected { 1.1 } else { 0.75 })
                .stroke();
        }
    }

    let socket_r = (joint_r * 0.85).max(1.5);
    p = p
        .line_dash(&[])
        .begin_path()
        .arc(head[0], head[1], socket_r, 0.0, TAU)
        .close_path();
    if cfg.with_halo && pal.halo.a > 0.0 {
        p = p
            .stroke_color(pal.halo)
            .line_width(pal.line_width + 1.4)
            .stroke();
    }
    p = p
        .fill_color(pal.joint_fill)
        .fill()
        .stroke_color(pal.joint_stroke)
        .line_width(pal.line_width)
        .stroke();

    // Direct parent `A` of the selected bone gets an amber ring around its root joint
    if parent_badge {
        p = p
            .begin_path()
            .arc(head[0], head[1], socket_r + 2.2, 0.0, TAU)
            .close_path()
            .stroke_color(rgba(0xf59e0be8))
            .line_width(if cfg.compact { 1.3 } else { 1.7 })
            .stroke();
    }

    if selected && len >= 2.0 {
        let tip_r = if cfg.compact { 2.5 } else { 3.5 };
        p = trace_diamond(p, tail, tip_r)
            .fill_color(rgb(0xffffff))
            .fill()
            .stroke_color(pal.joint_stroke)
            .line_width(if cfg.compact { 1.2 } else { 1.5 })
            .stroke();
    }

    p.restore()
}

pub(super) fn trace_diamond(p: Painter, c: Point, r: f32) -> Painter {
    p.begin_path()
        .move_to(c[0], c[1] - r)
        .line_to(c[0] + r, c[1])
        .line_to(c[0], c[1] + r)
        .line_to(c[0] - r, c[1])
        .close_path()
}

fn stroke_and_fill(mut p: Painter, pal: &BonePalette, with_halo: bool) -> Painter {
    if with_halo && pal.halo.a > 0.0 {
        p = p
            .stroke_color(pal.halo)
            .line_width(pal.line_width + 1.7)
            .stroke();
    }
    if pal.fill.a > 0.0 {
        p = p.fill_color(pal.fill).fill();
    }
    p.stroke_color(pal.stroke)
        .line_width(pal.line_width)
        .stroke()
}
