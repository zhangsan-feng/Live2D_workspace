//! 3D Properties editor: named vertical tabs + scrollable section body.

use nsh_core::prelude::*;

use super::{active_selection_name, camera_pip, core::PropertiesTab3D, header_strip, properties_panels};
use crate::core::AppController;
use crate::main_window::{WorkbenchSignals, widgets::*};

const RAIL_WIDTH: f32 = 68.0;

pub(super) fn properties_panel(controller: AppController, ui: WorkbenchSignals) -> impl IntoElement {
    let w3d = ui.w3d;
    let crumb_ctrl = controller.clone();
    let preview_ctrl = controller.clone();
    let body_ctrl = controller;

    view()
        .flex()
        .flex_col()
        .flex_1()
        .w_full()
        .min_h(px(0.0))
        .overflow_hidden()
        // Properties header bar
        .child(
            header_strip()
                .justify_between()
                .child(
                    text("属性")
                        .text_xs()
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(rgb(B3D_TEXT_PRIMARY)),
                )
                .child(
                    view()
                        .flex()
                        .flex_1()
                        .mx(px(6.0))
                        .h(px(19.0))
                        .px(px(6.0))
                        .items_center()
                        .rounded(px(B3D_CONTROL_RADIUS))
                        .bg(rgb(B3D_BG_FIELD))
                        .border(px(1.0))
                        .border_color(rgb(B3D_BORDER))
                        .cursor_pointer()
                        .on_press(move || w3d.set_hint("占位：属性搜索待接入"))
                        .child(text("⌕ 搜索…").text_xs().text_color(rgb(B3D_TEXT_MUTED))),
                )
                .child(
                    view()
                        .flex_none()
                        .px(px(5.0))
                        .py(px(2.0))
                        .rounded(px(B3D_CONTROL_RADIUS))
                        .cursor_pointer()
                        .hover(|s| s.bg(rgb(B3D_BG_HOVER)))
                        .on_press(move || ui.show_work_menu.set(false))
                        .child(text("▸").text_xs().text_color(rgb(B3D_TEXT_SECONDARY))),
                ),
        )
        // Active breadcrumb row (matches Blender's icon + active object name bar)
        .child(
            view()
                .flex()
                .flex_none()
                .flex_row()
                .w_full()
                .h(px(24.0))
                .px(px(8.0))
                .gap(px(6.0))
                .items_center()
                .bg(rgb(B3D_BG_PANEL))
                .border_b(px(1.0))
                .border_color(rgb(B3D_BORDER_DARK))
                .child(text("◇").text_xs().text_color(rgb(B3D_ORANGE)))
                .child(
                    text(move || SharedString::from(active_selection_name(&crumb_ctrl, ui)))
                        .text_xs()
                        .font_weight(FontWeight::MEDIUM)
                        .truncate()
                        .text_color(rgb(B3D_TEXT_PRIMARY)),
                ),
        )
        // Split body: vertical tab rail + pinned Render preview (when on Render tab) + scrollable stack
        .child(
            view()
                .flex()
                .flex_row()
                .flex_1()
                .w_full()
                .min_h(px(0.0))
                .overflow_hidden()
                .child(vertical_tab_rail(ui))
                .child(
                    view()
                        .flex()
                        .flex_col()
                        .flex_1()
                        .min_w(px(0.0))
                        .min_h(px(0.0))
                        .overflow_hidden()
                        .child(when(
                            move || w3d.props_tab.get() == PropertiesTab3D::Render,
                            move || camera_pip::render_preview_box(preview_ctrl.clone(), ui),
                        ))
                        .child(
                            scroll().flex_1().min_h(px(0.0)).w_full().child(
                                view()
                                    .flex()
                                    .flex_col()
                                    .w_full()
                                    .p(px(6.0))
                                    .gap(px(5.0))
                                    .child(dynamic(move || {
                                        let tab = w3d.props_tab.get();
                                        vec![properties_panels::tab_content(
                                            tab,
                                            body_ctrl.clone(),
                                            ui,
                                        )]
                                    })),
                            ),
                        ),
                ),
        )
}

fn vertical_tab_rail(ui: WorkbenchSignals) -> impl IntoElement {
    let w3d = ui.w3d;
    view()
        .flex()
        .flex_col()
        .flex_none()
        .w(px(RAIL_WIDTH))
        .h_full()
        .min_h(px(0.0))
        .bg(rgb(B3D_BG_FIELD))
        .border_r(px(1.0))
        .border_color(rgb(B3D_BORDER_DARK))
        .child(
            scroll().flex_1().min_h(px(0.0)).w_full().child(
                view()
                    .flex()
                    .flex_col()
                    .w_full()
                    .p(px(4.0))
                    .gap(px(2.0))
                    .children(PropertiesTab3D::ALL.iter().copied().map(move |tab| {
                        view()
                            .flex()
                            .flex_none()
                            .w_full()
                            .h(px(24.0))
                            .rounded(px(B3D_CONTROL_RADIUS))
                            .items_center()
                            .justify_center()
                            .cursor_pointer()
                            .bg(move || {
                                rgb(if w3d.props_tab.get() == tab {
                                    B3D_ACCENT
                                } else {
                                    B3D_BG_FIELD
                                })
                            })
                            .hover(|s| s.bg(rgb(B3D_BG_HOVER)))
                            .on_press(move || {
                                w3d.props_tab.set(tab);
                                w3d.set_hint(format!("属性页：{}", tab.title()));
                            })
                            .child(
                                text(tab.label())
                                    .text_xs()
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(move || {
                                        rgb(if w3d.props_tab.get() == tab {
                                            0xffffff
                                        } else {
                                            B3D_TEXT_SECONDARY
                                        })
                                    }),
                            )
                    })),
            ),
        )
}
