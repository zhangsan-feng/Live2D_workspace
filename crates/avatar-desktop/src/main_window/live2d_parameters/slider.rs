//! Continuous parameter slider. All positions are based on the laid-out track width.

use crate::core::AppController;
use crate::main_window::{WorkbenchSignals, widgets::*};
use avatar_core::live2d::Live2DParamDef;
use nsh_core::{geometry::relative, prelude::*};

const KNOB: f32 = 12.0;

fn normalized(def: &Live2DParamDef, value: f32) -> f32 {
    ((value - def.min) / (def.max - def.min)).clamp(0.0, 1.0)
}

fn value_at(def: &Live2DParamDef, x: f32, width: f32) -> Option<f32> {
    if !x.is_finite() || !width.is_finite() || width <= KNOB {
        return None;
    }
    let ratio = ((x - KNOB / 2.0) / (width - KNOB)).clamp(0.0, 1.0);
    Some(def.min + ratio * (def.max - def.min))
}

pub(super) fn parameter_slider(
    controller: AppController,
    ui: WorkbenchSignals,
    def: &'static Live2DParamDef,
) -> impl IntoElement {
    let width = signal(0.0_f32);
    let dragging = signal(false);
    let transaction = signal(None::<avatar_pipeline::core::ParameterEdit>);
    let pending = signal(None::<f32>);
    let last = signal(None::<std::time::Instant>);
    let read = controller.clone();
    let fill = controller.clone();
    let knob = controller.clone();
    let press = controller.clone();
    let drag = controller.clone();
    let release = controller;
    let apply = move |c: &AppController, x: f32| {
        if let Some(value) = value_at(def, x, width.get()) {
            let Some(edit) = transaction.get() else {
                return;
            };
            let value = match def.id {
                "ParamHandLGesture" | "ParamHandRGesture" => value.round(),
                _ => value,
            };
            if !c.update_parameter_edit(edit, def.id, value) {
                return;
            }
            ui.live2d_mode.set(avatar_core::Live2DTrackingMode::Manual);
            match def.id {
                "ParamHandLGesture" => ui.live2d_hand_l.set(value as usize),
                "ParamHandRGesture" => ui.live2d_hand_r.set(value as usize),
                _ => {}
            }
            // Parameter invalidation is delivered by the shared pipeline subscription.
        }
    };
    view()
        .flex()
        .flex_col()
        .w_full()
        .gap(px(3.0))
        .child(
            view()
                .flex()
                .flex_row()
                .w_full()
                .items_center()
                .justify_between()
                .child(text(def.label_zh).text_xs().text_color(rgb(TEXT_PRIMARY)))
                .child(
                    view()
                        .bg(rgb(BG_PRESSED))
                        .rounded(px(3.0))
                        .px(px(5.0))
                        .py(px(2.0))
                        .child(
                            text(move || {
                                let _ = ui.live2d_param_rev.get();
                                let _ = ui.live2d_expr.get();
                                let _ = ui.live2d_vowel.get();
                                let _ = ui.live2d_hand_l.get();
                                let _ = ui.live2d_hand_r.get();
                                let _ = ui.live2d_mode.get();
                                SharedString::from(format!(
                                    "{:.2}",
                                    read.get_studio_live2d_param(def.id)
                                ))
                            })
                            .text_xs()
                            .text_color(rgb(TEXT_SECONDARY)),
                        ),
                ),
        )
        .child(
            view()
                .relative()
                .flex_none()
                .w_full()
                .h(px(20.0))
                .cursor_pointer()
                .on_layout(move |b: &Bounds<Points>| {
                    if width.get() != b.size.width.0 {
                        width.set(b.size.width.0);
                    }
                })
                .on_press_down(move |event: &PressEvent| {
                    dragging.set(true);
                    transaction.set(Some(press.begin_parameter_edit()));
                    pending.set(None);
                    last.set(Some(std::time::Instant::now()));
                    apply(&press, event.position.x.0);
                })
                .on_mouse_move(move |event: &MouseEvent| {
                    if dragging.get() && event.pressed_button == Some(MouseButton::Left) {
                        pending.set(Some(event.position.x.0));
                        if last
                            .get()
                            .is_none_or(|at| at.elapsed() >= std::time::Duration::from_millis(16))
                        {
                            apply(&drag, event.position.x.0);
                            pending.set(None);
                            last.set(Some(std::time::Instant::now()));
                        }
                    } else if dragging.get() && event.pressed_button.is_none() {
                        if let Some(x) = pending.get() {
                            apply(&drag, x);
                        }
                        dragging.set(false);
                        transaction.set(None);
                        pending.set(None);
                    }
                })
                .on_mouse_up(move |_: &MouseEvent| {
                    if let Some(x) = pending.get() {
                        apply(&release, x);
                    }
                    dragging.set(false);
                    transaction.set(None);
                    pending.set(None);
                })
                .child(
                    view()
                        .absolute()
                        .left(px(KNOB / 2.0))
                        .right(px(KNOB / 2.0))
                        .top(px(8.0))
                        .h(px(4.0))
                        .rounded_full()
                        .bg(rgb(BG_PRESSED))
                        .pointer_events(PointerEvents::None)
                        .child(
                            view()
                                .h_full()
                                .rounded_full()
                                .bg(rgb(L2D_ACCENT))
                                .w(move || {
                                    let _ = ui.live2d_param_rev.get();
                                    let _ = ui.live2d_expr.get();
                                    let _ = ui.live2d_vowel.get();
                                    let _ = ui.live2d_hand_l.get();
                                    let _ = ui.live2d_hand_r.get();
                                    let _ = ui.live2d_mode.get();
                                    relative(normalized(def, fill.get_studio_live2d_param(def.id)))
                                }),
                        ),
                )
                .child(
                    view()
                        .absolute()
                        .top(px(4.0))
                        .left(move || {
                            let _ = ui.live2d_param_rev.get();
                            let _ = ui.live2d_expr.get();
                            let _ = ui.live2d_vowel.get();
                            let _ = ui.live2d_hand_l.get();
                            let _ = ui.live2d_hand_r.get();
                            let _ = ui.live2d_mode.get();
                            px(normalized(def, knob.get_studio_live2d_param(def.id))
                                * (width.get() - KNOB).max(0.0))
                        })
                        .w(px(KNOB))
                        .h(px(KNOB))
                        .rounded_full()
                        .bg(rgb(L2D_ACCENT))
                        .border(px(1.0))
                        .border_color(rgb(BG_CHROME))
                        .pointer_events(PointerEvents::None),
                ),
        )
}

#[cfg(test)]
mod tests {
    use super::*;
    use avatar_core::live2d::PARAM_DEFINITIONS;

    #[test]
    fn slider_maps_endpoints_center_and_invalid_geometry() {
        let def = &PARAM_DEFINITIONS[0];
        assert_eq!(value_at(def, 6.0, 112.0), Some(def.min));
        assert_eq!(value_at(def, 106.0, 112.0), Some(def.max));
        assert_eq!(value_at(def, 56.0, 112.0), Some(0.0));
        assert_eq!(value_at(def, 500.0, 112.0), Some(def.max));
        assert_eq!(value_at(def, 0.0, 0.0), None);
    }
}
