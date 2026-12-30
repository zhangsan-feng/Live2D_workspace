//! Generic object-capability vector renderer for 2D bone trees:
//! tapered Spine/Blender arrow bones colored by functional role (driven, control, dynamic physics),
//! with live `parent A -> selected -> child B` linkage highlights.
use avatar_core::live2d::skeleton2d::{
    Point, SkeletonRig, TreeBone, length, sub, subtree_bones,
};
use avatar_pipeline::SkeletonEditorSnapshot;
use nsh_core::canvas::{LineCap, LineJoin};
use nsh_core::prelude::*;
use std::f32::consts::TAU;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum BoneDisplayFilter {
    /// All bones (unrelated physics bones drawn slimmer so driven/linked chains stand out).
    All,
    /// Non-dynamic control/driven bones only; selected bone & its parent/children remain visible.
    Control,
    /// Dynamic physics bones only; selected bone & its direct parent remain visible.
    Physics,
    /// Only the active branch: ancestors `A` -> selected bone -> driven descendants `B`.
    Branch,
}

#[derive(Clone, Copy)]
pub(crate) struct DrawConfig {
    /// Compact proportions for the sidebar inspector preview card.
    pub compact: bool,
    /// Dark outer halo behind strokes so bones stay legible over bright/complex artwork.
    pub with_halo: bool,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum BoneVisualRole {
    /// Active driver / IK effector bone (control source `A`).
    Driven,
    /// Standard non-dynamic control / rigid child bone.
    Control,
    /// Dynamic physics follower bone (`B` swings when parent `A` moves).
    Dynamic,
    /// Currently selected bone (always rendered on top).
    Selected,
    /// Bind-pose ghost reference when live pose diverges from bind pose.
    Ghost,
}

pub(crate) fn is_driven_bone(rig: &SkeletonRig, index: usize) -> bool {
    let Some(b) = rig.bones.get(index) else {
        return false;
    };
    !b.dynamic && (b.has_any_driver() || rig.ik.iter().any(|ik| ik.effector == index))
}

pub(crate) fn classify_bone_role(rig: &SkeletonRig, index: usize) -> BoneVisualRole {
    let Some(b) = rig.bones.get(index) else {
        return BoneVisualRole::Control;
    };
    if b.dynamic {
        BoneVisualRole::Dynamic
    } else if is_driven_bone(rig, index) {
        BoneVisualRole::Driven
    } else {
        BoneVisualRole::Control
    }
}

pub(crate) fn bone_role_label(rig: &SkeletonRig, index: usize) -> &'static str {
    match classify_bone_role(rig, index) {
        BoneVisualRole::Driven => "主动驱动",
        BoneVisualRole::Control => "普通控制",
        BoneVisualRole::Dynamic => "物理从动",
        _ => "骨骼",
    }
}

/// Computes ancestor and descendant masks for the selected bone so `A -> B` links stand out.
struct SelectionRelation {
    parent: Option<usize>,
    ancestors: Vec<bool>,
    descendants: Vec<bool>,
}

impl SelectionRelation {
    fn compute(rig: &SkeletonRig, selected: usize) -> Self {
        let n = rig.bones.len();
        let mut ancestors = vec![false; n];
        let mut descendants = vec![false; n];
        if selected >= n {
            return Self {
                parent: None,
                ancestors,
                descendants,
            };
        }
        let parent = rig.bones[selected].parent.filter(|&p| p < n);
        let mut cur = parent;
        let mut steps = 0;
        while let Some(p) = cur {
            if p >= n || ancestors[p] || steps > n {
                break;
            }
            ancestors[p] = true;
            cur = rig.bones[p].parent;
            steps += 1;
        }
        for id in subtree_bones(rig, selected) {
            if id < n && id != selected {
                descendants[id] = true;
            }
        }
        Self {
            parent,
            ancestors,
            descendants,
        }
    }

    fn in_branch(&self, i: usize, selected: usize) -> bool {
        i == selected
            || self.ancestors.get(i).copied().unwrap_or(false)
            || self.descendants.get(i).copied().unwrap_or(false)
    }

    fn is_linked(&self, i: usize, selected: usize) -> bool {
        i == selected
            || self.parent == Some(i)
            || self.descendants.get(i).copied().unwrap_or(false)
    }
}

pub(crate) fn bone_visible(
    rig: &SkeletonRig,
    index: usize,
    selected: usize,
    filter: BoneDisplayFilter,
) -> bool {
    let Some(bone) = rig.bones.get(index) else {
        return false;
    };
    if index == selected {
        return true;
    }
    match filter {
        BoneDisplayFilter::All => true,
        BoneDisplayFilter::Control => !bone.dynamic,
        BoneDisplayFilter::Physics => {
            bone.dynamic || rig.bones.get(selected).and_then(|s| s.parent) == Some(index)
        }
        BoneDisplayFilter::Branch => SelectionRelation::compute(rig, selected).in_branch(index, selected),
    }
}

/// Counts how many layers have non-zero skinning weight referencing `bone_id`.
pub(crate) fn count_bound_layers(rig: &SkeletonRig, bone_id: usize) -> usize {
    rig.layers
        .values()
        .filter(|skin| {
            skin.points
                .iter()
                .any(|pt| pt.iter().any(|w| w.weight > 1e-4 && w.bone == bone_id))
        })
        .count()
}

/// Builds a concise two-line `A -> B -> layers` summary for the currently selected bone.
pub(crate) fn relationship_summary(snap: &SkeletonEditorSnapshot, id: usize) -> (String, String) {
    let rig = &snap.rig;
    let Some(b) = rig.bones.get(id) else {
        return (String::new(), String::new());
    };
    let line1 = format!(
        "当前：{} {} · {}",
        id + 1,
        b.name,
        bone_role_label(rig, id)
    );
    let parent_desc = b
        .parent
        .and_then(|p| rig.bones.get(p).map(|pb| format!("{} {}", p + 1, pb.name)))
        .unwrap_or_else(|| "无(根)".to_owned());
    let children: Vec<&TreeBone> = rig.bones.iter().filter(|c| c.parent == Some(id)).collect();
    let phys_children = children.iter().filter(|c| c.dynamic).count();
    let bound_layers = count_bound_layers(rig, id);
    let child_desc = if children.is_empty() {
        "无子骨".to_owned()
    } else if phys_children > 0 {
        format!("{} 子骨({} 物理)", children.len(), phys_children)
    } else {
        format!("{} 子骨", children.len())
    };
    let line2 = format!("父 {} → 本骨 → {} · 绑 {} 层", parent_desc, child_desc, bound_layers);
    (line1, line2)
}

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
            fill: if subdued { rgba(0x10b98126) } else { rgba(0x10b9814a) },
            stroke: if subdued { rgba(0x059669a8) } else { rgba(0x059669f5) },
            joint_fill: rgba(0xfffffff2),
            joint_stroke: rgba(0x047857ff),
            halo: rgba(0x0f172a80),
            line_width: if compact { 1.35 } else { 1.75 },
            width_scale: if subdued { 0.85 } else { 1.05 },
            dashed: false,
        },
        BoneVisualRole::Control => BonePalette {
            fill: if subdued { rgba(0x0ea5e924) } else { rgba(0x0ea5e944) },
            stroke: if subdued { rgba(0x0284c7a0) } else { rgba(0x0284c7f0) },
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

fn draw_bone_styled(
    mut p: Painter,
    head: Point,
    tail: Point,
    role: BoneVisualRole,
    cfg: DrawConfig,
    subdued: bool,
    parent_badge: bool,
) -> Painter {
    if !head[0].is_finite()
        || !head[1].is_finite()
        || !tail[0].is_finite()
        || !tail[1].is_finite()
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

    p = p
        .save()
        .line_join(LineJoin::Round)
        .line_cap(LineCap::Round);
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
        let half_w =
            (len * if cfg.compact { 0.145 } else { 0.12 } * pal.width_scale)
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

        if !pal.dashed
            && pal.width_scale >= 0.72
            && len >= if cfg.compact { 18.0 } else { 28.0 }
        {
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

fn trace_diamond(p: Painter, c: Point, r: f32) -> Painter {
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

/// Draws a clear directional link from parent `from` to child `to` for active `A -> B` highlights.
fn draw_active_link(mut p: Painter, from: Point, to: Point, color: Rgba, compact: bool) -> Painter {
    let dx = to[0] - from[0];
    let dy = to[1] - from[1];
    let len = dx.hypot(dy);
    if !len.is_finite() || len < 3.0 {
        return p;
    }
    p = p
        .save()
        .line_cap(LineCap::Round)
        .line_dash(&[px(4.0), px(2.5)])
        .begin_path()
        .move_to(from[0], from[1])
        .line_to(to[0], to[1])
        .stroke_color(color)
        .line_width(if compact { 1.4 } else { 1.9 })
        .stroke()
        .restore();
    p
}

/// Paints the 2D skeleton snapshot by functional capability and `parent A -> child B` hierarchy.
#[allow(clippy::too_many_arguments)]
pub(crate) fn paint_skeleton(
    snap: &SkeletonEditorSnapshot,
    selected_bone: usize,
    selected_collider: usize,
    filter: BoneDisplayFilter,
    project: impl Fn(Point) -> Point,
    scale: f32,
    cfg: DrawConfig,
    canvas_guide: Option<(Point, Point)>,
) -> Painter {
    let mut p = Painter::new()
        .line_join(LineJoin::Round)
        .line_cap(LineCap::Round);

    if let Some((min_pt, max_pt)) = canvas_guide {
        let mid_x = (min_pt[0] + max_pt[0]) * 0.5;
        p = p
            .save()
            .line_dash(&[px(3.0), px(3.0)])
            .stroke_color(rgba(0x94a3b834))
            .line_width(1.0)
            .begin_path()
            .move_to(mid_x, min_pt[1])
            .line_to(mid_x, max_pt[1])
            .stroke()
            .restore();
    }

    let rig = &snap.rig;
    let bones = &rig.bones;
    let pose = &snap.pose;
    let has_pose = pose.len() == bones.len();
    let rel = SelectionRelation::compute(rig, selected_bone);

    let live_endpoints = |i: usize| -> (Point, Point) {
        if has_pose {
            (project(pose[i].head), project(pose[i].tail))
        } else {
            (project(bones[i].head), project(bones[i].tail))
        }
    };

    // 1. Subtle dashed parent-child connectors for non-selected links
    p = p
        .save()
        .line_dash(&[px(3.0), px(3.0)])
        .line_width(if cfg.compact { 0.8 } else { 1.0 });
    for (i, b) in bones.iter().enumerate() {
        if !bone_visible(rig, i, selected_bone, filter) {
            continue;
        }
        let Some(parent) = b.parent else {
            continue;
        };
        if parent >= bones.len() || !bone_visible(rig, parent, selected_bone, filter) {
            continue;
        }
        // Active `parent -> selected` and `selected -> child` links are painted prominently below.
        if i == selected_bone || parent == selected_bone {
            continue;
        }
        let (_, p_tail) = live_endpoints(parent);
        let (c_head, _) = live_endpoints(i);
        if length(sub(c_head, p_tail)) > 3.5 {
            let link_color = if b.dynamic && filter == BoneDisplayFilter::All {
                rgba(0x94a3b830)
            } else if cfg.with_halo {
                rgba(0xe2e8f066)
            } else {
                rgba(0x64748b44)
            };
            p = p
                .stroke_color(link_color)
                .begin_path()
                .move_to(p_tail[0], p_tail[1])
                .line_to(c_head[0], c_head[1])
                .stroke();
        }
    }
    p = p.restore();

    // 2. Ghost bind-pose bones only where live pose diverges noticeably from bind pose
    if has_pose {
        for (i, b) in bones.iter().enumerate() {
            if !bone_visible(rig, i, selected_bone, filter) {
                continue;
            }
            let bh = project(b.head);
            let bt = project(b.tail);
            let ph = project(pose[i].head);
            let pt = project(pose[i].tail);
            if length(sub(bh, ph)) > 1.5 || length(sub(bt, pt)) > 1.5 {
                p = draw_bone_styled(p, bh, bt, BoneVisualRole::Ghost, cfg, false, false);
            }
        }
    }

    // 3. Unrelated dynamic physics bones first (slim & translucent so active links pop)
    for (i, b) in bones.iter().enumerate() {
        if i == selected_bone
            || !b.dynamic
            || rel.is_linked(i, selected_bone)
            || !bone_visible(rig, i, selected_bone, filter)
        {
            continue;
        }
        let (h, t) = live_endpoints(i);
        let subdued = filter == BoneDisplayFilter::All;
        p = draw_bone_styled(p, h, t, BoneVisualRole::Dynamic, cfg, subdued, false);
    }

    // 4. Unrelated control/driven bones
    for (i, b) in bones.iter().enumerate() {
        if i == selected_bone
            || b.dynamic
            || rel.is_linked(i, selected_bone)
            || !bone_visible(rig, i, selected_bone, filter)
        {
            continue;
        }
        let (h, t) = live_endpoints(i);
        let subdued = filter == BoneDisplayFilter::Branch;
        p = draw_bone_styled(p, h, t, classify_bone_role(rig, i), cfg, subdued, false);
    }

    // 5. Colliders (subtle dashed circles)
    if filter != BoneDisplayFilter::Control {
        for (i, c) in rig.colliders.iter().enumerate() {
            let center = project(c.center);
            let r = (c.radius * scale).max(2.0);
            let is_sel = i == selected_collider;
            p = p
                .save()
                .line_dash(&[px(4.0), px(3.0)])
                .begin_path()
                .arc(center[0], center[1], r, 0.0, TAU)
                .close_path()
                .fill_color(if is_sel {
                    rgba(0xf59e0b14)
                } else {
                    rgba(0x3b82f60c)
                })
                .fill()
                .stroke_color(if is_sel {
                    rgba(0xea580cb8)
                } else {
                    rgba(0x3b82f672)
                })
                .line_width(if is_sel { 1.3 } else { 0.9 })
                .stroke()
                .restore();
        }
    }

    // 6. Active `parent A -> selected -> child B` linkage lines & vivid linked bones
    if selected_bone < bones.len() {
        let (sel_h, sel_t) = live_endpoints(selected_bone);
        if let Some(parent) = rel.parent
            && bone_visible(rig, parent, selected_bone, filter)
        {
            let (_, p_tail) = live_endpoints(parent);
            p = draw_active_link(p, p_tail, sel_h, rgba(0xf59e0bd8), cfg.compact);
            let (ph, pt) = live_endpoints(parent);
            p = draw_bone_styled(p, ph, pt, classify_bone_role(rig, parent), cfg, false, true);
        }
        for (i, b) in bones.iter().enumerate() {
            if !rel.descendants[i] || !bone_visible(rig, i, selected_bone, filter) {
                continue;
            }
            if b.parent == Some(selected_bone) {
                let (ch, _) = live_endpoints(i);
                let link_col = if b.dynamic {
                    rgba(0x8b5cf6d8)
                } else {
                    rgba(0x0ea5e9cc)
                };
                p = draw_active_link(p, sel_t, ch, link_col, cfg.compact);
            }
            let (h, t) = live_endpoints(i);
            p = draw_bone_styled(p, h, t, classify_bone_role(rig, i), cfg, false, false);
        }
    }

    // 7. IK targets (diamond + crosshair gizmo)
    for ik in &rig.ik {
        let pos = project(ik.target);
        let r = if cfg.compact { 4.5 } else { 6.5 };
        p = p.save().line_join(LineJoin::Round);
        p = trace_diamond(p, pos, r);
        if cfg.with_halo {
            p = p.stroke_color(rgba(0x0f172a99)).line_width(3.0).stroke();
        }
        p = p
            .fill_color(rgba(0x10b98144))
            .fill()
            .stroke_color(rgb(0x10b981))
            .line_width(1.6)
            .stroke()
            .begin_path()
            .move_to(pos[0] - r - 2.5, pos[1])
            .line_to(pos[0] + r + 2.5, pos[1])
            .move_to(pos[0], pos[1] - r - 2.5)
            .line_to(pos[0], pos[1] + r + 2.5)
            .stroke_color(rgb(0x059669))
            .line_width(1.0)
            .stroke()
            .restore();
    }

    // 8. Selected bone always drawn LAST on top
    if selected_bone < bones.len() {
        let (h, t) = live_endpoints(selected_bone);
        p = draw_bone_styled(p, h, t, BoneVisualRole::Selected, cfg, false, false);
    }

    p
}

/// Paints the live drag target crosshair and optional rubber-band guide line.
pub(crate) fn paint_drag_cursor(pos: Point, anchor: Option<Point>, compact: bool) -> Painter {
    let mut p = Painter::new()
        .line_cap(LineCap::Round)
        .line_join(LineJoin::Round);
    if let Some(a) = anchor {
        p = p
            .save()
            .line_dash(&[px(4.0), px(3.0)])
            .begin_path()
            .move_to(a[0], a[1])
            .line_to(pos[0], pos[1])
            .stroke_color(rgba(0xf59e0bcc))
            .line_width(1.4)
            .stroke()
            .restore();
    }
    let r = if compact { 4.0 } else { 5.5 };
    p.begin_path()
        .arc(pos[0], pos[1], r, 0.0, TAU)
        .close_path()
        .fill_color(rgba(0xffffffe8))
        .fill()
        .stroke_color(rgb(0xea580c))
        .line_width(1.8)
        .stroke()
        .begin_path()
        .move_to(pos[0] - r - 3.0, pos[1])
        .line_to(pos[0] + r + 3.0, pos[1])
        .move_to(pos[0], pos[1] - r - 3.0)
        .line_to(pos[0], pos[1] + r + 3.0)
        .stroke_color(rgb(0xea580c))
        .line_width(1.0)
        .stroke()
}
