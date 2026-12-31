//! Generic object-capability vector renderer for 2D bone trees:
//! tapered Spine/Blender arrow bones colored by functional role (driven, control, dynamic physics),
//! with live `parent A -> selected -> child B` linkage highlights.
pub(crate) use super::bone_style::draw_bone;
use super::bone_style::{draw_bone_styled, trace_diamond};
use avatar_core::live2d::skeleton2d::{Point, SkeletonRig, TreeBone, length, sub, subtree_bones};
use avatar_pipeline::SkeletonEditorSnapshot;
use nsh_core::canvas::{LineCap, LineJoin};
use nsh_core::prelude::*;
use std::f32::consts::TAU;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum BoneDisplayFilter {
    /// All bones (unrelated physics bones drawn slimmer so driven/linked chains stand out).
    All,
    Body,
    Clothing,
    Hair,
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
        i == selected || self.parent == Some(i) || self.descendants.get(i).copied().unwrap_or(false)
    }
}

pub(crate) fn visible_bones(
    snap: &SkeletonEditorSnapshot,
    selected: usize,
    filter: BoneDisplayFilter,
) -> Vec<bool> {
    let rig = &snap.rig;
    let domain = match filter {
        BoneDisplayFilter::Body => super::bone_domains::BODY,
        BoneDisplayFilter::Clothing => super::bone_domains::CLOTHING,
        BoneDisplayFilter::Hair => super::bone_domains::HAIR,
        _ => 0,
    };
    let domains = if domain != 0 {
        super::bone_domains::domains(snap)
    } else {
        Vec::new()
    };
    let rel = SelectionRelation::compute(rig, selected);
    let mut visible: Vec<bool> = rig
        .bones
        .iter()
        .enumerate()
        .map(|(index, bone)| {
            index == selected
                || match filter {
                    BoneDisplayFilter::All => true,
                    BoneDisplayFilter::Body
                    | BoneDisplayFilter::Clothing
                    | BoneDisplayFilter::Hair => domains[index] & domain != 0,
                    BoneDisplayFilter::Control => !bone.dynamic,
                    BoneDisplayFilter::Physics => bone.dynamic || rel.parent == Some(index),
                    BoneDisplayFilter::Branch => rel.in_branch(index, selected),
                }
        })
        .collect();
    // Include support ancestors so clothes/hair still show their attachment
    // to the skeleton, instead of appearing to float as disconnected bones.
    if domain != 0 {
        for i in 0..visible.len() {
            if !visible[i] {
                continue;
            }
            let mut cursor = rig.bones[i].parent;
            for _ in 0..visible.len() {
                let Some(p) = cursor.filter(|&p| p < visible.len()) else {
                    break;
                };
                visible[p] = true;
                cursor = rig.bones[p].parent;
            }
        }
    }
    visible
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
    let line1 = format!("当前：{} {} · {}", id + 1, b.name, bone_role_label(rig, id));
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
    let line2 = format!(
        "父 {} → 本骨 → {} · 绑 {} 层",
        parent_desc, child_desc, bound_layers
    );
    (line1, line2)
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
    let visible = visible_bones(snap, selected_bone, filter);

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
        if !visible[i] {
            continue;
        }
        let Some(parent) = b.parent else {
            continue;
        };
        if parent >= bones.len() || !visible[parent] {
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
            if !visible[i] {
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
        if i == selected_bone || !b.dynamic || rel.is_linked(i, selected_bone) || !visible[i] {
            continue;
        }
        let (h, t) = live_endpoints(i);
        let subdued = filter == BoneDisplayFilter::All;
        p = draw_bone_styled(p, h, t, BoneVisualRole::Dynamic, cfg, subdued, false);
    }

    // 4. Unrelated control/driven bones
    for (i, b) in bones.iter().enumerate() {
        if i == selected_bone || b.dynamic || rel.is_linked(i, selected_bone) || !visible[i] {
            continue;
        }
        let (h, t) = live_endpoints(i);
        let subdued = filter == BoneDisplayFilter::Branch;
        p = draw_bone_styled(p, h, t, classify_bone_role(rig, i), cfg, subdued, false);
    }

    // 5. Colliders (subtle dashed circles)
    if matches!(
        filter,
        BoneDisplayFilter::All | BoneDisplayFilter::Physics | BoneDisplayFilter::Branch
    ) {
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
            && visible[parent]
        {
            let (_, p_tail) = live_endpoints(parent);
            p = draw_active_link(p, p_tail, sel_h, rgba(0xf59e0bd8), cfg.compact);
            let (ph, pt) = live_endpoints(parent);
            p = draw_bone_styled(p, ph, pt, classify_bone_role(rig, parent), cfg, false, true);
        }
        for (i, b) in bones.iter().enumerate() {
            if !rel.descendants[i] || !visible[i] {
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
        if !visible.get(ik.effector).copied().unwrap_or(false) {
            continue;
        }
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
