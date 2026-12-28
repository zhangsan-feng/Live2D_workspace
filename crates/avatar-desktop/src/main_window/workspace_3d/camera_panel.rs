//! Dedicated 3D Render Camera position, framing presets, and 2D Render Preview controls.

use avatar_core::scene3d::{CameraFraming3D, PreviewBackdrop3D, PreviewCameraSource3D};
use nsh_core::prelude::*;

use super::{b3d_action, b3d_toggle, properties_panels::panel_card};
use crate::core::AppController;
use crate::main_window::{WorkbenchSignals, widgets::*};

fn cam_stepper(
    label: &'static str,
    readout: impl Fn() -> SharedString + 'static,
    on_dec: impl Fn() + 'static,
    on_inc: impl Fn() + 'static,
) -> impl IntoElement {
    view()
        .flex()
        .flex_row()
        .w_full()
        .items_center()
        .gap(px(4.0))
        .child(
            view()
                .w(px(62.0))
                .flex_none()
                .child(text(label).text_xs().text_color(rgb(B3D_TEXT_SECONDARY))),
        )
        .child(b3d_action("−", on_dec))
        .child(
            view()
                .flex_1()
                .h(px(20.0))
                .items_center()
                .justify_center()
                .rounded(px(B3D_CONTROL_RADIUS))
                .bg(rgb(B3D_BG_FIELD))
                .border(px(1.0))
                .border_color(rgb(B3D_BORDER))
                .child(text(readout).text_xs().text_color(rgb(B3D_TEXT_PRIMARY))),
        )
        .child(b3d_action("+", on_inc))
}

pub(super) fn camera_preview_panel(
    controller: AppController,
    ui: WorkbenchSignals,
) -> impl IntoElement {
    let w3d = ui.w3d;
    let c_preview = controller.clone();
    let c_follow = controller.clone();
    let c_custom = controller.clone();
    let c_bg_paper = controller.clone();
    let c_bg_dark = controller.clone();
    let c_bg_green = controller.clone();
    let c_bg_trans = controller.clone();
    let c_cam_card = controller;

    view()
        .flex()
        .flex_col()
        .w_full()
        .gap(px(6.0))
        // Render Preview mode & Backdrop
        .child(
            panel_card()
                .p(px(8.0))
                .gap(px(6.0))
                .child(
                    text("渲染预览相机来源与底色")
                        .text_xs()
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(rgb(B3D_TEXT_PRIMARY)),
                )
                .child(
                    view()
                        .flex()
                        .flex_row()
                        .gap(px(4.0))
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
                            },
                        ))
                        .child(b3d_toggle(
                            "全屏预览",
                            move || w3d.render_opts.get().preview_2d_mode,
                            move || {
                                let on = c_preview.toggle_preview_2d_3d();
                                w3d.render_opts.set(c_preview.render_options_3d());
                                w3d.set_hint(if on {
                                    "全屏渲染预览中：中键/滚轮可直接微调视角"
                                } else {
                                    "已返回 3D 编辑视口"
                                });
                            },
                        )),
                )
                .child(
                    view()
                        .flex()
                        .flex_row()
                        .gap(px(3.0))
                        .child(b3d_toggle(
                            "纸白底",
                            move || {
                                w3d.render_opts.get().preview_backdrop
                                    == PreviewBackdrop3D::PaperLight
                            },
                            move || {
                                let o = c_bg_paper.update_render_options_3d(|o| {
                                    o.preview_backdrop = PreviewBackdrop3D::PaperLight;
                                });
                                w3d.render_opts.set(o);
                            },
                        ))
                        .child(b3d_toggle(
                            "暗棚底",
                            move || {
                                w3d.render_opts.get().preview_backdrop
                                    == PreviewBackdrop3D::StudioDark
                            },
                            move || {
                                let o = c_bg_dark.update_render_options_3d(|o| {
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
                                let o = c_bg_green.update_render_options_3d(|o| {
                                    o.preview_backdrop = PreviewBackdrop3D::ChromaGreen;
                                });
                                w3d.render_opts.set(o);
                            },
                        ))
                        .child(b3d_toggle(
                            "透明",
                            move || {
                                w3d.render_opts.get().preview_backdrop
                                    == PreviewBackdrop3D::Transparent
                            },
                            move || {
                                let o = c_bg_trans.update_render_options_3d(|o| {
                                    o.preview_backdrop = PreviewBackdrop3D::Transparent;
                                });
                                w3d.render_opts.set(o);
                            },
                        )),
                ),
        )
        .child(custom_camera_card(c_cam_card, ui))
}

pub(super) fn custom_camera_card(
    controller: AppController,
    ui: WorkbenchSignals,
) -> impl IntoElement {
    let w3d = ui.w3d;
    let c_gizmo = controller.clone();
    let c_from_view = controller.clone();
    let c_to_view = controller.clone();
    let c_full = controller.clone();
    let c_upper = controller.clone();
    let c_face = controller.clone();
    let c_side = controller.clone();
    let c_eye = controller.clone();
    let c_tx_d = controller.clone();
    let c_tx_i = controller.clone();
    let c_tx_r = controller.clone();
    let c_ty_d = controller.clone();
    let c_ty_i = controller.clone();
    let c_ty_r = controller.clone();
    let c_tz_d = controller.clone();
    let c_tz_i = controller.clone();
    let c_tz_r = controller.clone();
    let c_yaw_d = controller.clone();
    let c_yaw_i = controller.clone();
    let c_yaw_r = controller.clone();
    let c_pit_d = controller.clone();
    let c_pit_i = controller.clone();
    let c_pit_r = controller.clone();
    let c_dis_d = controller.clone();
    let c_dis_i = controller.clone();
    let c_dis_r = controller.clone();
    let c_ortho = controller.clone();
    let c_ortho_r = controller;

    panel_card()
        .p(px(8.0))
        .gap(px(5.0))
        .child(
            view()
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .child(
                    text("指定相机位置与构图")
                        .text_xs()
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(rgb(B3D_TEXT_PRIMARY)),
                )
                .child(b3d_toggle(
                    "相机框线",
                    move || w3d.render_opts.get().show_camera_gizmo,
                    move || {
                        let o = c_gizmo.update_render_options_3d(|o| {
                            o.show_camera_gizmo = !o.show_camera_gizmo;
                        });
                        w3d.render_opts.set(o);
                    },
                )),
        )
                .child(
                    text(move || {
                        let _ = w3d.camera_rev.get();
                        let (eye, _, _, _) = c_eye.render_camera_3d().basis();
                        SharedString::from(format!(
                            "机位 XYZ: ({:.2}, {:.2}, {:.2})",
                            eye[0], eye[1], eye[2]
                        ))
                    })
                    .text_xs()
                    .text_color(rgb(B3D_ORANGE)),
                )
                .child(
                    view()
                        .flex()
                        .flex_row()
                        .gap(px(4.0))
                        .child(b3d_action("当前视角设为相机", move || {
                            c_from_view.set_render_camera_from_view_3d();
                            w3d.set_hint("已将当前编辑视角保存为渲染相机位置");
                        }))
                        .child(b3d_action("定位到相机", move || {
                            c_to_view.jump_view_to_render_camera_3d();
                            w3d.set_hint("编辑视角已对齐到渲染相机");
                        })),
                )
                .child(
                    view()
                        .flex()
                        .flex_row()
                        .gap(px(3.0))
                        .child(b3d_action("全身", move || {
                            c_full.apply_render_camera_framing_3d(CameraFraming3D::FullBody);
                            w3d.set_hint("渲染相机：正面全身构图");
                        }))
                        .child(b3d_action("半身", move || {
                            c_upper.apply_render_camera_framing_3d(CameraFraming3D::UpperBody);
                            w3d.set_hint("渲染相机：半身构图");
                        }))
                        .child(b3d_action("特写", move || {
                            c_face.apply_render_camera_framing_3d(CameraFraming3D::FaceCloseUp);
                            w3d.set_hint("渲染相机：面部特写构图");
                        }))
                        .child(b3d_action("45°侧颜", move || {
                            c_side
                                .apply_render_camera_framing_3d(CameraFraming3D::SideThreeQuarter);
                            w3d.set_hint("渲染相机：45° 侧颜构图");
                        })),
                )
                .child(cam_stepper(
                    "目标 X",
                    move || {
                        let _ = w3d.camera_rev.get();
                        SharedString::from(format!("{:.2}", c_tx_r.render_camera_3d().target[0]))
                    },
                    move || c_tx_d.nudge_render_camera_3d([-0.08, 0.0, 0.0], 0.0, 0.0, 0.0, false),
                    move || c_tx_i.nudge_render_camera_3d([0.08, 0.0, 0.0], 0.0, 0.0, 0.0, false),
                ))
                .child(cam_stepper(
                    "目标 Y",
                    move || {
                        let _ = w3d.camera_rev.get();
                        SharedString::from(format!("{:.2}", c_ty_r.render_camera_3d().target[1]))
                    },
                    move || c_ty_d.nudge_render_camera_3d([0.0, -0.08, 0.0], 0.0, 0.0, 0.0, false),
                    move || c_ty_i.nudge_render_camera_3d([0.0, 0.08, 0.0], 0.0, 0.0, 0.0, false),
                ))
                .child(cam_stepper(
                    "目标 Z",
                    move || {
                        let _ = w3d.camera_rev.get();
                        SharedString::from(format!("{:.2}", c_tz_r.render_camera_3d().target[2]))
                    },
                    move || c_tz_d.nudge_render_camera_3d([0.0, 0.0, -0.08], 0.0, 0.0, 0.0, false),
                    move || c_tz_i.nudge_render_camera_3d([0.0, 0.0, 0.08], 0.0, 0.0, 0.0, false),
                ))
                .child(cam_stepper(
                    "水平角",
                    move || {
                        let _ = w3d.camera_rev.get();
                        let deg = c_yaw_r.render_camera_3d().yaw.to_degrees();
                        SharedString::from(format!("{deg:.0}°"))
                    },
                    move || c_yaw_d.nudge_render_camera_3d([0.0; 3], -10.0, 0.0, 0.0, false),
                    move || c_yaw_i.nudge_render_camera_3d([0.0; 3], 10.0, 0.0, 0.0, false),
                ))
                .child(cam_stepper(
                    "俯仰角",
                    move || {
                        let _ = w3d.camera_rev.get();
                        let deg = c_pit_r.render_camera_3d().pitch.to_degrees();
                        SharedString::from(format!("{deg:.0}°"))
                    },
                    move || c_pit_d.nudge_render_camera_3d([0.0; 3], 0.0, -6.0, 0.0, false),
                    move || c_pit_i.nudge_render_camera_3d([0.0; 3], 0.0, 6.0, 0.0, false),
                ))
                .child(cam_stepper(
                    "机位距离",
                    move || {
                        let _ = w3d.camera_rev.get();
                        SharedString::from(format!("{:.2}", c_dis_r.render_camera_3d().distance))
                    },
                    move || c_dis_d.nudge_render_camera_3d([0.0; 3], 0.0, 0.0, 1.0, false),
                    move || c_dis_i.nudge_render_camera_3d([0.0; 3], 0.0, 0.0, -1.0, false),
                ))
                .child(
                    view()
                        .flex()
                        .flex_row()
                        .items_center()
                        .justify_between()
                        .child(text("投影方式").text_xs().text_color(rgb(B3D_TEXT_SECONDARY)))
                        .child(b3d_action("切换透视 / 正交", move || {
                            c_ortho.nudge_render_camera_3d([0.0; 3], 0.0, 0.0, 0.0, true);
                        }))
                        .child(
                            text(move || {
                                let _ = w3d.camera_rev.get();
                                SharedString::from(if c_ortho_r.render_camera_3d().orthographic {
                                    "正交"
                                } else {
                                    "透视"
                                })
                            })
                            .text_xs()
                            .text_color(rgb(B3D_TEXT_PRIMARY)),
                        ),
                )
}
