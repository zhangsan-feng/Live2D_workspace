//! Node animation editor shell: selected node, playback, typed tracks and keyframes.
mod tracks;

use super::super::{WorkbenchSignals, live2d_inspector::l2d_pill_button, widgets::*};
use super::tree_view::mini_btn;
use crate::core::AppController;
use avatar_core::live2d::{
    layer_tree::{AnimationTarget, NodeAnimation, NodeId, animation::NodeAnimationEdit},
    motion::{MotionEase, MotionKeyframe},
};
use avatar_pipeline::{LayerTreeEdit, LayerTreeSnapshot};
use nsh_core::prelude::*;

#[derive(Clone, Copy)]
pub(super) struct AnimationUi {
    target: Signal<AnimationTarget>,
    category: Signal<usize>,
    page: Signal<usize>,
    status: Signal<SharedString>,
}
impl AnimationUi {
    pub(super) fn select_vertex(self, target: AnimationTarget) {
        self.category.set(2);
        self.page.set(0);
        self.target.set(target);
    }
    pub fn new() -> Self {
        Self {
            target: signal(AnimationTarget::TranslateX),
            category: signal(0),
            page: signal(0),
            status: signal(SharedString::from("")),
        }
    }
}
fn edit(
    c: &AppController,
    ui: WorkbenchSignals,
    state: AnimationUi,
    node: NodeId,
    edit: NodeAnimationEdit,
) {
    match c.edit_layer_tree(LayerTreeEdit::Animate { node, edit }) {
        Ok(_) => {
            state.status.set(SharedString::from(""));
            ui.layer_revision.update(|n| *n = n.wrapping_add(1));
        }
        Err(e) => state.status.set(SharedString::from(e)),
    }
}
fn button(label: impl Into<SharedString>, active: bool, action: impl Fn() + 'static) -> View {
    let label = label.into();
    l2d_pill_button(move || label.clone(), move || active, action)
}

pub(super) fn panel(
    c: &AppController,
    ui: WorkbenchSignals,
    state: AnimationUi,
    snap: &LayerTreeSnapshot,
    node: NodeId,
) -> View {
    let Some(n) = snap.tree.node(node) else {
        return view();
    };
    let mut card = view().flex().flex_col().gap(px(4.0)).child(
        text(move || state.status.get())
            .text_xs()
            .text_color(rgb(L2D_TEXT_SECONDARY)),
    );
    let Some(anim) = n.capabilities.animation.clone() else {
        let ctrl = c.clone();
        return card.child(button("添加动画能力", false, move || {
            edit(
                &ctrl,
                ui,
                state,
                node,
                NodeAnimationEdit::Replace(Some(NodeAnimation::default())),
            )
        }));
    };
    let enabled = anim.enabled;
    let looping = anim.looping;
    let weight = anim.weight;
    let duration = anim.duration;
    let a = c.clone();
    let b = c.clone();
    let d = c.clone();
    let e = c.clone();
    let f = c.clone();
    let g = c.clone();
    let max_key = anim
        .tracks
        .iter()
        .flat_map(|t| &t.keys)
        .map(|k| k.t)
        .fold(0.0f32, f32::max);
    card = card.child(
        view()
            .flex()
            .flex_row()
            .flex_wrap()
            .gap(px(4.0))
            .child(button(
                if enabled { "启用" } else { "禁用" },
                enabled,
                move || {
                    edit(
                        &a,
                        ui,
                        state,
                        node,
                        NodeAnimationEdit::SetOptions {
                            enabled: !enabled,
                            duration,
                            looping,
                            weight,
                        },
                    )
                },
            ))
            .child(button("局部循环", looping, move || {
                edit(
                    &b,
                    ui,
                    state,
                    node,
                    NodeAnimationEdit::SetOptions {
                        enabled,
                        duration,
                        looping: !looping,
                        weight,
                    },
                )
            }))
            .child(mini_btn("时长−", move || {
                edit(
                    &d,
                    ui,
                    state,
                    node,
                    NodeAnimationEdit::SetOptions {
                        enabled,
                        duration: (duration - 1.0).max(max_key).max(0.1),
                        looping,
                        weight,
                    },
                )
            }))
            .child(
                text(SharedString::from(format!("{duration:.2}s")))
                    .text_xs()
                    .text_color(rgb(L2D_TEXT_SECONDARY)),
            )
            .child(mini_btn("时长+", move || {
                edit(
                    &e,
                    ui,
                    state,
                    node,
                    NodeAnimationEdit::SetOptions {
                        enabled,
                        duration: (duration + 1.0).min(600.0),
                        looping,
                        weight,
                    },
                )
            }))
            .child(mini_btn("权重−", move || {
                edit(
                    &f,
                    ui,
                    state,
                    node,
                    NodeAnimationEdit::SetOptions {
                        enabled,
                        duration,
                        looping,
                        weight: (weight - 0.1).max(0.0),
                    },
                )
            }))
            .child(
                text(SharedString::from(format!("{:.0}%", weight * 100.0)))
                    .text_xs()
                    .text_color(rgb(L2D_TEXT_SECONDARY)),
            )
            .child(mini_btn("权重+", move || {
                edit(
                    &g,
                    ui,
                    state,
                    node,
                    NodeAnimationEdit::SetOptions {
                        enabled,
                        duration,
                        looping,
                        weight: (weight + 0.1).min(1.0),
                    },
                )
            })),
    );
    card = card.child(tracks::picker(state, snap, node));
    let target = tracks::selected_target(state, n);
    let selected = anim.track(&target);
    let target_name = tracks::label(&target);
    let ctrl = c.clone();
    let target_value = target.clone();
    let anim_value = anim.clone();
    card = card.child(
        view()
            .flex()
            .flex_row()
            .items_center()
            .justify_between()
            .child(
                text(SharedString::from(target_name))
                    .text_xs()
                    .text_color(rgb(L2D_TEXT_PRIMARY)),
            )
            .child(
                text(move || {
                    let clock = ui.node_animation_clock.get();
                    let time = local_time(&anim_value, clock.time);
                    let v = anim_value
                        .track(&target_value)
                        .and_then(|t| t.sample(time))
                        .unwrap_or_else(|| neutral(&ctrl, &target_value));
                    SharedString::from(format!("{v:.3}"))
                })
                .text_xs()
                .text_color(rgb(L2D_ACCENT_TEXT)),
            ),
    );
    let (step, lo, hi) = tracks::range(&target, n, snap);
    let mut actions = view().flex().flex_row().flex_wrap().gap(px(4.0));
    for (label, increment) in [
        ("−−", -step * 5.0),
        ("−", -step),
        ("+", step),
        ("++", step * 5.0),
    ] {
        let c = c.clone();
        let a = anim.clone();
        let t = target.clone();
        actions = actions.child(mini_btn(label, move || {
            write_key(&c, ui, state, node, &a, &t, lo, hi, Some(increment), None)
        }));
    }
    let add = c.clone();
    let at = target.clone();
    let aa = anim.clone();
    let remove = c.clone();
    let rt = target.clone();
    let ra = anim.clone();
    let drop_track = c.clone();
    let dt = target.clone();
    card = card.child(
        actions
            .child(mini_btn("插入关键帧", move || {
                write_key(&add, ui, state, node, &aa, &at, lo, hi, None, None)
            }))
            .child(mini_btn("删除当前帧", move || {
                let time = local_time(&ra, remove.node_animation_playback().time);
                let time = ra
                    .track(&rt)
                    .and_then(|t| t.keys.iter().find(|k| (k.t - time).abs() < 1.0 / 60.0))
                    .map_or(time, |k| k.t);
                edit(
                    &remove,
                    ui,
                    state,
                    node,
                    NodeAnimationEdit::RemoveKey {
                        target: rt.clone(),
                        time,
                    },
                );
            }))
            .child(mini_btn("删除轨道", move || {
                edit(
                    &drop_track,
                    ui,
                    state,
                    node,
                    NodeAnimationEdit::RemoveTrack { target: dt.clone() },
                )
            })),
    );
    let mut ease_row = view().flex().flex_row().flex_wrap().gap(px(4.0));
    if !target.discrete() {
        for (name, ease) in [
            ("线性", MotionEase::Linear),
            ("阶跃", MotionEase::Step),
            ("平滑", MotionEase::Smooth),
            ("缓入", MotionEase::EaseIn),
            ("缓出", MotionEase::EaseOut),
            ("缓入出", MotionEase::EaseInOut),
            ("回弹", MotionEase::Overshoot),
        ] {
            let c = c.clone();
            let a = anim.clone();
            let t = target.clone();
            ease_row = ease_row.child(button(name, false, move || {
                write_key(&c, ui, state, node, &a, &t, lo, hi, None, Some(ease))
            }));
        }
    }
    card = card.child(ease_row);
    if let Some(track) = selected {
        let mut keys = view().flex().flex_row().flex_wrap().gap(px(4.0));
        for key in &track.keys {
            let c = c.clone();
            let time = key.t;
            keys = keys.child(button(
                format!("{:.2}s · {:.2}", key.t, key.v),
                false,
                move || {
                    c.seek_node_animation(time);
                    ui.node_animation_clock.set(c.node_animation_playback());
                },
            ));
        }
        card = card
            .child(
                text("关键帧（点击定位）")
                    .text_xs()
                    .text_color(rgb(L2D_TEXT_MUTED)),
            )
            .child(keys);
    }
    let mut list = view().flex().flex_row().flex_wrap().gap(px(4.0));
    for track in &anim.tracks {
        let t = track.target.clone();
        list = list.child(button(
            format!("{} · {}", tracks::label(&t), track.keys.len()),
            target == t,
            move || state.target.set(t.clone()),
        ));
    }
    let remove = c.clone();
    card.child(text("已建轨道").text_xs().text_color(rgb(L2D_TEXT_MUTED)))
        .child(list)
        .child(mini_btn("移除动画能力", move || {
            edit(&remove, ui, state, node, NodeAnimationEdit::Replace(None))
        }))
}

fn local_time(anim: &NodeAnimation, time: f32) -> f32 {
    let t = if anim.looping && time > anim.duration {
        time.rem_euclid(anim.duration)
    } else {
        time.min(anim.duration)
    };
    ((t * 30.0).round() / 30.0).clamp(0.0, anim.duration)
}
fn neutral(c: &AppController, target: &AnimationTarget) -> f32 {
    if let AnimationTarget::Parameter(id) = target {
        c.get_studio_live2d_param(id)
    } else {
        target.neutral()
    }
}
#[allow(clippy::too_many_arguments)]
fn write_key(
    c: &AppController,
    ui: WorkbenchSignals,
    state: AnimationUi,
    node: NodeId,
    anim: &NodeAnimation,
    target: &AnimationTarget,
    lo: f32,
    hi: f32,
    increment: Option<f32>,
    ease: Option<MotionEase>,
) {
    let clock = c.node_animation_playback();
    let time = local_time(anim, clock.time);
    let old = anim.track(target);
    let existing = old.and_then(|t| t.keys.iter().find(|k| (k.t - time).abs() < 0.0001));
    let v = old
        .and_then(|t| t.sample(time))
        .unwrap_or_else(|| neutral(c, target));
    let value = (v + increment.unwrap_or(0.0)).clamp(lo, hi);
    c.set_node_animation_playing(false);
    edit(
        c,
        ui,
        state,
        node,
        NodeAnimationEdit::SetKey {
            target: target.clone(),
            key: MotionKeyframe {
                t: time,
                v: target.sanitize(value),
                ease: ease
                    .or(existing.map(|k| k.ease))
                    .unwrap_or(MotionEase::Smooth),
                bezier: if ease.is_some() {
                    None
                } else {
                    existing.and_then(|k| k.bezier)
                },
            },
        },
    );
}
