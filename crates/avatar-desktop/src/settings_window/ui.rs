//! Two-pane settings workbench: persistent directory and category-specific controls.

use nsh_core::{desktop::WindowControl, prelude::*};

use crate::{
    core::AppController,
    main_window::{
        WorkbenchSignals,
        widgets::{
            BG_ACCENT, BG_CHROME, BG_PANEL, BG_WINDOW, BORDER_SUBTLE, CONTROL_RADIUS, PANEL_RADIUS,
            TEXT_MUTED, TEXT_PRIMARY, TEXT_SECONDARY, TITLE_HEIGHT, action_button, caption_button,
            state_button,
        },
    },
};

use super::core::{SettingsCategory, ensure_openable_data_dir, runtime_data_info};

pub fn settings_content(controller: AppController, signals: WorkbenchSignals) -> impl IntoElement {
    let selected = signals.settings_category;
    let window = nsh_core::element::desktop::current_window();
    let initial = signals.settings_placement.get();
    let initial_window = window.clone();
    set_timeout(std::time::Duration::from_millis(70), move || {
        if let Some(placement) = initial {
            initial_window.set_placement(placement);
        }
    });
    let bounds_window = window.clone();
    window.on_bounds_change(move |_| {
        if let Some(state) = bounds_window.state() {
            signals.settings_placement.set(Some(state.placement));
        }
    });
    let mode_window = window.clone();
    window.on_mode_change(move |_, _| {
        if let Some(state) = mode_window.state() {
            signals.settings_placement.set(Some(state.placement));
        }
    });
    let first_window = window.clone();
    set_timeout(std::time::Duration::from_millis(220), move || {
        if let Some(state) = first_window.state() {
            signals.settings_placement.set(Some(state.placement));
        }
    });

    let body = view()
        .flex()
        .flex_row()
        .flex_1()
        .w_full()
        .min_h(px(0.0))
        .items_stretch()
        .child(directory(selected))
        .child(
            view()
                .flex()
                .flex_col()
                .flex_1()
                .min_w(px(0.0))
                .min_h(px(0.0))
                .child(scroll().flex_1().w_full().min_h(px(0.0)).child(
                    view().flex().flex_col().w_full().p(px(20.0)).children(
                        SettingsCategory::ALL.map(|category| {
                            let controller = controller.clone();
                            when(
                                move || selected.get() == category,
                                move || category_page(category, controller.clone(), signals),
                            )
                            .into_element()
                        }),
                    ),
                ))
                .child(
                    view()
                        .flex()
                        .flex_row()
                        .flex_none()
                        .w_full()
                        .h(px(40.0))
                        .px(px(20.0))
                        .gap(px(12.0))
                        .items_center()
                        .justify_between()
                        .border_t(px(1.0))
                        .border_color(rgb(BORDER_SUBTLE))
                        .child(
                            text("修改立即生效，仅影响当前会话。")
                                .text_xs()
                                .text_color(rgb(TEXT_MUTED)),
                        )
                        .child(action_button("关闭", move || window.close())),
                ),
        );

    view()
        .flex()
        .flex_col()
        .size_full()
        .bg(rgb(BG_WINDOW))
        .child(settings_title_bar())
        .child(body)
}

fn settings_title_bar() -> impl IntoElement {
    view()
        .flex()
        .flex_row()
        .flex_none()
        .w_full()
        .h(px(TITLE_HEIGHT))
        .bg(rgb(BG_CHROME))
        .border_b(px(1.0))
        .border_color(rgb(BORDER_SUBTLE))
        .child(
            view()
                .flex()
                .flex_row()
                .flex_1()
                .h_full()
                .items_center()
                .px(px(10.0))
                .window_drag(true)
                .child(
                    text("设置 · Live2D Studio")
                        .text_sm()
                        .text_color(rgb(TEXT_PRIMARY)),
                ),
        )
        .child(caption_button("×", WindowControl::Close))
}

fn directory(selected: Signal<SettingsCategory>) -> impl IntoElement {
    view()
        .flex()
        .flex_col()
        .flex_none()
        .w(px(176.0))
        .p(px(12.0))
        .gap(px(6.0))
        .bg(rgb(BG_PANEL))
        .border_r(px(1.0))
        .border_color(rgb(BORDER_SUBTLE))
        .child(
            text("配置目录")
                .text_xs()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(rgb(TEXT_MUTED))
                .px(px(8.0))
                .py(px(8.0)),
        )
        .children(SettingsCategory::ALL.map(|category| {
            view()
                .flex()
                .flex_row()
                .flex_none()
                .w_full()
                .h(px(30.0))
                .px(px(10.0))
                .items_center()
                .rounded(px(CONTROL_RADIUS))
                .border(px(1.0))
                .border_color(rgb(BG_PANEL))
                .bg(move || {
                    rgb(if selected.get() == category {
                        BG_ACCENT
                    } else {
                        BG_PANEL
                    })
                })
                .hover(|style| style.border_color(rgb(TEXT_MUTED)))
                .on_press(move || selected.set(category))
                .child(text(category.title()).text_sm().text_color(move || {
                    rgb(if selected.get() == category {
                        TEXT_PRIMARY
                    } else {
                        TEXT_SECONDARY
                    })
                }))
                .into_element()
        }))
}

fn category_page(
    category: SettingsCategory,
    controller: AppController,
    signals: WorkbenchSignals,
) -> impl IntoElement {
    let body = if let Some(enabled) = category.enabled(signals) {
        toggle_card(category, enabled, controller, signals).into_element()
    } else {
        storage_card(category).into_element()
    };

    view()
        .flex()
        .flex_col()
        .w_full()
        .gap(px(16.0))
        .child(
            text(category.title())
                .text_lg()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(rgb(TEXT_PRIMARY)),
        )
        .child(body)
}

fn toggle_card(
    category: SettingsCategory,
    enabled: Signal<bool>,
    controller: AppController,
    signals: WorkbenchSignals,
) -> impl IntoElement {
    view()
        .flex()
        .flex_row()
        .w_full()
        .p(px(14.0))
        .gap(px(16.0))
        .items_center()
        .justify_between()
        .rounded(px(PANEL_RADIUS))
        .bg(rgb(BG_PANEL))
        .border(px(1.0))
        .border_color(rgb(BORDER_SUBTLE))
        .child(
            view()
                .flex()
                .flex_col()
                .flex_1()
                .min_w(px(0.0))
                .gap(px(5.0))
                .child(
                    text(category.setting_label())
                        .text_sm()
                        .text_color(rgb(TEXT_PRIMARY)),
                )
                .child(
                    text(category.description())
                        .text_xs()
                        .text_color(rgb(TEXT_MUTED)),
                ),
        )
        .child(state_button(
            move || SharedString::from(if enabled.get() { "开启" } else { "关闭" }),
            move || enabled.get(),
            move || category.toggle(&controller, signals),
        ))
}

fn storage_card(category: SettingsCategory) -> impl IntoElement {
    let (mode, dir) = runtime_data_info();
    let mode_text = SharedString::from(format!("当前策略：{}", mode.label()));
    let path_text = SharedString::from(dir.to_string_lossy().into_owned());

    view()
        .flex()
        .flex_col()
        .w_full()
        .p(px(14.0))
        .gap(px(10.0))
        .rounded(px(PANEL_RADIUS))
        .bg(rgb(BG_PANEL))
        .border(px(1.0))
        .border_color(rgb(BORDER_SUBTLE))
        .child(
            view()
                .flex()
                .flex_row()
                .w_full()
                .gap(px(16.0))
                .items_center()
                .justify_between()
                .child(
                    view()
                        .flex()
                        .flex_col()
                        .flex_1()
                        .min_w(px(0.0))
                        .gap(px(4.0))
                        .child(
                            text(category.setting_label())
                                .text_sm()
                                .text_color(rgb(TEXT_PRIMARY)),
                        )
                        .child(
                            text(category.description())
                                .text_xs()
                                .text_color(rgb(TEXT_MUTED)),
                        ),
                )
                .child(action_button("打开目录", move || {
                    let target = ensure_openable_data_dir();
                    let _ = open_path(target.to_string_lossy().as_ref());
                })),
        )
        .child(text(mode_text).text_xs().text_color(rgb(TEXT_SECONDARY)))
        .child(text(path_text).text_xs().text_color(rgb(TEXT_MUTED)))
}
