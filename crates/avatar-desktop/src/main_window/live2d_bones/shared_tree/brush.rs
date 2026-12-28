//! Layer UV heatmap and continuous brush strokes. Only release dispatches one bounded command.
use super::super::super::{
    live2d_inspector::{l2d_card, l2d_pill_button},
    widgets::*,
};
use super::super::SkeletonUiSignals;
use super::ui::{EditMode, Target};
use avatar_core::live2d::skeleton2d::Point;
use avatar_core::live2d::skeleton2d::*;
use avatar_pipeline::SkeletonEdit;
use nsh_core::prelude::*;

pub(super) fn editor(
    t: &Target,
    layer: &str,
    bone: usize,
    skin: &LayerSkin,
    radius: Signal<f32>,
    strength: Signal<f32>,
    erase: Signal<bool>,
    ui: SkeletonUiSignals,
) -> View {
    let map_view = surface(
        t,
        layer,
        bone,
        skin,
        [176., 176.],
        radius,
        strength,
        erase,
        false,
    );
    l2d_card("权重笔刷（图层 UV）")
        .child(text(format!("骨骼 {} · 红色表示影响强度", bone + 1)).text_xs())
        .child(
            view()
                .flex()
                .flex_row()
                .gap(px(3.))
                .child(l2d_pill_button(
                    || "增权".into(),
                    move || !erase.get(),
                    move || erase.set(false),
                ))
                .child(l2d_pill_button(
                    || "减权".into(),
                    move || erase.get(),
                    move || erase.set(true),
                )),
        )
        .child(brush_setting("半径", radius, 0.05, 0.05, 1.0))
        .child(brush_setting("强度", strength, 0.1, 0.1, 1.0))
        .child(l2d_pill_button(
            || "主视角绘制".into(),
            move || ui.viewport.get() && ui.mode.get() == EditMode::Paint,
            move || {
                ui.viewport.set(true);
                ui.mode.set(EditMode::Paint);
            },
        ))
        .child(view().w_full().items_center().child(map_view))
        .child(
            text("按住拖动绘制，松手后台提交。笔刷采样到实际网格顶点，每顶点最多四个骨骼影响。")
                .text_xs()
                .text_color(rgb(L2D_TEXT_SECONDARY)),
        )
}

pub(super) fn surface(
    t: &Target,
    layer: &str,
    bone: usize,
    skin: &LayerSkin,
    size: [f32; 2],
    radius: Signal<f32>,
    strength: Signal<f32>,
    erase: Signal<bool>,
    overlay: bool,
) -> View {
    let stroke = signal(Vec::<Point>::new());
    let dragging = signal(false);
    let cursor = signal(None::<Point>);
    let map = move |x: f32, y: f32| [(x / size[0]).clamp(0., 1.), (y / size[1]).clamp(0., 1.)];
    let press = t.clone();
    let target = t.clone();
    let layer = layer.to_owned();
    let r = radius.get();
    let gain = strength.get() * if erase.get() { -1. } else { 1. };
    let finish = move |p: Point| {
        if !dragging.get() {
            return;
        }
        dragging.set(false);
        cursor.set(None);
        append(stroke, p);
        let points = stroke.get();
        stroke.set(vec![]);
        if !points.is_empty() {
            target.edit(SkeletonEdit::Paint {
                layer: layer.clone(),
                bone,
                stroke: points,
                radius: r,
                strength: gain,
            });
        }
    };
    let release = finish.clone();
    let leave = finish.clone();
    let mut map_view = view()
        .relative()
        .w(px(size[0]))
        .h(px(size[1]))
        .rounded(px(3.0))
        .overflow_hidden()
        .cursor_pointer()
        .on_press_down(move |e: &PressEvent| {
            if press.ready() {
                let p = map(e.position.x.0, e.position.y.0);
                dragging.set(true);
                stroke.set(vec![p]);
                cursor.set(Some(p));
            }
        })
        .on_mouse_move(move |e: &MouseEvent| {
            let p = map(e.position.x.0, e.position.y.0);
            if dragging.get() && e.pressed_button == Some(MouseButton::Left) {
                append(stroke, p);
                cursor.set(Some(p));
            } else if dragging.get() && e.pressed_button.is_none() {
                finish(p);
            }
        })
        .on_mouse_up(move |e: &MouseEvent| release(map(e.position.x.0, e.position.y.0)))
        .on_mouse_leave(move |_: &MouseEvent| {
            if dragging.get() {
                if let Some(p) = cursor.get() {
                    leave(p);
                }
            }
        });
    map_view = if overlay {
        map_view.border(px(1.)).border_color(rgb(0xffb14b))
    } else {
        map_view.bg(rgb(L2D_BG_CONTROL))
    };
    let cell = size.map(|s| s / PAINT_GRID as f32);
    for i in 0..PAINT_GRID * PAINT_GRID {
        let w = skin.weight(i, bone);
        let color = 0x242846 + (((w * 205.) as u32) << 16);
        let dot = if overlay {
            cell[0].min(cell[1]).clamp(1., 6.)
        } else {
            0.
        };
        let [cw, ch] = if overlay {
            [dot, dot]
        } else {
            cell.map(|v| (v - 0.5).max(0.5))
        };
        map_view = map_view.child(
            view()
                .absolute()
                .left(px((i % PAINT_GRID) as f32 * cell[0] + (cell[0] - cw) * 0.5))
                .top(px((i / PAINT_GRID) as f32 * cell[1] + (cell[1] - ch) * 0.5))
                .w(px(cw))
                .h(px(ch))
                .bg(rgb(color))
                .pointer_events(PointerEvents::None),
        );
    }
    map_view = map_view.child(dynamic(move || {
        cursor
            .get()
            .map(|p| {
                let [rx, ry] = size.map(|s| s * r);
                view()
                    .absolute()
                    .left(px(p[0] * size[0] - rx))
                    .top(px(p[1] * size[1] - ry))
                    .w(px(rx * 2.))
                    .h(px(ry * 2.))
                    .rounded_full()
                    .border(px(1.))
                    .border_color(rgb(0xffffff))
                    .pointer_events(PointerEvents::None)
                    .into_element()
            })
            .into_iter()
            .collect::<Vec<_>>()
    }));
    map_view
}

fn append(stroke: Signal<Vec<Point>>, p: Point) {
    stroke.update(|v| {
        if v.last().is_some_and(|last| length(sub(*last, p)) < 0.006) {
            return;
        }
        if v.len() >= MAX_STROKE_POINTS {
            *v = v.iter().step_by(2).copied().collect();
        }
        v.push(p);
    });
}
fn brush_setting(label: &str, value: Signal<f32>, step: f32, min: f32, max: f32) -> View {
    view()
        .flex()
        .flex_row()
        .items_center()
        .justify_between()
        .child(text(format!("{} {:.0}%", label, value.get() * 100.)).text_xs())
        .child(
            view()
                .flex()
                .flex_row()
                .gap(px(3.))
                .child(l2d_pill_button(
                    || "−".into(),
                    || false,
                    move || value.update(|v| *v = (*v - step).max(min)),
                ))
                .child(l2d_pill_button(
                    || "+".into(),
                    || false,
                    move || value.update(|v| *v = (*v + step).min(max)),
                )),
        )
}
