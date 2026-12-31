//! Reusable actions: start/end, frame step, play/pause, loop, time seeking.
use super::*;
use avatar_core::Live2DTrackingMode;
pub(super) fn button(
    label: &'static str,
    selected: impl Fn() -> bool + 'static,
    action: impl Fn() + 'static,
) -> View {
    view()
        .flex_none()
        .px(px(6.0))
        .py(px(3.0))
        .rounded(px(4.0))
        .cursor_pointer()
        .bg(move || {
            rgb(if selected() {
                L2D_ACCENT_SOFT
            } else {
                L2D_BG_CONTROL
            })
        })
        .border(px(1.0))
        .border_color(rgb(L2D_BORDER_SOFT))
        .hover(|s| s.bg(rgb(L2D_BG_HOVER)))
        .on_press(action)
        .child(text(label).text_xs().text_color(rgb(L2D_TEXT_PRIMARY)))
}
pub(super) fn refresh(c: &AppController, ui: WorkbenchSignals) {
    if let Some((clock, duration)) = c.node_animation_timeline() {
        ui.node_animation_clock.set(clock);
        ui.node_duration.set(duration);
    }
    if let Some(state) = c.live2d_motion_timeline() {
        ui.motion_timeline.set(state);
        ui.motion_clock.set([state.time, state.duration]);
    }
}
pub(super) fn seek(c: &AppController, ui: WorkbenchSignals, time: f32) {
    if clock(ui).duration <= 0.0 {
        return;
    }
    match ui.timeline_source.get() {
        Source::Nodes => c.seek_node_animation(time),
        Source::Clip => c.seek_live2d_motion(time),
    }
    refresh(c, ui);
}
pub(super) fn controls(c: &AppController, ui: WorkbenchSignals) -> View {
    let mut row = view()
        .flex()
        .flex_row()
        .items_center()
        .gap(px(4.0))
        .flex_wrap();
    for (label, mode) in [("|◀", 0), ("◀", 1), ("▶|", 2), ("⏭", 3)] {
        if mode == 2 {
            let ctrl = c.clone();
            row = row.child(
                view()
                    .flex_none()
                    .px(px(8.0))
                    .py(px(3.0))
                    .rounded(px(4.0))
                    .cursor_pointer()
                    .bg(move || {
                        rgb(if clock(ui).playing {
                            L2D_ACCENT_SOFT
                        } else {
                            L2D_BG_CONTROL
                        })
                    })
                    .on_press(move || {
                        let state = clock(ui);
                        if state.duration <= 0.0 {
                            return;
                        }
                        match ui.timeline_source.get() {
                            Source::Nodes => ctrl.set_node_animation_playing(!state.playing),
                            Source::Clip => {
                                if ui.live2d_mode.get() == Live2DTrackingMode::Demo {
                                    ctrl.toggle_live2d_motion_playing();
                                } else {
                                    ctrl.select_live2d_motion(ui.live2d_motion_idx.get());
                                }
                            }
                        }
                        refresh(&ctrl, ui);
                    })
                    .child(text(move || if clock(ui).playing { "⏸" } else { "▶" }).text_xs()),
            );
        }
        let ctrl = c.clone();
        row = row.child(button(
            label,
            || false,
            move || {
                let state = clock(ui);
                seek(
                    &ctrl,
                    ui,
                    match mode {
                        0 => 0.0,
                        1 => state.time - 1.0 / 30.0,
                        2 => state.time + 1.0 / 30.0,
                        _ => state.duration,
                    },
                );
            },
        ));
    }
    let ctrl = c.clone();
    row.child(button(
        "循环",
        move || clock(ui).looping,
        move || {
            match ui.timeline_source.get() {
                Source::Nodes => ctrl.set_node_animation_looping(!clock(ui).looping),
                Source::Clip => ctrl.toggle_live2d_motion_looping(),
            }
            refresh(&ctrl, ui);
        },
    ))
}
