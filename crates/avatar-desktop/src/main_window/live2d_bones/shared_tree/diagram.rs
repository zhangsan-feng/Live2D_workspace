//! Vector skeleton preview canvas with functional filters and `parent A -> child B` summary.
use super::super::super::{live2d_inspector::l2d_pill_button, widgets::*};
use super::bone_canvas::{
    BoneDisplayFilter, DrawConfig, bone_visible, paint_drag_cursor, paint_skeleton,
    relationship_summary,
};
use super::ui::{EditMode, Target};
use avatar_core::live2d::skeleton2d::Point;
use avatar_core::live2d::skeleton2d::*;
use avatar_pipeline::{SkeletonEdit, SkeletonEditorSnapshot};
use nsh_core::prelude::*;

#[derive(Clone, Copy)]
struct DiagramFrame {
    size: Point,
    origin: Point,
    view_min: Point,
    scale: f32,
    canvas: Point,
}

impl DiagramFrame {
    fn fit(snap: &SkeletonEditorSnapshot, selected: usize, filter: BoneDisplayFilter) -> Self {
        const MAX_W: f32 = 240.0;
        const MAX_H: f32 = 304.0;
        const PAD_PX: f32 = 16.0;
        let canvas = snap.canvas;

        let mut min_x = f32::INFINITY;
        let mut min_y = f32::INFINITY;
        let mut max_x = f32::NEG_INFINITY;
        let mut max_y = f32::NEG_INFINITY;
        let mut include = |p: Point| {
            if p[0].is_finite() && p[1].is_finite() {
                min_x = min_x.min(p[0]);
                min_y = min_y.min(p[1]);
                max_x = max_x.max(p[0]);
                max_y = max_y.max(p[1]);
            }
        };

        for (i, b) in snap.rig.bones.iter().enumerate() {
            if !bone_visible(&snap.rig, i, selected, filter) {
                continue;
            }
            include(b.head);
            include(b.tail);
            if let Some(pb) = snap.pose.get(i) {
                include(pb.head);
                include(pb.tail);
            }
        }
        if filter != BoneDisplayFilter::Control {
            for c in &snap.rig.colliders {
                include([c.center[0] - c.radius, c.center[1] - c.radius]);
                include([c.center[0] + c.radius, c.center[1] + c.radius]);
            }
        }
        for ik in &snap.rig.ik {
            include(ik.target);
        }

        let (view_min, view_span) = if min_x.is_finite() && max_x.is_finite() {
            let span_x = (max_x - min_x).max(canvas[0] * 0.28);
            let span_y = (max_y - min_y).max(canvas[1] * 0.28);
            let margin = span_x.max(span_y) * 0.08;
            let cx = (min_x + max_x) * 0.5;
            let cy = (min_y + max_y) * 0.5;
            let half_w = (span_x * 0.5 + margin).min(canvas[0] * 0.5);
            let half_h = (span_y * 0.5 + margin).min(canvas[1] * 0.5);
            let vx0 = (cx - half_w).clamp(0.0, (canvas[0] - half_w * 2.0).max(0.0));
            let vy0 = (cy - half_h).clamp(0.0, (canvas[1] - half_h * 2.0).max(0.0));
            ([vx0, vy0], [half_w * 2.0, half_h * 2.0])
        } else {
            ([0.0, 0.0], canvas)
        };

        let inner_w = (MAX_W - PAD_PX * 2.0).max(1.0);
        let inner_h = (MAX_H - PAD_PX * 2.0).max(1.0);
        let scale = (inner_w / view_span[0].max(1.0)).min(inner_h / view_span[1].max(1.0));
        let drawn_w = view_span[0] * scale;
        let drawn_h = view_span[1] * scale;
        let box_w = (drawn_w + PAD_PX * 2.0).clamp(180.0, MAX_W);
        let box_h = (drawn_h + PAD_PX * 2.0).clamp(192.0, MAX_H);
        let origin = [(box_w - drawn_w) * 0.5, (box_h - drawn_h) * 0.5];

        Self {
            size: [box_w, box_h],
            origin,
            view_min,
            scale,
            canvas,
        }
    }

    fn screen(self, p: Point) -> Point {
        [
            self.origin[0] + (p[0] - self.view_min[0]) * self.scale,
            self.origin[1] + (p[1] - self.view_min[1]) * self.scale,
        ]
    }

    fn model(self, s: Point) -> Point {
        let mx = (s[0] - self.origin[0]) / self.scale + self.view_min[0];
        let my = (s[1] - self.origin[1]) / self.scale + self.view_min[1];
        [
            mx.clamp(0.0, self.canvas[0].max(0.0)),
            my.clamp(0.0, self.canvas[1].max(0.0)),
        ]
    }
}

pub(super) fn editor(
    t: &Target,
    snap: &SkeletonEditorSnapshot,
    id: usize,
    selected: Signal<usize>,
    collider: Signal<usize>,
    mode: Signal<EditMode>,
    bone_filter: Signal<BoneDisplayFilter>,
) -> View {
    let filter_now = bone_filter.get();
    let frame = DiagramFrame::fit(snap, id, filter_now);
    let dragging = signal(false);
    let cursor = signal(None::<Point>);
    let press = t.clone();
    let finish = t.clone();
    let rig = snap.rig.clone();
    let selected_collider = collider.get().min(rig.colliders.len().saturating_sub(1));
    let mode_now = mode.get();

    let drag_anchor = rig.bones.get(id).and_then(|b| match mode_now {
        EditMode::Head => Some(frame.screen(b.tail)),
        EditMode::Tail => Some(frame.screen(b.head)),
        _ => None,
    });

    let commit = move |p: Point| {
        commit_point(
            &finish,
            &rig,
            id,
            selected_collider,
            mode_now,
            filter_now,
            selected,
            p,
        );
    };
    let release = commit.clone();

    let guide_bounds = Some((frame.screen([0.0, 0.0]), frame.screen(snap.canvas)));
    let skeleton_painter = paint_skeleton(
        snap,
        id,
        selected_collider,
        filter_now,
        |p| frame.screen(p),
        frame.scale,
        DrawConfig {
            compact: true,
            with_halo: false,
        },
        guide_bounds,
    );

    let (summary_top, summary_link) = relationship_summary(snap, id);

    let panel = view()
        .relative()
        .w(px(frame.size[0]))
        .h(px(frame.size[1]))
        .bg(rgb(L2D_BG_CONTROL))
        .rounded(px(6.0))
        .border(px(1.0))
        .border_color(rgb(L2D_BORDER_SOFT))
        .overflow_hidden()
        .cursor_pointer()
        .on_press_down(move |e: &PressEvent| {
            if press.ready() {
                dragging.set(true);
                cursor.set(Some(frame.model([e.position.x.0, e.position.y.0])));
            }
        })
        .on_mouse_move(move |e: &MouseEvent| {
            if !dragging.get() {
                return;
            }
            let p = frame.model([e.position.x.0, e.position.y.0]);
            if e.pressed_button == Some(MouseButton::Left) {
                cursor.set(Some(p));
            } else if e.pressed_button.is_none() {
                dragging.set(false);
                cursor.set(None);
                commit(p);
            }
        })
        .on_mouse_up(move |e: &MouseEvent| {
            if dragging.get() {
                dragging.set(false);
                cursor.set(None);
                release(frame.model([e.position.x.0, e.position.y.0]));
            }
        })
        .child(
            canvas(skeleton_painter)
                .absolute()
                .top(px(0.0))
                .left(px(0.0))
                .w(px(frame.size[0]))
                .h(px(frame.size[1]))
                .pointer_events(PointerEvents::None),
        )
        .child(
            canvas(move || match cursor.get() {
                Some(p) => paint_drag_cursor(frame.screen(p), drag_anchor, true),
                None => Painter::new(),
            })
            .absolute()
            .top(px(0.0))
            .left(px(0.0))
            .w(px(frame.size[0]))
            .h(px(frame.size[1]))
            .pointer_events(PointerEvents::None),
        );

    let filter_bar = view().flex().flex_row().flex_wrap().gap(px(3.0)).children(
        [
            ("全部", BoneDisplayFilter::All),
            ("控制骨", BoneDisplayFilter::Control),
            ("物理骨", BoneDisplayFilter::Physics),
            ("当前分支", BoneDisplayFilter::Branch),
        ]
        .into_iter()
        .map(|(label, f)| {
            l2d_pill_button(
                move || label.into(),
                move || bone_filter.get() == f,
                move || bone_filter.set(f),
            )
            .into_element()
        }),
    );

    view()
        .w_full()
        .flex()
        .flex_col()
        .items_center()
        .gap(px(4.0))
        .child(filter_bar)
        .child(
            view()
                .w_full()
                .flex()
                .flex_col()
                .items_center()
                .gap(px(1.0))
                .child(text(summary_top).text_xs())
                .child(
                    text(summary_link)
                        .text_xs()
                        .text_color(rgb(L2D_TEXT_SECONDARY)),
                ),
        )
        .child(panel)
        .child(legend())
}

fn legend() -> View {
    let swatch = |color: u32, label: &'static str| {
        view()
            .flex()
            .flex_row()
            .items_center()
            .gap(px(3.0))
            .child(
                view()
                    .w(px(7.0))
                    .h(px(7.0))
                    .rounded(px(2.0))
                    .bg(rgb(color)),
            )
            .child(text(label).text_xs().text_color(rgb(L2D_TEXT_SECONDARY)))
    };
    view()
        .flex()
        .flex_row()
        .flex_wrap()
        .items_center()
        .justify_center()
        .gap(px(8.0))
        .child(swatch(0x10b981, "主动驱动"))
        .child(swatch(0x0ea5e9, "普通骨"))
        .child(swatch(0x7c3aed, "物理骨"))
        .child(swatch(0xea580c, "选中"))
}

#[allow(clippy::too_many_arguments)]
pub(super) fn commit_point(
    t: &Target,
    rig: &SkeletonRig,
    id: usize,
    collider: usize,
    mode: EditMode,
    filter: BoneDisplayFilter,
    selected: Signal<usize>,
    p: Point,
) {
    let Some(b) = rig.bones.get(id) else {
        return;
    };
    match mode {
        EditMode::Select => {
            let pick = rig
                .bones
                .iter()
                .enumerate()
                .filter(|(i, _)| bone_visible(rig, *i, id, filter))
                .min_by(|(_, a), (_, b)| {
                    length(sub(p, closest_on_segment(p, a.head, a.tail)))
                        .total_cmp(&length(sub(p, closest_on_segment(p, b.head, b.tail))))
                })
                .or_else(|| {
                    rig.bones.iter().enumerate().min_by(|(_, a), (_, b)| {
                        length(sub(p, closest_on_segment(p, a.head, a.tail)))
                            .total_cmp(&length(sub(p, closest_on_segment(p, b.head, b.tail))))
                    })
                });
            if let Some((i, _)) = pick {
                selected.set(i);
            }
        }
        EditMode::Head => t.edit(SkeletonEdit::Endpoints {
            bone: id,
            head: p,
            tail: b.tail,
        }),
        EditMode::Tail => t.edit(SkeletonEdit::Endpoints {
            bone: id,
            head: b.head,
            tail: p,
        }),
        EditMode::Ik => {
            let chain = rig
                .ik
                .iter()
                .find(|ik| ik.effector == id)
                .map_or(2, |ik| ik.chain_len);
            t.edit(SkeletonEdit::SetIk(IkTarget {
                effector: id,
                target: p,
                chain_len: chain,
            }));
        }
        EditMode::Collider => {
            if let Some(c) = rig.colliders.get(collider).copied() {
                t.edit(SkeletonEdit::SetCollider {
                    index: collider,
                    collider: CircleCollider { center: p, ..c },
                });
            }
        }
        EditMode::Paint => {}
    }
}
