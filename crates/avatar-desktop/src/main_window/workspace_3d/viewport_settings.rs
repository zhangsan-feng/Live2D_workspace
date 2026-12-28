//! Quick viewport display, shading, preview and layout controls in the right properties dock.

use avatar_core::scene3d::{PreviewCameraSource3D, ShadingStyle3D};
use nsh_core::prelude::*;

use super::{b3d_toggle, core::PropertiesTab3D, properties_panels::panel_card};
use crate::core::AppController;
use crate::main_window::{WorkbenchSignals, widgets::*};

fn control_group(title: &'static str) -> View {
    panel_card().p(px(8.0)).gap(px(6.0)).child(
        text(title)
            .text_xs()
            .font_weight(FontWeight::MEDIUM)
            .text_color(rgb(B3D_TEXT_PRIMARY)),
    )
}

fn control_row() -> View {
    view().flex().flex_row().flex_wrap().w_full().gap(px(4.0))
}

pub(super) fn viewport_settings(
    controller: AppController,
    ui: WorkbenchSignals,
) -> impl IntoElement {
    let w3d = ui.w3d;
    let c_outline = controller.clone();
    let c_tex = controller.clone();
    let c_bones = controller.clone();
    let c_cam_gizmo = controller.clone();
    let c_light_gizmo = controller.clone();
    let c_cam_box = controller.clone();
    let c_pip = controller.clone();
    let c_preview = controller.clone();
    let c_pet = controller.clone();
    let c_shading = controller;

    let shading_choices: [(&str, ShadingStyle3D); 4] = [
        ("三渲二", ShadingStyle3D::Toon2D),
        ("标准", ShadingStyle3D::Standard),
        ("无光", ShadingStyle3D::FlatUnlit),
        ("白模", ShadingStyle3D::Clay),
    ];

    view()
        .flex()
        .flex_col()
        .w_full()
        .gap(px(6.0))
        .child(
            control_group("视口显示").child(
                control_row()
                    .child(b3d_toggle(
                        "描边",
                        move || w3d.render_opts.get().outline_enabled,
                        move || {
                            let o = c_outline.update_render_options_3d(|o| {
                                o.outline_enabled = !o.outline_enabled
                            });
                            w3d.render_opts.set(o);
                        },
                    ))
                    .child(b3d_toggle(
                        "贴图",
                        move || w3d.render_opts.get().textures_enabled,
                        move || {
                            let o = c_tex.update_render_options_3d(|o| {
                                o.textures_enabled = !o.textures_enabled
                            });
                            w3d.render_opts.set(o);
                        },
                    ))
                    .child(b3d_toggle(
                        "骨骼",
                        move || w3d.render_opts.get().show_bones,
                        move || {
                            let o =
                                c_bones.update_render_options_3d(|o| o.show_bones = !o.show_bones);
                            w3d.render_opts.set(o);
                            w3d.set_hint(if o.show_bones {
                                "已开启 3D 骨骼显示（右侧「骨」页可调姿态）"
                            } else {
                                "已隐藏 3D 骨骼显示"
                            });
                        },
                    ))
                    .child(b3d_toggle(
                        "相机标",
                        move || w3d.render_opts.get().show_camera_gizmo,
                        move || {
                            let o = c_cam_gizmo.update_render_options_3d(|o| {
                                o.show_camera_gizmo = !o.show_camera_gizmo;
                            });
                            w3d.render_opts.set(o);
                        },
                    ))
                    .child(b3d_toggle(
                        "灯光标",
                        move || w3d.render_opts.get().show_light_gizmos,
                        move || {
                            let o = c_light_gizmo.update_render_options_3d(|o| {
                                o.show_light_gizmos = !o.show_light_gizmos;
                            });
                            w3d.render_opts.set(o);
                        },
                    )),
            ),
        )
        .child(control_group("着色模式").child(control_row().children(
            shading_choices.into_iter().map(move |(label, style)| {
                let c = c_shading.clone();
                b3d_toggle(
                    label,
                    move || w3d.render_opts.get().shading == style,
                    move || {
                        let o = c.update_render_options_3d(|o| o.shading = style);
                        w3d.render_opts.set(o);
                        w3d.set_hint(format!("着色模式：{label}"));
                    },
                )
            }),
        )))
        .child(
            control_group("渲染预览").child(
                control_row()
                    .child(b3d_toggle(
                        "指定相机",
                        move || {
                            w3d.render_opts.get().preview_camera_source
                                == PreviewCameraSource3D::CustomCamera
                        },
                        move || {
                            let next = if w3d.render_opts.get().preview_camera_source
                                == PreviewCameraSource3D::CustomCamera
                            {
                                PreviewCameraSource3D::FollowViewport
                            } else {
                                PreviewCameraSource3D::CustomCamera
                            };
                            let o = c_cam_box.set_preview_camera_source_3d(next);
                            w3d.render_opts.set(o);
                            w3d.props_tab.set(PropertiesTab3D::Render);
                            w3d.set_hint(if next == PreviewCameraSource3D::CustomCamera {
                                "已切换至指定相机：可在右侧「渲」面板或预览框内调机位"
                            } else {
                                "已恢复默认跟随视角渲染预览"
                            });
                        },
                    ))
                    .child(b3d_toggle(
                        "渲染预览",
                        move || w3d.render_opts.get().preview_panel_open,
                        move || {
                            let o = c_pip.update_render_options_3d(|o| {
                                o.preview_panel_open = !o.preview_panel_open;
                            });
                            w3d.render_opts.set(o);
                            if o.preview_panel_open {
                                w3d.props_tab.set(PropertiesTab3D::Render);
                                w3d.set_hint("已开启实时渲染预览");
                            } else {
                                w3d.set_hint("已关闭实时渲染预览");
                            }
                        },
                    ))
                    .child(b3d_toggle(
                        "全屏预览",
                        move || w3d.render_opts.get().preview_2d_mode,
                        move || {
                            let on = c_preview.toggle_preview_2d_3d();
                            let opts = c_preview.render_options_3d();
                            w3d.render_opts.set(opts);
                            w3d.set_hint(if on {
                                "渲染预览（渲染相机视角）：中键/滚轮可直接微调相机机位"
                            } else {
                                "已返回 3D 编辑视口"
                            });
                        },
                    ))
                    .child(b3d_toggle(
                        "桌宠输出",
                        move || ui.pet_open.get(),
                        move || {
                            let opened = ui.toggle_pet(&c_pet);
                            w3d.set_hint(if opened {
                                "已开启通用桌宠输出（在「输」页可切换 3D 转 2D / 2D 输出源）"
                            } else {
                                "已关闭桌宠输出"
                            });
                        },
                    )),
            ),
        )
        .child(
            control_group("工作区布局").child(control_row().child(b3d_toggle(
                "时间轴",
                move || w3d.timeline_open.get(),
                move || w3d.timeline_open.set(!w3d.timeline_open.get()),
            ))),
        )
}
