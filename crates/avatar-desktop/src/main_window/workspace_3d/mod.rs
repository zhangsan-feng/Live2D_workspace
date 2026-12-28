//! Blender-inspired 3D workspace layout (placeholder chrome + existing 3D actions).

mod action_panel;
mod camera_panel;
mod camera_pip;
pub mod core;
mod ik_panel;
mod lighting_panel;
mod materials_panel;
mod obs_card;
mod outliner;
mod properties;
mod properties_panels;
mod skeleton_panel;
mod status_bar;
mod timeline;
mod viewport_header;
mod viewport_overlay;
mod viewport_settings;

pub use core::{ResizeSplitter, SPLITTER_THICKNESS, Workspace3DSignals};
pub use outliner::import_models_3d;
pub use status_bar::status_bar;
pub use timeline::timeline_panel;
pub use viewport_header::viewport_header;
pub use viewport_overlay::viewport_overlays;

use nsh_core::prelude::*;

use super::{WorkbenchSignals, widgets::*};
use crate::core::AppController;
use core::OutlinerItem;

/// Vertical draggable divider (resizes width between left/center and right columns).
pub fn vertical_splitter(ui: WorkbenchSignals, splitter: ResizeSplitter) -> impl IntoElement {
    let w3d = ui.w3d;
    view()
        .flex()
        .flex_none()
        .w(px(SPLITTER_THICKNESS))
        .h_full()
        .items_center()
        .justify_center()
        .cursor(Cursor::ColResize)
        .on_press_down(move |_: &PressEvent| w3d.start_resize(splitter))
        .child(
            view()
                .w(px(2.0))
                .h_full()
                .rounded(px(1.0))
                .bg(move || {
                    rgb(if w3d.active_resize.get() == Some(splitter) {
                        B3D_ACCENT
                    } else {
                        B3D_GUTTER
                    })
                })
                .hover(|s| s.bg(rgb(B3D_ACCENT))),
        )
}

/// Horizontal draggable divider (resizes height between stacked editors).
pub fn horizontal_splitter(ui: WorkbenchSignals, splitter: ResizeSplitter) -> impl IntoElement {
    let w3d = ui.w3d;
    view()
        .flex()
        .flex_none()
        .w_full()
        .h(px(SPLITTER_THICKNESS))
        .items_center()
        .justify_center()
        .cursor(Cursor::RowResize)
        .on_press_down(move |_: &PressEvent| w3d.start_resize(splitter))
        .child(
            view()
                .w_full()
                .h(px(2.0))
                .rounded(px(1.0))
                .bg(move || {
                    rgb(if w3d.active_resize.get() == Some(splitter) {
                        B3D_ACCENT
                    } else {
                        B3D_GUTTER
                    })
                })
                .hover(|s| s.bg(rgb(B3D_ACCENT))),
        )
}

/// Blender-style right column: Outliner stacked above Properties with a resizable seam.
pub fn right_dock(controller: AppController, ui: WorkbenchSignals) -> impl IntoElement {
    let outliner_ctrl = controller.clone();
    let props_ctrl = controller;
    let w3d = ui.w3d;

    view()
        .flex()
        .flex_row()
        .flex_none()
        .min_h(px(0.0))
        .child(when(
            move || ui.show_work_menu.get(),
            move || {
                view()
                    .flex()
                    .flex_col()
                    .flex_none()
                    .w(move || px(w3d.right_dock_width.get()))
                    .min_h(px(0.0))
                    .overflow_hidden()
                    .child(
                        editor_frame()
                            .flex_none()
                            .w_full()
                            .h(move || px(w3d.outliner_height.get()))
                            .child(outliner::outliner_panel(outliner_ctrl.clone(), ui)),
                    )
                    .child(horizontal_splitter(ui, ResizeSplitter::Outliner))
                    .child(
                        editor_frame()
                            .flex_1()
                            .w_full()
                            .min_h(px(160.0))
                            .child(properties::properties_panel(props_ctrl.clone(), ui)),
                    )
            },
        ))
        .child(when(
            move || !ui.show_work_menu.get(),
            move || {
                editor_frame().w(px(30.0)).items_center().py(px(6.0)).child(
                    view()
                        .w(px(22.0))
                        .h(px(22.0))
                        .rounded(px(B3D_CONTROL_RADIUS))
                        .items_center()
                        .justify_center()
                        .cursor_pointer()
                        .bg(rgb(B3D_BG_SUBPANEL))
                        .hover(|s| s.bg(rgb(B3D_BG_HOVER)))
                        .on_press(move || ui.show_work_menu.set(true))
                        .child(text("◂").text_xs().text_color(rgb(B3D_TEXT_PRIMARY))),
                )
            },
        ))
}

pub(super) fn editor_frame() -> View {
    view()
        .flex()
        .flex_col()
        .min_h(px(0.0))
        .rounded(px(B3D_RADIUS))
        .bg(rgb(B3D_BG_PANEL))
        .border(px(1.0))
        .border_color(rgb(B3D_BORDER))
        .overflow_hidden()
}

pub(super) fn header_strip() -> View {
    view()
        .flex()
        .flex_none()
        .flex_row()
        .w_full()
        .h(px(B3D_HEADER_HEIGHT))
        .px(px(6.0))
        .gap(px(4.0))
        .items_center()
        .bg(rgb(B3D_BG_HEADER))
        .border_b(px(1.0))
        .border_color(rgb(B3D_BORDER_DARK))
}

pub(super) fn header_menu_btn(
    label: &'static str,
    on_click: impl Fn() + 'static,
) -> impl IntoElement {
    view()
        .flex_none()
        .px(px(5.0))
        .py(px(2.0))
        .rounded(px(B3D_CONTROL_RADIUS))
        .cursor_pointer()
        .hover(|s| s.bg(rgb(B3D_BG_HOVER)))
        .active(|s| s.bg(rgb(B3D_BG_PRESSED)))
        .on_press(on_click)
        .child(text(label).text_xs().text_color(rgb(B3D_TEXT_SECONDARY)))
}

pub(super) fn b3d_toggle(
    label: &'static str,
    selected: impl Fn() -> bool + Copy + 'static,
    on_click: impl Fn() + 'static,
) -> impl IntoElement {
    view()
        .flex_none()
        .px(px(6.0))
        .py(px(2.0))
        .rounded(px(B3D_CONTROL_RADIUS))
        .cursor_pointer()
        .bg(move || {
            rgb(if selected() {
                B3D_ACCENT
            } else {
                B3D_BG_SUBPANEL
            })
        })
        .border(px(1.0))
        .border_color(move || rgb(if selected() { B3D_ACCENT } else { B3D_BORDER }))
        .hover(|s| s.bg(rgb(B3D_BG_HOVER)))
        .on_press(on_click)
        .child(text(label).text_xs().text_color(move || {
            rgb(if selected() {
                0xffffff
            } else {
                B3D_TEXT_SECONDARY
            })
        }))
}

pub(super) fn b3d_action(label: &'static str, on_click: impl Fn() + 'static) -> impl IntoElement {
    view()
        .flex_none()
        .px(px(7.0))
        .py(px(3.0))
        .rounded(px(B3D_CONTROL_RADIUS))
        .cursor_pointer()
        .bg(rgb(B3D_BG_SUBPANEL))
        .border(px(1.0))
        .border_color(rgb(B3D_BORDER))
        .hover(|s| s.bg(rgb(B3D_BG_HOVER)))
        .active(|s| s.bg(rgb(B3D_BG_PRESSED)))
        .on_press(on_click)
        .child(text(label).text_xs().text_color(rgb(B3D_TEXT_PRIMARY)))
}

pub(super) fn active_selection_name(controller: &AppController, ui: WorkbenchSignals) -> String {
    let _ = ui.model_revision.get();
    match ui.w3d.selected.get() {
        OutlinerItem::Camera => "Camera".to_owned(),
        OutlinerItem::Light => "Light".to_owned(),
        OutlinerItem::PlaceholderCube => "Cube".to_owned(),
        OutlinerItem::Model(index) => controller
            .objects_3d()
            .get(index)
            .map(|(name, _, _)| name.clone())
            .unwrap_or_else(|| "Cube".to_owned()),
    }
}
