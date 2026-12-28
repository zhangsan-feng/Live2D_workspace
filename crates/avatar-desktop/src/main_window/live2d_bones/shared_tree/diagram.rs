//! Lightweight skeleton canvas. Drag gestures are local until release.
use super::super::super::widgets::*;
use super::ui::{EditMode, Target};
use avatar_core::live2d::skeleton2d::Point;
use avatar_core::live2d::skeleton2d::*;
use avatar_pipeline::{SkeletonEdit, SkeletonEditorSnapshot};
use nsh_core::prelude::*;

pub(super) fn editor(
    t: &Target,
    snap: &SkeletonEditorSnapshot,
    id: usize,
    selected: Signal<usize>,
    collider: Signal<usize>,
    mode: Signal<EditMode>,
) -> View {
    let scale = 190.0 / snap.canvas[0].max(snap.canvas[1]);
    let size = mul(snap.canvas, scale);
    let dragging = signal(false);
    let cursor = signal(None::<Point>);
    let press = t.clone();
    let finish = t.clone();
    let rig = snap.rig.clone();
    let selected_collider = collider.get().min(rig.colliders.len().saturating_sub(1));
    let mode_now = mode.get();
    let map = move |x: f32, y: f32| [x.clamp(0.0, size[0]) / scale, y.clamp(0.0, size[1]) / scale];
    let commit = move |p: Point| {
        commit_point(&finish, &rig, id, selected_collider, mode_now, selected, p);
    };
    let release = commit.clone();
    let mut panel = view()
        .relative()
        .w(px(size[0]))
        .h(px(size[1]))
        .bg(rgb(L2D_BG_CONTROL))
        .rounded(px(4.0))
        .border(px(1.0))
        .border_color(rgb(L2D_BORDER_SOFT))
        .cursor_pointer()
        .on_press_down(move |e: &PressEvent| {
            if press.ready() {
                dragging.set(true);
                cursor.set(Some(map(e.position.x.0, e.position.y.0)));
            }
        })
        .on_mouse_move(move |e: &MouseEvent| {
            if !dragging.get() {
                return;
            }
            let p = map(e.position.x.0, e.position.y.0);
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
                release(map(e.position.x.0, e.position.y.0));
            }
        });
    for (i, b) in snap.rig.bones.iter().enumerate() {
        let color = if i == id { 0xffb14b } else { 0x778399 };
        panel = segment(panel, b.head, b.tail, scale, color);
    }
    for (i, b) in snap.pose.iter().enumerate() {
        panel = segment(
            panel,
            b.head,
            b.tail,
            scale,
            if i == id { 0x65df96 } else { 0x32966b },
        );
    }
    for (i, c) in snap.rig.colliders.iter().enumerate() {
        let p = mul(c.center, scale);
        let r = c.radius * scale;
        panel = panel.child(
            view()
                .absolute()
                .left(px(p[0] - r))
                .top(px(p[1] - r))
                .w(px(r * 2.))
                .h(px(r * 2.))
                .rounded(px(r))
                .border(px(1.))
                .border_color(rgb(if i == selected_collider {
                    0xffb14b
                } else {
                    0x579de0
                }))
                .pointer_events(PointerEvents::None),
        );
    }
    for ik in &snap.rig.ik {
        let p = mul(ik.target, scale);
        panel = panel.child(
            view()
                .absolute()
                .left(px(p[0] - 5.))
                .top(px(p[1] - 5.))
                .w(px(10.))
                .h(px(10.))
                .border(px(2.))
                .border_color(rgb(0x65df96))
                .rounded(px(5.))
                .pointer_events(PointerEvents::None),
        );
    }
    panel = panel.child(dynamic(move || {
        cursor
            .get()
            .map(|p| {
                let p = mul(p, scale);
                view()
                    .absolute()
                    .left(px(p[0] - 4.))
                    .top(px(p[1] - 4.))
                    .w(px(8.))
                    .h(px(8.))
                    .rounded(px(4.))
                    .bg(rgb(0xffffff))
                    .pointer_events(PointerEvents::None)
                    .into_element()
            })
            .into_iter()
            .collect::<Vec<_>>()
    }));
    view().w_full().items_center().child(panel)
}

pub(super) fn commit_point(
    t: &Target,
    rig: &SkeletonRig,
    id: usize,
    collider: usize,
    mode: EditMode,
    selected: Signal<usize>,
    p: Point,
) {
    let Some(b) = rig.bones.get(id) else {
        return;
    };
    match mode {
        EditMode::Select => {
            if let Some((i, _)) = rig.bones.iter().enumerate().min_by(|(_, a), (_, b)| {
                length(sub(p, closest_on_segment(p, a.head, a.tail)))
                    .total_cmp(&length(sub(p, closest_on_segment(p, b.head, b.tail))))
            }) {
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

pub(super) fn segment(mut v: View, a: Point, b: Point, scale: f32, color: u32) -> View {
    let a = mul(a, scale);
    let b = mul(b, scale);
    // A bounded number of small markers avoids hundreds of layout nodes per long bone.
    let count = (length(sub(a, b)) / 5.).ceil().clamp(1., 12.) as usize;
    for i in 0..=count {
        let p = add(a, mul(sub(b, a), i as f32 / count as f32));
        let r = if i == 0 || i == count { 3.5 } else { 1.5 };
        v = v.child(
            view()
                .absolute()
                .left(px(p[0] - r))
                .top(px(p[1] - r))
                .w(px(r * 2.))
                .h(px(r * 2.))
                .rounded(px(r))
                .bg(rgb(color))
                .pointer_events(PointerEvents::None),
        );
    }
    v
}
