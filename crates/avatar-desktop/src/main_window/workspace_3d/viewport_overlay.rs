//! Floating Blender-style overlays inside the 3D GPU viewport:
//! - Left compact Tool Shelf (T-panel)
//! - Top-left viewport projection & active object HUD
//! - Top-right Options pill, clickable X/Y/Z axis gizmo, and vertical camera quick buttons

use avatar_core::scene3d::{CameraFraming3D, PreviewBackdrop3D, PreviewCameraSource3D};
use nsh_core::prelude::*;

use super::{active_selection_name, b3d_action, b3d_toggle, core::Tool3D};
use crate::core::AppController;
use crate::main_window::{WorkbenchSignals, widgets::*};

pub fn viewport_overlays(controller: AppController, ui: WorkbenchSignals) -> impl IntoElement {
    let w3d = ui.w3d;
    let label_ctrl = controller.clone();
    let nav_ctrl = controller.clone();
    let exit_ctrl = controller;

    view()
        .absolute()
        .top(px(0.0))
        .left(px(0.0))
        .right(px(0.0))
        .bottom(px(0.0))
        .pointer_events(PointerEvents::None)
        // Left floating Tool Shelf (hidden during clean 2D preview)
        .child(when(
            move || w3d.overlays_on.get() && !w3d.render_opts.get().preview_2d_mode,
            move || tool_shelf(ui),
        ))
        // Top-left viewport projection + collection/object info
        .child(when(
            move || w3d.overlays_on.get() && !w3d.render_opts.get().preview_2d_mode,
            move || top_left_hud(label_ctrl.clone(), ui),
        ))
        // Top-right Options pill + vertical navigation stack below GPU gizmo
        .child(when(
            move || w3d.gizmo_on.get() && !w3d.render_opts.get().preview_2d_mode,
            move || top_right_navigation(nav_ctrl.clone(), ui),
        ))
        // Floating Render Preview viewfinder HUD while in full-screen render preview
        .child(when(
            move || w3d.render_opts.get().preview_2d_mode,
            move || render_preview_hud(exit_ctrl.clone(), ui),
        ))
}

fn render_preview_hud(controller: AppController, ui: WorkbenchSignals) -> impl IntoElement {
    let w3d = ui.w3d;
    let c_full = controller.clone();
    let c_upper = controller.clone();
    let c_face = controller.clone();
    let c_side = controller.clone();
    let c_paper = controller.clone();
    let c_dark = controller.clone();
    let c_green = controller.clone();
    let c_exit = controller;

    view()
        .absolute()
        .top(px(10.0))
        .left(px(14.0))
        .right(px(14.0))
        .bottom(px(14.0))
        .rounded(px(B3D_RADIUS))
        .border(px(1.0))
        .border_color(rgb(B3D_ORANGE))
        .pointer_events(PointerEvents::None)
        .child(
            view()
                .absolute()
                .top(px(8.0))
                .left(px(10.0))
                .right(px(10.0))
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .pointer_events(PointerEvents::None)
                .child(
                    view()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap(px(4.0))
                        .px(px(8.0))
                        .py(px(3.0))
                        .rounded(px(B3D_RADIUS))
                        .bg(rgb(B3D_BG_PANEL))
                        .border(px(1.0))
                        .border_color(rgb(B3D_BORDER))
                        .pointer_events(PointerEvents::Auto)
                        .child(
                            text("📷 渲染相机预览")
                                .text_xs()
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(rgb(B3D_ORANGE)),
                        )
                        .child(b3d_action("全身", move || {
                            let o = c_full
                                .set_preview_camera_source_3d(PreviewCameraSource3D::CustomCamera);
                            w3d.render_opts.set(o);
                            c_full.apply_render_camera_framing_3d(CameraFraming3D::FullBody);
                        }))
                        .child(b3d_action("半身", move || {
                            let o = c_upper
                                .set_preview_camera_source_3d(PreviewCameraSource3D::CustomCamera);
                            w3d.render_opts.set(o);
                            c_upper.apply_render_camera_framing_3d(CameraFraming3D::UpperBody);
                        }))
                        .child(b3d_action("特写", move || {
                            let o = c_face
                                .set_preview_camera_source_3d(PreviewCameraSource3D::CustomCamera);
                            w3d.render_opts.set(o);
                            c_face.apply_render_camera_framing_3d(CameraFraming3D::FaceCloseUp);
                        }))
                        .child(b3d_action("侧颜", move || {
                            let o = c_side
                                .set_preview_camera_source_3d(PreviewCameraSource3D::CustomCamera);
                            w3d.render_opts.set(o);
                            c_side
                                .apply_render_camera_framing_3d(CameraFraming3D::SideThreeQuarter);
                        })),
                )
                .child(
                    view()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap(px(4.0))
                        .px(px(8.0))
                        .py(px(3.0))
                        .rounded(px(B3D_RADIUS))
                        .bg(rgb(B3D_BG_PANEL))
                        .border(px(1.0))
                        .border_color(rgb(B3D_BORDER))
                        .pointer_events(PointerEvents::Auto)
                        .child(b3d_toggle(
                            "纸白",
                            move || {
                                w3d.render_opts.get().preview_backdrop
                                    == PreviewBackdrop3D::PaperLight
                            },
                            move || {
                                let o = c_paper.update_render_options_3d(|o| {
                                    o.preview_backdrop = PreviewBackdrop3D::PaperLight;
                                });
                                w3d.render_opts.set(o);
                            },
                        ))
                        .child(b3d_toggle(
                            "暗棚",
                            move || {
                                w3d.render_opts.get().preview_backdrop
                                    == PreviewBackdrop3D::StudioDark
                            },
                            move || {
                                let o = c_dark.update_render_options_3d(|o| {
                                    o.preview_backdrop = PreviewBackdrop3D::StudioDark;
                                });
                                w3d.render_opts.set(o);
                            },
                        ))
                        .child(b3d_toggle(
                            "绿幕",
                            move || {
                                w3d.render_opts.get().preview_backdrop
                                    == PreviewBackdrop3D::ChromaGreen
                            },
                            move || {
                                let o = c_green.update_render_options_3d(|o| {
                                    o.preview_backdrop = PreviewBackdrop3D::ChromaGreen;
                                });
                                w3d.render_opts.set(o);
                            },
                        ))
                        .child(
                            view()
                                .px(px(8.0))
                                .py(px(2.0))
                                .rounded(px(B3D_CONTROL_RADIUS))
                                .bg(rgb(B3D_ACCENT))
                                .cursor_pointer()
                                .hover(|s| s.bg(rgb(B3D_ACCENT_SOFT)))
                                .on_press(move || {
                                    c_exit.toggle_preview_2d_3d();
                                    w3d.render_opts.set(c_exit.render_options_3d());
                                    w3d.set_hint("已退出渲染预览");
                                })
                                .child(
                                    text("退出预览")
                                        .text_xs()
                                        .font_weight(FontWeight::MEDIUM)
                                        .text_color(rgb(0xffffff)),
                                ),
                        ),
                ),
        )
}

fn top_left_hud(controller: AppController, ui: WorkbenchSignals) -> impl IntoElement {
    let w3d = ui.w3d;
    view()
        .absolute()
        .top(px(10.0))
        .left(px(54.0))
        .flex()
        .flex_col()
        .gap(px(2.0))
        .pointer_events(PointerEvents::None)
        .child(
            text(move || w3d.view_label.get())
                .text_xs()
                .font_weight(FontWeight::MEDIUM)
                .text_color(rgb(B3D_TEXT_PRIMARY)),
        )
        .child(
            text(move || {
                let name = active_selection_name(&controller, ui);
                let frame = w3d.timeline.get().frame;
                SharedString::from(format!("({frame}) Collection | {name}"))
            })
            .text_xs()
            .text_color(rgb(B3D_TEXT_SECONDARY)),
        )
}

fn tool_shelf(ui: WorkbenchSignals) -> impl IntoElement {
    let w3d = ui.w3d;
    view()
        .absolute()
        .top(px(10.0))
        .left(px(10.0))
        .flex()
        .flex_col()
        .p(px(3.0))
        .gap(px(3.0))
        .rounded(px(B3D_RADIUS))
        .bg(rgb(B3D_BG_PANEL))
        .border(px(1.0))
        .border_color(rgb(B3D_BORDER))
        .pointer_events(PointerEvents::Auto)
        .children(Tool3D::ALL.iter().copied().map(move |tool| {
            view()
                .w(px(28.0))
                .h(px(28.0))
                .rounded(px(B3D_CONTROL_RADIUS))
                .items_center()
                .justify_center()
                .cursor_pointer()
                .bg(move || {
                    rgb(if w3d.tool.get() == tool {
                        B3D_ACCENT
                    } else {
                        B3D_BG_SUBPANEL
                    })
                })
                .hover(|s| s.bg(rgb(B3D_BG_HOVER)))
                .active(|s| s.bg(rgb(B3D_BG_PRESSED)))
                .on_press(move || {
                    w3d.tool.set(tool);
                    let msg = match tool {
                        Tool3D::Select | Tool3D::Move | Tool3D::Transform => {
                            "移动工具：左键点选人物，拖动红 X / 绿 Y / 蓝 Z 轴移动".to_owned()
                        }
                        Tool3D::Rotate => "旋转工具：拖动人物红 X / 绿 Y / 蓝 Z 轴旋转".to_owned(),
                        Tool3D::Scale => {
                            "缩放工具：拖动人物红 X / 绿 Y / 蓝 Z 轴缩放（Shift 等比）".to_owned()
                        }
                        _ => format!("占位：{}工具（功能待接入）", tool.label()),
                    };
                    w3d.set_hint(msg);
                })
                .child(text(tool.glyph()).text_sm().text_color(move || {
                    rgb(if w3d.tool.get() == tool {
                        0xffffff
                    } else {
                        B3D_TEXT_PRIMARY
                    })
                }))
        }))
}

fn nav_circle_btn(glyph: &'static str, on_click: impl Fn() + 'static) -> impl IntoElement {
    view()
        .w(px(26.0))
        .h(px(26.0))
        .rounded(px(999.0))
        .bg(rgb(B3D_BG_PANEL))
        .border(px(1.0))
        .border_color(rgb(B3D_BORDER))
        .items_center()
        .justify_center()
        .cursor_pointer()
        .hover(|s| s.bg(rgb(B3D_BG_HOVER)))
        .active(|s| s.bg(rgb(B3D_BG_PRESSED)))
        .on_press(on_click)
        .child(text(glyph).text_xs().text_color(rgb(B3D_TEXT_PRIMARY)))
}

/// Keeps the top-right 98×98 area clear for the GPU-rendered 3D rotating axis gizmo.
fn top_right_navigation(nav_ctrl: AppController, ui: WorkbenchSignals) -> impl IntoElement {
    let w3d = ui.w3d;
    let zoom_in = nav_ctrl.clone();
    let zoom_out = nav_ctrl.clone();
    let home_ctrl = nav_ctrl.clone();
    let cam_preview_ctrl = nav_ctrl.clone();
    let ortho_ctrl = nav_ctrl;

    view()
        .absolute()
        .top(px(0.0))
        .left(px(0.0))
        .right(px(0.0))
        .bottom(px(0.0))
        .pointer_events(PointerEvents::None)
        // Options pill positioned cleanly to the left of the GPU axis gizmo
        .child(
            view()
                .absolute()
                .top(px(10.0))
                .right(px(102.0))
                .px(px(8.0))
                .py(px(2.0))
                .rounded(px(B3D_CONTROL_RADIUS))
                .bg(rgb(B3D_BG_PANEL))
                .border(px(1.0))
                .border_color(rgb(B3D_BORDER))
                .cursor_pointer()
                .pointer_events(PointerEvents::Auto)
                .hover(|s| s.bg(rgb(B3D_BG_HOVER)))
                .on_press(move || w3d.set_hint("占位：视口选项菜单（工具设置待接入）"))
                .child(text("选项 ∨").text_xs().text_color(rgb(B3D_TEXT_SECONDARY))),
        )
        // Quick vertical viewport action buttons positioned below the GPU axis gizmo
        .child(
            view()
                .absolute()
                .top(px(102.0))
                .right(px(12.0))
                .flex()
                .flex_col()
                .items_center()
                .gap(px(4.0))
                .pointer_events(PointerEvents::Auto)
                .child(nav_circle_btn("+", move || {
                    zoom_in.nudge_zoom(1.0);
                }))
                .child(nav_circle_btn("−", move || {
                    zoom_out.nudge_zoom(-1.0);
                }))
                .child(nav_circle_btn("⌖", move || {
                    home_ctrl.reset_camera_and_pose();
                    w3d.ortho_view.set(false);
                    w3d.view_label.set(SharedString::from("用户透视"));
                    w3d.set_hint("已适配 3D 视口");
                }))
                .child(nav_circle_btn("📷", move || {
                    let on = cam_preview_ctrl.toggle_preview_2d_3d();
                    w3d.render_opts.set(cam_preview_ctrl.render_options_3d());
                    w3d.set_hint(if on {
                        "已切换至渲染相机视角预览"
                    } else {
                        "已退出渲染预览"
                    });
                }))
                .child(nav_circle_btn("⊞", move || {
                    let next_ortho = ortho_ctrl.toggle_camera_ortho_3d();
                    w3d.ortho_view.set(next_ortho);
                    w3d.view_label.set(SharedString::from(if next_ortho {
                        "用户正交"
                    } else {
                        "用户透视"
                    }));
                    w3d.set_hint(if next_ortho {
                        "已切换至正交视图（再点 ⊞ 切回透视视图）"
                    } else {
                        "已切换至透视视图"
                    });
                })),
        )
}
