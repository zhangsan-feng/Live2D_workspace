//! Transparent control lattice rendered over the real character viewport.
use super::super::{AppController, WorkbenchSignals};
use super::core::Frame;
use nsh_core::canvas::{LineCap, LineJoin};
use nsh_core::prelude::*;

pub(in crate::main_window) fn overlay(c: AppController, ui: WorkbenchSignals) -> impl IntoElement {
    let size = signal([0.0f32; 2]);
    view()
        .absolute()
        .top(px(0.0))
        .left(px(0.0))
        .right(px(0.0))
        .bottom(px(0.0))
        .overflow_hidden()
        .pointer_events(PointerEvents::None)
        .on_layout(move |b: &Bounds<Points>| {
            let next = [b.size.width.0, b.size.height.0];
            if size.get() != next {
                size.set(next);
            }
        })
        .child(
            canvas(move || {
                let Some(frame) = Frame::read(&c, ui, size.get()) else {
                    return Painter::new();
                };
                let selected = ui.warp_editor.selected.get();
                paint(
                    &frame,
                    selected
                        .filter(|s| {
                            s.model_revision == frame.model_revision
                                && s.node == frame.node
                                && s.grid == frame.grid
                        })
                        .map(|s| s.index),
                )
            })
            .absolute()
            .top(px(0.0))
            .left(px(0.0))
            .w(move || px(size.get()[0]))
            .h(move || px(size.get()[1]))
            .pointer_events(PointerEvents::None),
        )
}

fn paint(frame: &Frame, selected: Option<usize>) -> Painter {
    let [cols, rows] = frame.warp.size;
    let mut p = Painter::new()
        .line_join(LineJoin::Round)
        .line_cap(LineCap::Round);
    for j in 0..rows {
        for i in 0..cols {
            let index = j * cols + i;
            let a = frame.screen_point(index);
            for neighbor in [
                (i + 1 < cols).then_some(index + 1),
                (j + 1 < rows).then_some(index + cols),
            ]
            .into_iter()
            .flatten()
            {
                let b = frame.screen_point(neighbor);
                p = p
                    .begin_path()
                    .move_to(a[0], a[1])
                    .line_to(b[0], b[1])
                    .stroke_color(rgba(0x85858580))
                    .line_width(0.65)
                    .stroke();
            }
        }
    }
    let base_radius = (frame.cell_spacing() * 0.10).clamp(0.7, 1.5);
    // Paint active point last so it remains readable in a small cell.
    for i in (0..frame.warp.offsets.len())
        .filter(|i| Some(*i) != selected)
        .chain(selected.filter(|i| *i < frame.warp.offsets.len()))
    {
        let [x, y] = frame.screen_point(i);
        let active = selected == Some(i);
        if active {
            let radius = (base_radius + 1.7).min(3.5);
            p = p
                .begin_path()
                .arc(x, y, radius + 0.45, 0.0, std::f32::consts::TAU)
                .fill_color(rgba(0x454545bb))
                .fill()
                .begin_path()
                .arc(x, y, radius, 0.0, std::f32::consts::TAU)
                .fill_color(rgb(0xffad39))
                .fill();
        } else {
            p = p
                .begin_path()
                .arc(x, y, base_radius, 0.0, std::f32::consts::TAU)
                .fill_color(rgba(0x858585a6))
                .fill();
        }
    }
    p
}
