//! Embedded live 3D-to-2D GPU Render Preview card pinned at the top of the Render (`渲`) tab.
//! Defaults to mirroring the active 3D viewport perspective (`FollowViewport`), and supports
//! switching to an independent `CustomCamera` with live drag/wheel framing right inside the box.

use std::{cell::Cell, rc::Rc};

use avatar_core::scene3d::{PreviewBackdrop3D, PreviewCameraSource3D};
use nsh_core::prelude::*;
use nsh_gpu::GpuViewExt;

use super::b3d_toggle;
use crate::core::AppController;
use crate::main_window::{WorkbenchSignals, viewport_input, widgets::*};

fn compact_btn(label: &'static str, on_click: impl Fn() + 'static) -> impl IntoElement {
    view()
        .flex_none()
        .px(px(5.0))
        .py(px(1.0))
        .rounded(px(B3D_CONTROL_RADIUS))
        .bg(rgb(B3D_BG_SUBPANEL))
        .cursor_pointer()
        .hover(|s| s.bg(rgb(B3D_BG_HOVER)))
        .on_press(on_click)
        .child(text(label).text_xs().text_color(rgb(B3D_TEXT_PRIMARY)))
}

pub(super) fn render_preview_box(
    controller: AppController,
    ui: WorkbenchSignals,
) -> impl IntoElement {
    let w3d = ui.w3d;
    let c_expand = controller.clone();
    let c_fold = controller.clone();
    let c_body = controller;

    let last_drag = Rc::new(Cell::new(None::<[f32; 2]>));
    let leave_drag = last_drag.clone();

    view()
        .flex()
        .flex_none()
        .flex_col()
        .w_full()
        .px(px(6.0))
        .pt(px(6.0))
        .pb(px(4.0))
        .bg(rgb(B3D_BG_PANEL))
        .border_b(px(1.0))
        .border_color(rgb(B3D_BORDER_DARK))
        .child(
            view()
                .flex()
                .flex_col()
                .w_full()
                .rounded(px(B3D_RADIUS))
                .bg(rgb(B3D_BG_SUBPANEL))
                .border(px(1.0))
                .border_color(move || {
                    rgb(
                        if w3d.render_opts.get().preview_camera_source
                            == PreviewCameraSource3D::CustomCamera
                        {
                            B3D_ORANGE
                        } else {
                            B3D_BORDER
                        },
                    )
                })
                .overflow_hidden()
                // Header bar
                .child(
                    view()
                        .flex()
                        .flex_none()
                        .flex_row()
                        .w_full()
                        .h(px(24.0))
                        .px(px(6.0))
                        .gap(px(4.0))
                        .items_center()
                        .justify_between()
                        .bg(rgb(B3D_BG_HEADER))
                        .border_b(px(1.0))
                        .border_color(rgb(B3D_BORDER_DARK))
                        .child(
                            view()
                                .flex()
                                .flex_row()
                                .items_center()
                                .gap(px(4.0))
                                .child(
                                    text("📷 实时渲染预览")
                                        .text_xs()
                                        .font_weight(FontWeight::MEDIUM)
                                        .text_color(rgb(B3D_TEXT_PRIMARY)),
                                )
                                .child(
                                    text(move || {
                                        SharedString::from(
                                            if w3d.render_opts.get().preview_camera_source
                                                == PreviewCameraSource3D::CustomCamera
                                            {
                                                "指定相机"
                                            } else {
                                                "跟随视角"
                                            },
                                        )
                                    })
                                    .text_xs()
                                    .text_color(move || {
                                        rgb(
                                            if w3d.render_opts.get().preview_camera_source
                                                == PreviewCameraSource3D::CustomCamera
                                            {
                                                B3D_ORANGE
                                            } else {
                                                B3D_ACCENT_SOFT
                                            },
                                        )
                                    }),
                                ),
                        )
                        .child(
                            view()
                                .flex()
                                .flex_row()
                                .items_center()
                                .gap(px(3.0))
                                .child(
                                    view()
                                        .flex_none()
                                        .px(px(5.0))
                                        .py(px(1.0))
                                        .rounded(px(B3D_CONTROL_RADIUS))
                                        .bg(rgb(B3D_BG_SUBPANEL))
                                        .cursor_pointer()
                                        .hover(|s| s.bg(rgb(B3D_BG_HOVER)))
                                        .on_press(move || w3d.pip_large.set(!w3d.pip_large.get()))
                                        .child(
                                            text(move || {
                                                SharedString::from(if w3d.pip_large.get() {
                                                    "小"
                                                } else {
                                                    "大"
                                                })
                                            })
                                            .text_xs()
                                            .text_color(rgb(B3D_TEXT_PRIMARY)),
                                        ),
                                )
                                .child(compact_btn("⤢", move || {
                                    let on = c_expand.toggle_preview_2d_3d();
                                    w3d.render_opts.set(c_expand.render_options_3d());
                                    w3d.set_hint(if on {
                                        "已切换至全屏 2D 渲染预览"
                                    } else {
                                        "已返回 3D 编辑视口"
                                    });
                                }))
                                .child(
                                    view()
                                        .flex_none()
                                        .px(px(5.0))
                                        .py(px(1.0))
                                        .rounded(px(B3D_CONTROL_RADIUS))
                                        .bg(rgb(B3D_BG_SUBPANEL))
                                        .cursor_pointer()
                                        .hover(|s| s.bg(rgb(B3D_BG_HOVER)))
                                        .on_press(move || {
                                            let o = c_fold.update_render_options_3d(|o| {
                                                o.preview_panel_open = !o.preview_panel_open;
                                            });
                                            w3d.render_opts.set(o);
                                        })
                                        .child(
                                            text(move || {
                                                SharedString::from(
                                                    if w3d.render_opts.get().preview_panel_open {
                                                        "▾"
                                                    } else {
                                                        "▸"
                                                    },
                                                )
                                            })
                                            .text_xs()
                                            .text_color(rgb(B3D_TEXT_PRIMARY)),
                                        ),
                                ),
                        ),
                )
                // Embedded live GPU 3D-to-2D preview viewport
                .child(when(
                    move || w3d.render_opts.get().preview_panel_open,
                    move || {
                        let gpu_ctrl = c_body.clone();
                        let drag_ctrl = c_body.clone();
                        let wheel_ctrl = c_body.clone();
                        let c_follow = c_body.clone();
                        let c_custom = c_body.clone();
                        let c_bg_paper = c_body.clone();
                        let c_bg_dark = c_body.clone();
                        let c_bg_green = c_body.clone();
                        let c_bg_trans = c_body.clone();
                        let drag_state = last_drag.clone();
                        let leave_state = leave_drag.clone();
                        view()
                            .flex()
                            .flex_col()
                            .w_full()
                            .child(
                                gpu_view()
                                    .renderer(move || gpu_ctrl.build_preview_3d_gpu_renderer())
                                    .w_full()
                                    .h(move || {
                                        px(if w3d.pip_large.get() { 232.0 } else { 164.0 })
                                    })
                                    .overflow_hidden()
                                    .on_mouse_move(move |event: &MouseEvent| {
                                        let pos = [event.position.x.0, event.position.y.0];
                                        if event.pressed_button == Some(MouseButton::Middle) {
                                            if let Some(prev) = drag_state.replace(Some(pos)) {
                                                drag_ctrl.drag_preview_camera_3d(
                                                    pos[0] - prev[0],
                                                    pos[1] - prev[1],
                                                    event.modifiers.shift,
                                                );
                                            }
                                        } else {
                                            drag_state.set(None);
                                        }
                                    })
                                    .on_mouse_leave(move |_: &MouseEvent| {
                                        leave_state.set(None);
                                    })
                                    .on_wheel(move |event: &WheelEvent| {
                                        let steps = viewport_input::wheel_zoom_steps(event.delta);
                                        if steps != 0.0 {
                                            wheel_ctrl.zoom_preview_camera_3d(steps);
                                        }
                                    }),
                            )
                            // Compact camera source & backdrop footer
                            .child(
                                view()
                                    .flex()
                                    .flex_row()
                                    .flex_wrap()
                                    .w_full()
                                    .px(px(6.0))
                                    .py(px(5.0))
                                    .gap(px(4.0))
                                    .items_center()
                                    .justify_between()
                                    .bg(rgb(B3D_BG_PANEL))
                                    .border_t(px(1.0))
                                    .border_color(rgb(B3D_BORDER_DARK))
                                    .child(
                                        view()
                                            .flex()
                                            .flex_row()
                                            .gap(px(3.0))
                                            .child(b3d_toggle(
                                                "跟随视角",
                                                move || {
                                                    w3d.render_opts.get().preview_camera_source
                                                        == PreviewCameraSource3D::FollowViewport
                                                },
                                                move || {
                                                    let o = c_follow.set_preview_camera_source_3d(
                                                        PreviewCameraSource3D::FollowViewport,
                                                    );
                                                    w3d.render_opts.set(o);
                                                    w3d.set_hint(
                                                        "渲染预览：默认跟随当前 3D 编辑视角",
                                                    );
                                                },
                                            ))
                                            .child(b3d_toggle(
                                                "指定相机",
                                                move || {
                                                    w3d.render_opts.get().preview_camera_source
                                                        == PreviewCameraSource3D::CustomCamera
                                                },
                                                move || {
                                                    let o = c_custom.set_preview_camera_source_3d(
                                                        PreviewCameraSource3D::CustomCamera,
                                                    );
                                                    w3d.render_opts.set(o);
                                                    w3d.set_hint(
                                                        "渲染预览：已锁定独立相机，可在下方或预览框内调机位",
                                                    );
                                                },
                                            )),
                                    )
                                    .child(
                                        view()
                                            .flex()
                                            .flex_row()
                                            .gap(px(2.0))
                                            .child(b3d_toggle(
                                                "白",
                                                move || {
                                                    w3d.render_opts.get().preview_backdrop
                                                        == PreviewBackdrop3D::PaperLight
                                                },
                                                move || {
                                                    let o = c_bg_paper.update_render_options_3d(
                                                        |o| {
                                                            o.preview_backdrop =
                                                                PreviewBackdrop3D::PaperLight;
                                                        },
                                                    );
                                                    w3d.render_opts.set(o);
                                                },
                                            ))
                                            .child(b3d_toggle(
                                                "暗",
                                                move || {
                                                    w3d.render_opts.get().preview_backdrop
                                                        == PreviewBackdrop3D::StudioDark
                                                },
                                                move || {
                                                    let o = c_bg_dark.update_render_options_3d(
                                                        |o| {
                                                            o.preview_backdrop =
                                                                PreviewBackdrop3D::StudioDark;
                                                        },
                                                    );
                                                    w3d.render_opts.set(o);
                                                },
                                            ))
                                            .child(b3d_toggle(
                                                "绿",
                                                move || {
                                                    w3d.render_opts.get().preview_backdrop
                                                        == PreviewBackdrop3D::ChromaGreen
                                                },
                                                move || {
                                                    let o = c_bg_green.update_render_options_3d(
                                                        |o| {
                                                            o.preview_backdrop =
                                                                PreviewBackdrop3D::ChromaGreen;
                                                        },
                                                    );
                                                    w3d.render_opts.set(o);
                                                },
                                            ))
                                            .child(b3d_toggle(
                                                "透",
                                                move || {
                                                    w3d.render_opts.get().preview_backdrop
                                                        == PreviewBackdrop3D::Transparent
                                                },
                                                move || {
                                                    let o = c_bg_trans.update_render_options_3d(
                                                        |o| {
                                                            o.preview_backdrop =
                                                                PreviewBackdrop3D::Transparent;
                                                        },
                                                    );
                                                    w3d.render_opts.set(o);
                                                },
                                            )),
                                    ),
                            )
                    },
                )),
        )
}
