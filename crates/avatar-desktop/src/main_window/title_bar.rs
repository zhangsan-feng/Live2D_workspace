//! Persistent standalone window chrome shared across 2D and 3D workspaces.

use avatar_core::RenderDimension;
use nsh_core::{desktop::WindowControl, prelude::*};

use crate::{core::AppController, settings_window};

use super::{WorkbenchSignals, widgets::*};

pub fn title_bar(controller: AppController, ui: WorkbenchSignals) -> impl IntoElement {
    let tab_2d_ctrl = controller.clone();
    let tab_3d_ctrl = controller.clone();
    let settings_ctrl = controller;

    view()
        .flex()
        .flex_row()
        .w_full()
        .h(px(TITLE_HEIGHT))
        .flex_none()
        .items_center()
        .justify_between()
        .bg(move || rgb(if ui.is_3d() { B3D_BG_HEADER } else { BG_CHROME }))
        .border_b(px(1.0))
        .border_color(move || rgb(if ui.is_3d() { B3D_BORDER_DARK } else { BORDER_SUBTLE }))
        .child(
            view()
                .flex()
                .flex_none()
                .flex_row()
                .h_full()
                .items_center()
                .px(px(10.0))
                .gap(px(4.0))
                .child(
                    text("Live2D Studio")
                        .text_xs()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(move || {
                            rgb(if ui.is_3d() {
                                B3D_TEXT_PRIMARY
                            } else {
                                TEXT_PRIMARY
                            })
                        }),
                )
                .child(workspace_tab(
                    "2D 工作区",
                    ui,
                    move || ui.workspace.get() == RenderDimension::Mode2D,
                    move || ui.select_workspace(&tab_2d_ctrl, RenderDimension::Mode2D),
                ))
                .child(workspace_tab(
                    "3D 工作区",
                    ui,
                    move || ui.workspace.get() == RenderDimension::Mode3D,
                    move || ui.select_workspace(&tab_3d_ctrl, RenderDimension::Mode3D),
                )),
        )
        .child(
            view()
                .flex()
                .flex_1()
                .min_w(px(24.0))
                .h_full()
                .window_drag(true),
        )
        .child(
            view()
                .flex()
                .flex_none()
                .flex_row()
                .h_full()
                .items_center()
                .gap(px(2.0))
                .child(title_command("设置", ui, move || {
                    settings_window::open(settings_ctrl.clone(), ui);
                }))
                .child(title_caption("—", WindowControl::Minimize, ui))
                .child(title_caption("□", WindowControl::Maximize, ui))
                .child(title_caption("×", WindowControl::Close, ui)),
        )
}

fn workspace_tab(
    label: &'static str,
    ui: WorkbenchSignals,
    selected: impl Fn() -> bool + Copy + 'static,
    on_click: impl Fn() + 'static,
) -> impl IntoElement {
    view()
        .flex_none()
        .h_full()
        .px(px(10.0))
        .items_center()
        .justify_center()
        .cursor_pointer()
        .bg(move || {
            rgb(if ui.is_3d() {
                if selected() {
                    B3D_BG_PANEL
                } else {
                    B3D_BG_HEADER
                }
            } else if selected() {
                BG_WORKSPACE_ACTIVE
            } else {
                BG_CHROME
            })
        })
        .border_b(px(2.0))
        .border_color(move || {
            rgb(if ui.is_3d() {
                if selected() {
                    B3D_ACCENT
                } else {
                    B3D_BG_HEADER
                }
            } else if selected() {
                WORKSPACE_INDICATOR
            } else {
                BG_CHROME
            })
        })
        .on_press(move || on_click())
        .child(
            text(label)
                .text_xs()
                .font_weight(FontWeight::MEDIUM)
                .text_color(move || {
                    rgb(if ui.is_3d() {
                        if selected() {
                            B3D_TEXT_PRIMARY
                        } else {
                            B3D_TEXT_MUTED
                        }
                    } else if selected() {
                        TEXT_PRIMARY
                    } else {
                        TEXT_MUTED
                    })
                }),
        )
}

fn title_command(
    label: &'static str,
    ui: WorkbenchSignals,
    on_click: impl Fn() + 'static,
) -> impl IntoElement {
    view()
        .flex_none()
        .h_full()
        .px(px(8.0))
        .items_center()
        .justify_center()
        .cursor_pointer()
        .on_press(on_click)
        .child(text(label).text_xs().text_color(move || {
            rgb(if ui.is_3d() {
                B3D_TEXT_SECONDARY
            } else {
                TEXT_SECONDARY
            })
        }))
}

fn title_caption(
    glyph: &'static str,
    control: WindowControl,
    ui: WorkbenchSignals,
) -> impl IntoElement {
    let hover = if control == WindowControl::Close {
        BG_DANGER
    } else {
        BG_HOVER
    };
    view()
        .w(px(44.0))
        .h_full()
        .items_center()
        .justify_center()
        .window_control(control)
        .hover(move |style| style.bg(rgb(hover)))
        .child(
            text(glyph)
                .text_sm()
                .font_weight(FontWeight::MEDIUM)
                .text_color(move || {
                    rgb(if ui.is_3d() {
                        B3D_TEXT_PRIMARY
                    } else {
                        TEXT_PRIMARY
                    })
                }),
        )
}
