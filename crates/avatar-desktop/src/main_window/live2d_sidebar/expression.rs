//! Collapsible Expressions card matching the official LangCore left dock:
//! 2x4 expression grid, 6-key AIUEO mouth row, and expandable extras (more expressions, hands, FX).

use avatar_core::live2d::{EXPRESSION_FX_PRESETS, EXPRESSION_PRESETS, VOWEL_PRESETS};
use nsh_core::prelude::*;

use crate::{
    core::AppController,
    main_window::{WorkbenchSignals, widgets::*},
};

const HAND_LABELS: [&str; 5] = ["放松", "张开", "指向", "握拳", "比耶"];

pub(super) fn expression_card(controller: AppController, ui: WorkbenchSignals) -> impl IntoElement {
    let expanded_ctrl = controller;
    let more_open = signal(false);

    view()
        .flex()
        .flex_col()
        .flex_none()
        .w_full()
        .child(when(
            move || ui.live2d_expressions_open.get(),
            move || expanded_card(expanded_ctrl.clone(), ui, more_open),
        ))
        .child(when(
            move || !ui.live2d_expressions_open.get(),
            move || collapsed_card(ui),
        ))
}

fn collapsed_card(ui: WorkbenchSignals) -> impl IntoElement {
    view()
        .flex()
        .flex_row()
        .flex_none()
        .w_full()
        .h(px(42.0))
        .px(px(12.0))
        .gap(px(8.0))
        .items_center()
        .rounded(px(L2D_CARD_RADIUS))
        .bg(rgb(L2D_BG_CONTROL))
        .border(px(1.0))
        .border_color(rgb(L2D_BORDER))
        .cursor_pointer()
        .hover(|s| s.bg(rgb(L2D_BG_HOVER)))
        .on_press(move || ui.live2d_expressions_open.set(true))
        .child(
            text("☺")
                .text_sm()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(rgb(L2D_ACCENT)),
        )
        .child(
            text("表情")
                .text_xs()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(rgb(L2D_TEXT_PRIMARY)),
        )
        .child(
            text(move || {
                let current = ui.live2d_expr.get();
                let label = EXPRESSION_PRESETS
                    .iter()
                    .find(|p| p.id == current.as_ref())
                    .map(|p| p.label_zh)
                    .unwrap_or("默认");
                SharedString::from(label)
            })
            .text_xs()
            .truncate()
            .text_color(rgb(L2D_TEXT_MUTED)),
        )
        .child(view().flex_1().min_w(px(0.0)))
        .child(text("⌄").text_xs().text_color(rgb(L2D_TEXT_MUTED)))
}

fn expanded_card(
    controller: AppController,
    ui: WorkbenchSignals,
    more_open: Signal<bool>,
) -> impl IntoElement {
    let expr_ctrl = controller.clone();
    let vowel_ctrl = controller.clone();
    let extras_ctrl = controller;

    view()
        .flex()
        .flex_col()
        .flex_none()
        .w_full()
        .p(px(12.0))
        .gap(px(9.0))
        .rounded(px(L2D_CARD_RADIUS))
        .bg(rgb(L2D_BG_CONTROL))
        .border(px(1.0))
        .border_color(rgb(L2D_BORDER))
        // Card header: ☺ 表情  ⌃
        .child(
            view()
                .flex()
                .flex_row()
                .w_full()
                .items_center()
                .justify_between()
                .child(
                    view()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap(px(6.0))
                        .child(
                            text("☺")
                                .text_sm()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(rgb(L2D_ACCENT)),
                        )
                        .child(
                            text("表情")
                                .text_xs()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(rgb(L2D_TEXT_PRIMARY)),
                        ),
                )
                .child(
                    view()
                        .flex()
                        .w(px(22.0))
                        .h(px(22.0))
                        .rounded(px(L2D_PILL_RADIUS))
                        .items_center()
                        .justify_center()
                        .cursor_pointer()
                        .hover(|s| s.bg(rgb(L2D_BG_HOVER)))
                        .on_press(move || ui.live2d_expressions_open.set(false))
                        .child(text("⌃").text_xs().text_color(rgb(L2D_TEXT_MUTED))),
                ),
        )
        // Primary 2x4 expression grid
        .child(
            view()
                .grid()
                .grid_cols(2)
                .w_full()
                .gap(px(6.0))
                .children(EXPRESSION_PRESETS.iter().take(8).map(|preset| {
                    let c = expr_ctrl.clone();
                    let id = preset.id;
                    let label = preset.label_zh;
                    expr_button(
                        label,
                        move || ui.live2d_expr.get().as_ref() == id,
                        move || {
                            c.apply_live2d_expression(id);
                            ui.live2d_expr.set(SharedString::from(id));
                            ui.live2d_vowel.set(SharedString::from("REST"));
                        },
                    )
                    .into_element()
                })),
        )
        // AIUEO mouth shape row
        .child(
            view()
                .flex()
                .flex_col()
                .w_full()
                .pt(px(8.0))
                .gap(px(6.0))
                .border_t(px(1.0))
                .border_color(rgb(L2D_SEPARATOR))
                .child(
                    text("口型")
                        .text_xs()
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(rgb(L2D_TEXT_MUTED)),
                )
                .child(
                    view()
                        .flex()
                        .flex_row()
                        .w_full()
                        .gap(px(4.0))
                        .children(VOWEL_PRESETS.iter().map(|preset| {
                            let c = vowel_ctrl.clone();
                            let id = preset.id;
                            let label = preset.label;
                            vowel_button(
                                label,
                                move || ui.live2d_vowel.get().as_ref() == id,
                                move || {
                                    c.apply_live2d_vowel(id);
                                    ui.live2d_vowel.set(SharedString::from(id));
                                },
                            )
                            .into_element()
                        })),
                ),
        )
        // Compact footer row (mirrors official bottom action row) toggling extra expressions, hands & FX
        .child(
            view()
                .flex()
                .flex_col()
                .w_full()
                .pt(px(8.0))
                .gap(px(8.0))
                .border_t(px(1.0))
                .border_color(rgb(L2D_SEPARATOR))
                .child(
                    view()
                        .flex()
                        .flex_row()
                        .w_full()
                        .items_center()
                        .justify_between()
                        .gap(px(6.0))
                        .child(
                            text("更多表情 · 手势 · 特效")
                                .text_xs()
                                .font_weight(FontWeight::MEDIUM)
                                .truncate()
                                .text_color(rgb(L2D_TEXT_MUTED)),
                        )
                        .child(
                            view()
                                .flex()
                                .flex_none()
                                .h(px(26.0))
                                .px(px(10.0))
                                .items_center()
                                .justify_center()
                                .rounded(px(L2D_PILL_RADIUS))
                                .cursor_pointer()
                                .bg(move || {
                                    rgb(if more_open.get() {
                                        L2D_SECONDARY_SOFT
                                    } else {
                                        L2D_ACCENT_SOFT
                                    })
                                })
                                .hover(|s| s.bg(rgb(L2D_BG_HOVER)))
                                .on_press(move || more_open.update(|v| *v = !*v))
                                .child(
                                    text(move || {
                                        SharedString::from(if more_open.get() {
                                            "收起 ⌃"
                                        } else {
                                            "展开 ⌄"
                                        })
                                    })
                                    .text_xs()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(move || {
                                        rgb(if more_open.get() {
                                            L2D_SECONDARY_TEXT
                                        } else {
                                            L2D_ACCENT_TEXT
                                        })
                                    }),
                                ),
                        ),
                )
                .child(when(
                    move || more_open.get(),
                    move || extra_controls(extras_ctrl.clone(), ui),
                )),
        )
}

fn extra_controls(controller: AppController, ui: WorkbenchSignals) -> impl IntoElement {
    let more_ctrl = controller.clone();
    let hand_ctrl = controller.clone();
    let fx_ctrl = controller;

    scroll().w_full().max_h(px(210.0)).child(
        view()
            .flex()
            .flex_col()
            .w_full()
            .gap(px(8.0))
            .child(
                view()
                    .grid()
                    .grid_cols(2)
                    .w_full()
                    .gap(px(5.0))
                    .children(EXPRESSION_PRESETS.iter().skip(8).map(move |preset| {
                        let c = more_ctrl.clone();
                        let id = preset.id;
                        expr_button(
                            preset.label_zh,
                            move || ui.live2d_expr.get().as_ref() == id,
                            move || {
                                c.apply_live2d_expression(id);
                                ui.live2d_expr.set(SharedString::from(id));
                                ui.live2d_vowel.set(SharedString::from("REST"));
                            },
                        )
                    })),
            )
            .child(
                view()
                    .flex()
                    .flex_col()
                    .w_full()
                    .pt(px(6.0))
                    .gap(px(6.0))
                    .border_t(px(1.0))
                    .border_color(rgb(L2D_SEPARATOR))
                    .child(
                        text("手势")
                            .text_xs()
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(rgb(L2D_TEXT_MUTED)),
                    )
                    .child(hand_gesture_row("右手", false, hand_ctrl.clone(), ui))
                    .child(hand_gesture_row("左手", true, hand_ctrl, ui)),
            )
            .child(
                view()
                    .flex()
                    .flex_col()
                    .w_full()
                    .pt(px(6.0))
                    .gap(px(6.0))
                    .border_t(px(1.0))
                    .border_color(rgb(L2D_SEPARATOR))
                    .child(
                        text("表情特效")
                            .text_xs()
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(rgb(L2D_TEXT_MUTED)),
                    )
                    .child(view().grid().grid_cols(2).w_full().gap(px(5.0)).children(
                        EXPRESSION_FX_PRESETS.iter().map(|fx| {
                            let c = fx_ctrl.clone();
                            let check_c = fx_ctrl.clone();
                            let id = fx.id;
                            let label = fx.label_zh;
                            expr_button(
                                label,
                                move || {
                                    let _ = ui.live2d_fx_rev.get();
                                    check_c.is_live2d_fx_active(id)
                                },
                                move || {
                                    c.toggle_live2d_fx(id);
                                    ui.live2d_fx_rev.update(|n| *n = n.wrapping_add(1));
                                },
                            )
                            .into_element()
                        }),
                    )),
            ),
    )
}

fn expr_button(
    label: &'static str,
    selected: impl Fn() -> bool + Clone + 'static,
    on_click: impl Fn() + 'static,
) -> View {
    let sel_bg = selected.clone();
    let sel_border = selected.clone();
    let sel_text = selected;

    view()
        .flex()
        .w_full()
        .h(px(30.0))
        .px(px(8.0))
        .rounded(px(L2D_CONTROL_RADIUS))
        .border(px(1.0))
        .items_center()
        .justify_center()
        .cursor_pointer()
        .bg(move || {
            rgb(if sel_bg() {
                L2D_ACCENT_SOFT
            } else {
                L2D_BG_PILL
            })
        })
        .border_color(move || {
            rgb(if sel_border() {
                L2D_ACCENT_BORDER
            } else {
                L2D_BORDER_SOFT
            })
        })
        .hover(|s| s.bg(rgb(L2D_BG_HOVER)))
        .on_press(move || on_click())
        .child(
            text(label)
                .text_xs()
                .font_weight(FontWeight::MEDIUM)
                .truncate()
                .text_color(move || {
                    rgb(if sel_text() {
                        L2D_ACCENT_TEXT
                    } else {
                        L2D_TEXT_PRIMARY
                    })
                }),
        )
}

fn vowel_button(
    label: &'static str,
    selected: impl Fn() -> bool + Clone + 'static,
    on_click: impl Fn() + 'static,
) -> View {
    let sel_bg = selected.clone();
    let sel_border = selected.clone();
    let sel_text = selected;

    view()
        .flex()
        .flex_1()
        .h(px(30.0))
        .px(px(2.0))
        .rounded(px(9.0))
        .border(px(1.0))
        .items_center()
        .justify_center()
        .cursor_pointer()
        .bg(move || {
            rgb(if sel_bg() {
                L2D_SECONDARY_SOFT
            } else {
                L2D_BG_PILL
            })
        })
        .border_color(move || {
            rgb(if sel_border() {
                L2D_SECONDARY
            } else {
                L2D_BORDER_SOFT
            })
        })
        .hover(|s| s.bg(rgb(L2D_BG_HOVER)))
        .on_press(move || on_click())
        .child(
            text(label)
                .text_xs()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(move || {
                    rgb(if sel_text() {
                        L2D_SECONDARY_TEXT
                    } else {
                        L2D_TEXT_PRIMARY
                    })
                }),
        )
}

fn hand_gesture_row(
    side_label: &'static str,
    is_left: bool,
    controller: AppController,
    ui: WorkbenchSignals,
) -> impl IntoElement {
    let sig = if is_left {
        ui.live2d_hand_l
    } else {
        ui.live2d_hand_r
    };

    view()
        .flex()
        .flex_row()
        .w_full()
        .gap(px(6.0))
        .items_start()
        .child(
            view()
                .flex_none()
                .w(px(28.0))
                .pt(px(5.0))
                .child(text(side_label).text_xs().text_color(rgb(L2D_TEXT_MUTED))),
        )
        .child(
            view()
                .flex()
                .flex_1()
                .flex_row()
                .flex_wrap()
                .gap(px(4.0))
                .children(HAND_LABELS.iter().enumerate().map(|(idx, label)| {
                    let c = controller.clone();
                    let text_label = *label;
                    view()
                        .flex()
                        .h(px(26.0))
                        .px(px(8.0))
                        .rounded(px(8.0))
                        .border(px(1.0))
                        .items_center()
                        .justify_center()
                        .cursor_pointer()
                        .bg(move || {
                            rgb(if sig.get() == idx {
                                L2D_ACCENT_SOFT
                            } else {
                                L2D_BG_PILL
                            })
                        })
                        .border_color(move || {
                            rgb(if sig.get() == idx {
                                L2D_ACCENT_BORDER
                            } else {
                                L2D_BORDER_SOFT
                            })
                        })
                        .hover(|s| s.bg(rgb(L2D_BG_HOVER)))
                        .on_press(move || {
                            c.set_live2d_hand_gesture(is_left, idx);
                            sig.set(idx);
                        })
                        .child(
                            text(text_label)
                                .text_xs()
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(move || {
                                    rgb(if sig.get() == idx {
                                        L2D_ACCENT_TEXT
                                    } else {
                                        L2D_TEXT_PRIMARY
                                    })
                                }),
                        )
                        .into_element()
                })),
        )
}
