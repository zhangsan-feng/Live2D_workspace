//! Continuous parameter slider. All positions are based on the laid-out track width.

use crate::core::AppController;
use crate::main_window::{WorkbenchSignals, widgets::*};
use avatar_core::live2d::layer_tree::parameter_shapes::ParameterSpec;
use nsh_core::{element::input, geometry::relative, prelude::*};

const KNOB: f32 = 12.0;

fn normalized(range: [f32; 2], value: f32) -> f32 {
    ((value - range[0]) / (range[1] - range[0])).clamp(0.0, 1.0)
}

fn value_at(range: [f32; 2], x: f32, width: f32) -> Option<f32> {
    if !x.is_finite() || !width.is_finite() || width <= KNOB {
        return None;
    }
    let ratio = ((x - KNOB / 2.0) / (width - KNOB)).clamp(0.0, 1.0);
    Some(range[0] + ratio * (range[1] - range[0]))
}

pub(super) fn parameter_slider(
    controller: AppController,
    ui: WorkbenchSignals,
    def: ParameterSpec,
    keys: Vec<f32>,
) -> impl IntoElement {
    let range = [def.min, def.max];
    let id = def.id.clone();
    let apply_id = id.clone();
    let fill_id = id.clone();
    let knob_id = id.clone();
    let read_id = id.clone();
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
    let numeric = controller.clone();
    let release = controller;
    let draft = signal(None::<String>);
    let apply = move |c: &AppController, x: f32| {
        if let Some(value) = value_at(range, x, width.get()) {
            let Some(edit) = transaction.get() else {
                return;
            };
            let value = match apply_id.as_str() {
                "ParamHandLGesture" | "ParamHandRGesture" => value.round(),
                _ => value,
            };
            if !c.update_parameter_edit(edit, &apply_id, value) {
                return;
            }
            if !ui.live2d_mode.get().is_manual_pose() {
                ui.live2d_mode.set(avatar_core::Live2DTrackingMode::Manual);
            }
            match apply_id.as_str() {
                "ParamHandLGesture" => ui.live2d_hand_l.set(value as usize),
                "ParamHandRGesture" => ui.live2d_hand_r.set(value as usize),
                _ => {}
            }
            // Parameter invalidation is delivered by the shared pipeline subscription.
        }
    };
    let press_apply = apply.clone();
    let drag_apply = apply.clone();
    view()
        .flex()
        .flex_row()
        .items_center()
        .w_full()
        .gap(px(4.0))
        .h(px(24.0))
        .child(
            text(def.name.clone())
                .w(px(88.0))
                .text_xs()
                .truncate()
                .text_color(rgb(TEXT_PRIMARY)),
        )
        .child(
            view()
                .relative()
                .flex_1()
                .min_w(px(30.0))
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
                    press_apply(&press, event.position.x.0);
                })
                .on_mouse_move(move |event: &MouseEvent| {
                    if dragging.get() && event.pressed_button == Some(MouseButton::Left) {
                        pending.set(Some(event.position.x.0));
                        if last
                            .get()
                            .is_none_or(|at| at.elapsed() >= std::time::Duration::from_millis(16))
                        {
                            drag_apply(&drag, event.position.x.0);
                            pending.set(None);
                            last.set(Some(std::time::Instant::now()));
                        }
                    } else if dragging.get() && event.pressed_button.is_none() {
                        if let Some(x) = pending.get() {
                            drag_apply(&drag, x);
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
                                    relative(normalized(
                                        range,
                                        fill.get_studio_live2d_param(&fill_id),
                                    ))
                                }),
                        ),
                )
                .children(keys.into_iter().map(move |key| {
                    view()
                        .absolute()
                        .top(px(6.0))
                        .left(move || {
                            px(
                                normalized(range, key) * (width.get() - KNOB).max(0.0) + KNOB / 2.0
                                    - 3.0,
                            )
                        })
                        .w(px(6.0))
                        .h(px(6.0))
                        .rounded_full()
                        .bg(rgb(0xD79B38))
                        .pointer_events(PointerEvents::None)
                }))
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
                            px(normalized(range, knob.get_studio_live2d_param(&knob_id))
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
        .child(
            input()
                .flex_none()
                .w(px(54.0))
                .h(px(22.0))
                .px(px(3.0))
                .bg(rgb(L2D_BG_CONTROL))
                .rounded(px(3.0))
                .border(px(1.0))
                .border_color(rgb(L2D_BORDER_SOFT))
                .text_xs()
                .text_color(rgb(TEXT_PRIMARY))
                .select_text_on_focus(true)
                .value(move || {
                    let _ = ui.live2d_param_rev.get();
                    let _ = ui.live2d_expr.get();
                    let _ = ui.live2d_vowel.get();
                    let _ = ui.live2d_hand_l.get();
                    let _ = ui.live2d_hand_r.get();
                    let _ = ui.live2d_mode.get();
                    draft
                        .get()
                        .unwrap_or_else(|| format!("{:.2}", read.get_studio_live2d_param(&read_id)))
                })
                .on_change(move |s: &str| draft.set(Some(s.to_owned())))
                .on_blur(move || draft.set(None))
                .on_submit(move |s: &str| {
                    if let Ok(v) = s.trim().parse::<f32>()
                        && v.is_finite()
                    {
                        let mut v = v.clamp(range[0], range[1]);
                        if matches!(id.as_str(), "ParamHandLGesture" | "ParamHandRGesture") {
                            v = v.round();
                        }
                        let edit = numeric.begin_parameter_edit();
                        if numeric.update_parameter_edit(edit, &id, v) {
                            ui.live2d_mode.set(avatar_core::Live2DTrackingMode::Manual);
                            match id.as_str() {
                                "ParamHandLGesture" => ui.live2d_hand_l.set(v as usize),
                                "ParamHandRGesture" => ui.live2d_hand_r.set(v as usize),
                                _ => {}
                            }
                        }
                    }
                    draft.set(None);
                }),
        )
}
