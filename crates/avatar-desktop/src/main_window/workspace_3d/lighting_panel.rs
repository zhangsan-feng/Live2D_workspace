//! 3D-to-2D NPR cel-shading controls and full 3D lighting editor panels.

use avatar_core::{
    LightRig,
    scene3d::{PreviewCameraSource3D, ShadingStyle3D},
};
use nsh_core::prelude::*;

use super::{b3d_action, b3d_toggle, camera_panel, properties_panels::panel_card};
use crate::core::AppController;
use crate::main_window::{WorkbenchSignals, widgets::*};

fn stepper_row(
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
                .w(px(64.0))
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

pub(super) fn render_npr_panel(controller: AppController, ui: WorkbenchSignals) -> impl IntoElement {
    let w3d = ui.w3d;
    let c_preview = controller.clone();
    let c_toon = controller.clone();
    let c_std = controller.clone();
    let c_flat = controller.clone();
    let c_clay = controller.clone();
    let c_outline = controller.clone();
    let c_ow_dec = controller.clone();
    let c_ow_inc = controller.clone();
    let c_th_dec = controller.clone();
    let c_th_inc = controller.clone();
    let c_sf_dec = controller.clone();
    let c_sf_inc = controller.clone();
    let c_rim_dec = controller.clone();
    let c_rim_inc = controller.clone();
    let c_tint_cool = controller.clone();
    let c_tint_warm = controller.clone();
    let c_tint_blue = controller.clone();
    let c_camera = controller.clone();
    let c_light = controller;

    view()
        .flex()
        .flex_col()
        .w_full()
        .gap(px(6.0))
        // 3D-to-2D Preview card
        .child(
            panel_card()
                .p(px(8.0))
                .gap(px(6.0))
                .child(
                    text("3D 渲染 2D · 预览")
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
                            "2D 成片预览",
                            move || w3d.render_opts.get().preview_2d_mode,
                            move || {
                                let opts = c_preview.update_render_options_3d(|o| {
                                    o.preview_2d_mode = !o.preview_2d_mode;
                                });
                                w3d.render_opts.set(opts);
                                w3d.set_hint(if opts.preview_2d_mode {
                                    "已开启 2D 成片预览（隐藏网格/轴球/骨骼）"
                                } else {
                                    "已退出 2D 成片预览"
                                });
                            },
                        ))
                        .child(b3d_toggle(
                            "外描边",
                            move || w3d.render_opts.get().outline_enabled,
                            move || {
                                let opts = c_outline.update_render_options_3d(|o| {
                                    o.outline_enabled = !o.outline_enabled;
                                });
                                w3d.render_opts.set(opts);
                            },
                        )),
                )
                .child(
                    view()
                        .flex()
                        .flex_row()
                        .gap(px(3.0))
                        .child(b3d_toggle(
                            "三渲二",
                            move || w3d.render_opts.get().shading == ShadingStyle3D::Toon2D,
                            move || {
                                let o = c_toon
                                    .update_render_options_3d(|o| o.shading = ShadingStyle3D::Toon2D);
                                w3d.render_opts.set(o);
                            },
                        ))
                        .child(b3d_toggle(
                            "标准",
                            move || w3d.render_opts.get().shading == ShadingStyle3D::Standard,
                            move || {
                                let o = c_std.update_render_options_3d(|o| {
                                    o.shading = ShadingStyle3D::Standard
                                });
                                w3d.render_opts.set(o);
                            },
                        ))
                        .child(b3d_toggle(
                            "无光",
                            move || w3d.render_opts.get().shading == ShadingStyle3D::FlatUnlit,
                            move || {
                                let o = c_flat.update_render_options_3d(|o| {
                                    o.shading = ShadingStyle3D::FlatUnlit
                                });
                                w3d.render_opts.set(o);
                            },
                        ))
                        .child(b3d_toggle(
                            "白模",
                            move || w3d.render_opts.get().shading == ShadingStyle3D::Clay,
                            move || {
                                let o = c_clay
                                    .update_render_options_3d(|o| o.shading = ShadingStyle3D::Clay);
                                w3d.render_opts.set(o);
                            },
                        )),
                ),
        )
        // Custom Render Camera position controls (shown when `指定相机` is active)
        .child(when(
            move || {
                w3d.render_opts.get().preview_camera_source == PreviewCameraSource3D::CustomCamera
            },
            move || camera_panel::custom_camera_card(c_camera.clone(), ui),
        ))
        // NPR Cel Shading parameters
        .child(
            panel_card()
                .p(px(8.0))
                .gap(px(5.0))
                .child(
                    text("卡通着色与描边参数")
                        .text_xs()
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(rgb(B3D_TEXT_PRIMARY)),
                )
                .child(stepper_row(
                    "描边线宽",
                    move || SharedString::from(format!("{:.4}", w3d.render_opts.get().outline_width)),
                    move || {
                        let o = c_ow_dec.update_render_options_3d(|o| {
                            o.outline_width = (o.outline_width - 0.0006).clamp(0.0, 0.02);
                        });
                        w3d.render_opts.set(o);
                    },
                    move || {
                        let o = c_ow_inc.update_render_options_3d(|o| {
                            o.outline_width = (o.outline_width + 0.0006).clamp(0.0, 0.02);
                        });
                        w3d.render_opts.set(o);
                    },
                ))
                .child(stepper_row(
                    "明暗阈值",
                    move || {
                        SharedString::from(format!("{:.2}", w3d.render_opts.get().toon_threshold))
                    },
                    move || {
                        let o = c_th_dec.update_render_options_3d(|o| {
                            o.toon_threshold = (o.toon_threshold - 0.04).clamp(0.1, 0.9);
                        });
                        w3d.render_opts.set(o);
                    },
                    move || {
                        let o = c_th_inc.update_render_options_3d(|o| {
                            o.toon_threshold = (o.toon_threshold + 0.04).clamp(0.1, 0.9);
                        });
                        w3d.render_opts.set(o);
                    },
                ))
                .child(stepper_row(
                    "柔边过渡",
                    move || {
                        SharedString::from(format!("{:.2}", w3d.render_opts.get().toon_softness))
                    },
                    move || {
                        let o = c_sf_dec.update_render_options_3d(|o| {
                            o.toon_softness = (o.toon_softness - 0.02).clamp(0.01, 0.35);
                        });
                        w3d.render_opts.set(o);
                    },
                    move || {
                        let o = c_sf_inc.update_render_options_3d(|o| {
                            o.toon_softness = (o.toon_softness + 0.02).clamp(0.01, 0.35);
                        });
                        w3d.render_opts.set(o);
                    },
                ))
                .child(stepper_row(
                    "边缘轮廓光",
                    move || SharedString::from(format!("{:.2}", w3d.render_opts.get().rim_strength)),
                    move || {
                        let o = c_rim_dec.update_render_options_3d(|o| {
                            o.rim_strength = (o.rim_strength - 0.08).clamp(0.0, 1.2);
                        });
                        w3d.render_opts.set(o);
                    },
                    move || {
                        let o = c_rim_inc.update_render_options_3d(|o| {
                            o.rim_strength = (o.rim_strength + 0.08).clamp(0.0, 1.2);
                        });
                        w3d.render_opts.set(o);
                    },
                ))
                .child(
                    view()
                        .flex()
                        .flex_row()
                        .gap(px(4.0))
                        .child(b3d_action("冷紫暗部", move || {
                            let o = c_tint_cool.update_render_options_3d(|o| {
                                o.toon_shadow_tint = [0.78, 0.72, 0.86];
                            });
                            w3d.render_opts.set(o);
                        }))
                        .child(b3d_action("暖肤暗部", move || {
                            let o = c_tint_warm.update_render_options_3d(|o| {
                                o.toon_shadow_tint = [0.86, 0.72, 0.68];
                            });
                            w3d.render_opts.set(o);
                        }))
                        .child(b3d_action("清蓝暗部", move || {
                            let o = c_tint_blue.update_render_options_3d(|o| {
                                o.toon_shadow_tint = [0.68, 0.76, 0.90];
                            });
                            w3d.render_opts.set(o);
                        })),
                ),
        )
        .child(lighting_card(c_light, ui))
}

pub(super) fn lighting_card(controller: AppController, ui: WorkbenchSignals) -> impl IntoElement {
    let w3d = ui.w3d;
    let c_toggle = controller.clone();
    let c_gizmos = controller.clone();
    let c_anime = controller.clone();
    let c_studio = controller.clone();
    let c_neon = controller.clone();
    let c_dram = controller.clone();
    let c_az_dec = controller.clone();
    let c_az_inc = controller.clone();
    let c_el_dec = controller.clone();
    let c_el_inc = controller.clone();
    let c_k_dec = controller.clone();
    let c_k_inc = controller.clone();
    let c_a_dec = controller.clone();
    let c_a_inc = controller.clone();
    let c_front = controller.clone();
    let c_side = controller.clone();
    let c_back = controller;

    let apply_preset = move |c: &AppController, rig: LightRig, label: &'static str| {
        w3d.light_key_intensity.set(rig.key_light.intensity);
        w3d.light_ambient_intensity.set(rig.ambient.intensity);
        c.set_light_rig(rig);
        ui.lighting_on.set(true);
        w3d.set_hint(format!("灯光预设：{label}"));
    };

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
                    text("3D 场景灯光")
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
                            "显示光源",
                            move || w3d.render_opts.get().show_light_gizmos,
                            move || {
                                let o = c_gizmos.update_render_options_3d(|o| {
                                    o.show_light_gizmos = !o.show_light_gizmos;
                                });
                                w3d.render_opts.set(o);
                            },
                        ))
                        .child(b3d_toggle(
                            "光照开关",
                            move || ui.lighting_on.get(),
                            move || ui.lighting_on.set(c_toggle.toggle_lighting()),
                        )),
                ),
        )
        .child(
            view()
                .flex()
                .flex_row()
                .gap(px(3.0))
                .child(b3d_action("二次元光", move || {
                    apply_preset(&c_anime, LightRig::anime_soft(), "二次元柔光");
                }))
                .child(b3d_action("影棚光", move || {
                    apply_preset(&c_studio, LightRig::studio(), "影棚光");
                }))
                .child(b3d_action("霓虹", move || {
                    apply_preset(&c_neon, LightRig::broadcast_neon(), "霓虹轮廓光");
                }))
                .child(b3d_action("侧逆光", move || {
                    apply_preset(&c_dram, LightRig::dramatic_side(), "高反差侧光");
                })),
        )
        .child(
            view()
                .flex()
                .flex_row()
                .gap(px(3.0))
                .child(b3d_action("正面光", move || {
                    w3d.light_azimuth_deg.set(0.0);
                    w3d.light_elevation_deg.set(28.0);
                    c_front.set_key_light_angles_3d(0.0, 28.0);
                }))
                .child(b3d_action("45° 侧光", move || {
                    w3d.light_azimuth_deg.set(45.0);
                    w3d.light_elevation_deg.set(36.0);
                    c_side.set_key_light_angles_3d(45.0, 36.0);
                }))
                .child(b3d_action("逆光", move || {
                    w3d.light_azimuth_deg.set(165.0);
                    w3d.light_elevation_deg.set(32.0);
                    c_back.set_key_light_angles_3d(165.0, 32.0);
                })),
        )
        .child(stepper_row(
            "方位角",
            move || SharedString::from(format!("{:.0}°", w3d.light_azimuth_deg.get())),
            move || {
                let az = (w3d.light_azimuth_deg.get() - 15.0 + 180.0).rem_euclid(360.0) - 180.0;
                w3d.light_azimuth_deg.set(az);
                c_az_dec.set_key_light_angles_3d(az, w3d.light_elevation_deg.get());
            },
            move || {
                let az = (w3d.light_azimuth_deg.get() + 15.0 + 180.0).rem_euclid(360.0) - 180.0;
                w3d.light_azimuth_deg.set(az);
                c_az_inc.set_key_light_angles_3d(az, w3d.light_elevation_deg.get());
            },
        ))
        .child(stepper_row(
            "俯仰角",
            move || SharedString::from(format!("{:.0}°", w3d.light_elevation_deg.get())),
            move || {
                let el = (w3d.light_elevation_deg.get() - 10.0).clamp(-20.0, 85.0);
                w3d.light_elevation_deg.set(el);
                c_el_dec.set_key_light_angles_3d(w3d.light_azimuth_deg.get(), el);
            },
            move || {
                let el = (w3d.light_elevation_deg.get() + 10.0).clamp(-20.0, 85.0);
                w3d.light_elevation_deg.set(el);
                c_el_inc.set_key_light_angles_3d(w3d.light_azimuth_deg.get(), el);
            },
        ))
        .child(stepper_row(
            "主光强度",
            move || SharedString::from(format!("{:.2}", w3d.light_key_intensity.get())),
            move || {
                let k = (w3d.light_key_intensity.get() - 0.1).clamp(0.0, 2.0);
                w3d.light_key_intensity.set(k);
                c_k_dec.set_light_intensities_3d(k, w3d.light_ambient_intensity.get());
            },
            move || {
                let k = (w3d.light_key_intensity.get() + 0.1).clamp(0.0, 2.0);
                w3d.light_key_intensity.set(k);
                c_k_inc.set_light_intensities_3d(k, w3d.light_ambient_intensity.get());
            },
        ))
        .child(stepper_row(
            "环境补光",
            move || SharedString::from(format!("{:.2}", w3d.light_ambient_intensity.get())),
            move || {
                let a = (w3d.light_ambient_intensity.get() - 0.08).clamp(0.0, 1.5);
                w3d.light_ambient_intensity.set(a);
                c_a_dec.set_light_intensities_3d(w3d.light_key_intensity.get(), a);
            },
            move || {
                let a = (w3d.light_ambient_intensity.get() + 0.08).clamp(0.0, 1.5);
                w3d.light_ambient_intensity.set(a);
                c_a_inc.set_light_intensities_3d(w3d.light_key_intensity.get(), a);
            },
        ))
}
