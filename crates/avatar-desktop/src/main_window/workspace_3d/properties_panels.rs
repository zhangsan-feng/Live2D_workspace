//! Content panels for each vertical Properties tab in the Blender-style 3D workspace.

use avatar_core::{DisplayMode, PetOutputSource, RenderDimension};
use nsh_core::prelude::*;

use super::{
    active_selection_name, b3d_action, b3d_toggle, camera_panel,
    core::{
        OutlinerItem, PropertiesTab3D, SEC_ANIMATION, SEC_COLLECTIONS, SEC_CUSTOM, SEC_DELTA,
        SEC_INSTANCING, SEC_MOTION_PATHS, SEC_RELATIONS, SEC_SHADING, SEC_TRANSFORM, SEC_VIEWPORT,
        SEC_VISIBILITY, Tool3D,
    },
    lighting_panel, materials_panel, skeleton_panel, viewport_settings,
};
use crate::core::AppController;
use crate::main_window::{WorkbenchSignals, widgets::*};

pub(super) fn tab_content(
    tab: PropertiesTab3D,
    controller: AppController,
    ui: WorkbenchSignals,
) -> AnyElement {
    match tab {
        PropertiesTab3D::Viewport => {
            viewport_settings::viewport_settings(controller, ui).into_element()
        }
        PropertiesTab3D::Object => object_tab(controller, ui).into_element(),
        PropertiesTab3D::Render => lighting_panel::render_npr_panel(controller, ui).into_element(),
        PropertiesTab3D::World => lighting_panel::lighting_card(controller, ui).into_element(),
        PropertiesTab3D::Action => super::action_panel::action_panel(controller, ui).into_element(),
        PropertiesTab3D::Skeleton => skeleton_panel::skeleton_panel(controller, ui).into_element(),
        PropertiesTab3D::Material => {
            materials_panel::materials_panel(controller, ui).into_element()
        }
        PropertiesTab3D::Output | PropertiesTab3D::Data => {
            output_tab(controller, ui).into_element()
        }
        PropertiesTab3D::Tool | PropertiesTab3D::Scene => {
            tool_scene_tab(tab, controller, ui).into_element()
        }
        _ => generic_placeholder_tab(tab, ui).into_element(),
    }
}

pub(super) fn panel_card() -> View {
    view()
        .flex()
        .flex_col()
        .w_full()
        .rounded(px(B3D_RADIUS))
        .bg(rgb(B3D_BG_SUBPANEL))
        .border(px(1.0))
        .border_color(rgb(B3D_BORDER))
        .overflow_hidden()
}

fn accordion(
    ui: WorkbenchSignals,
    bit: u32,
    title: &'static str,
    body: impl Fn() -> AnyElement + 'static,
) -> impl IntoElement {
    let w3d = ui.w3d;
    panel_card()
        .child(
            view()
                .flex()
                .flex_row()
                .w_full()
                .h(px(24.0))
                .px(px(8.0))
                .gap(px(5.0))
                .items_center()
                .cursor_pointer()
                .bg(rgb(B3D_BG_SUBPANEL))
                .hover(|s| s.bg(rgb(B3D_BG_HOVER)))
                .on_press(move || w3d.toggle_section(bit))
                .child(
                    text(move || {
                        SharedString::from(if w3d.section_open(bit) { "▾" } else { "▸" })
                    })
                    .text_xs()
                    .text_color(rgb(B3D_TEXT_MUTED)),
                )
                .child(
                    text(title)
                        .text_xs()
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(rgb(B3D_TEXT_PRIMARY)),
                ),
        )
        .child(when(
            move || w3d.section_open(bit),
            move || {
                view()
                    .flex()
                    .flex_col()
                    .w_full()
                    .px(px(8.0))
                    .py(px(6.0))
                    .gap(px(4.0))
                    .bg(rgb(B3D_BG_PANEL))
                    .border_t(px(1.0))
                    .border_color(rgb(B3D_BORDER_DARK))
                    .child(body())
            },
        ))
}

fn value_row(label: &'static str, value: &'static str, locked_icon: bool) -> impl IntoElement {
    view()
        .flex()
        .flex_row()
        .w_full()
        .items_center()
        .gap(px(6.0))
        .child(
            view()
                .w(px(66.0))
                .flex_none()
                .child(text(label).text_xs().text_color(rgb(B3D_TEXT_SECONDARY))),
        )
        .child(
            view()
                .flex_1()
                .h(px(20.0))
                .px(px(8.0))
                .items_center()
                .justify_center()
                .rounded(px(B3D_CONTROL_RADIUS))
                .bg(rgb(B3D_BG_FIELD))
                .border(px(1.0))
                .border_color(rgb(B3D_BORDER))
                .child(text(value).text_xs().text_color(rgb(B3D_TEXT_PRIMARY))),
        )
        .child(when(
            move || locked_icon,
            move || text("🔓").text_xs().text_color(rgb(B3D_TEXT_MUTED)),
        ))
}

fn placeholder_note(msg: &'static str) -> AnyElement {
    text(msg)
        .text_xs()
        .text_color(rgb(B3D_TEXT_MUTED))
        .into_element()
}

fn active_model_index(controller: &AppController, ui: WorkbenchSignals) -> Option<usize> {
    let count = controller.objects_3d().len();
    if count == 0 {
        return None;
    }
    if let OutlinerItem::Model(i) = ui.w3d.selected.get()
        && i < count
    {
        return Some(i);
    }
    controller
        .selected_model_3d()
        .filter(|&i| i < count)
        .or(Some(0))
}

fn axis_stepper(
    label: &'static str,
    axis_color: u32,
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
                .w(px(58.0))
                .flex_none()
                .child(text(label).text_xs().text_color(rgb(axis_color))),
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

fn object_tab(controller: AppController, ui: WorkbenchSignals) -> impl IntoElement {
    let w3d = ui.w3d;
    let name_ctrl = controller.clone();
    let xform_ctrl = controller;

    view()
        .flex()
        .flex_col()
        .w_full()
        .gap(px(5.0))
        // Active object name field (matches Blender screenshot)
        .child(
            view()
                .flex()
                .flex_row()
                .w_full()
                .h(px(24.0))
                .px(px(8.0))
                .gap(px(6.0))
                .items_center()
                .rounded(px(B3D_CONTROL_RADIUS))
                .bg(rgb(B3D_BG_FIELD))
                .border(px(1.0))
                .border_color(rgb(B3D_BORDER))
                .child(text("◇").text_xs().text_color(rgb(B3D_ORANGE)))
                .child(
                    text(move || SharedString::from(active_selection_name(&name_ctrl, ui)))
                        .text_xs()
                        .truncate()
                        .text_color(rgb(B3D_TEXT_PRIMARY)),
                ),
        )
        // Transform accordion (expanded by default, live X/Y/Z controls for selected character)
        .child(accordion(ui, SEC_TRANSFORM, "变换 (Transform)", move || {
            let c_base = xform_ctrl.clone();
            let make_pos = |axis: usize, label: &'static str, color: u32| {
                let c_r = c_base.clone();
                let c_d = c_base.clone();
                let c_i = c_base.clone();
                axis_stepper(
                    label,
                    color,
                    move || {
                        let _ = ui.model_revision.get();
                        let val = active_model_index(&c_r, ui)
                            .map(|i| c_r.model_transform_3d(i).position[axis])
                            .unwrap_or(0.0);
                        SharedString::from(format!("{val:.2} m"))
                    },
                    move || {
                        if let Some(i) = active_model_index(&c_d, ui) {
                            let mut d = [0.0; 3];
                            d[axis] = -0.10;
                            c_d.nudge_model_transform_3d(i, d, [0.0; 3], [0.0; 3]);
                        }
                    },
                    move || {
                        if let Some(i) = active_model_index(&c_i, ui) {
                            let mut d = [0.0; 3];
                            d[axis] = 0.10;
                            c_i.nudge_model_transform_3d(i, d, [0.0; 3], [0.0; 3]);
                        }
                    },
                )
            };
            let make_rot = |axis: usize, label: &'static str, color: u32| {
                let c_r = c_base.clone();
                let c_d = c_base.clone();
                let c_i = c_base.clone();
                axis_stepper(
                    label,
                    color,
                    move || {
                        let _ = ui.model_revision.get();
                        let val = active_model_index(&c_r, ui)
                            .map(|i| c_r.model_transform_3d(i).rotation_deg[axis])
                            .unwrap_or(0.0);
                        SharedString::from(format!("{val:.0}°"))
                    },
                    move || {
                        if let Some(i) = active_model_index(&c_d, ui) {
                            let mut d = [0.0; 3];
                            d[axis] = -15.0;
                            c_d.nudge_model_transform_3d(i, [0.0; 3], d, [0.0; 3]);
                        }
                    },
                    move || {
                        if let Some(i) = active_model_index(&c_i, ui) {
                            let mut d = [0.0; 3];
                            d[axis] = 15.0;
                            c_i.nudge_model_transform_3d(i, [0.0; 3], d, [0.0; 3]);
                        }
                    },
                )
            };
            let make_scl = |axis: usize, label: &'static str, color: u32| {
                let c_r = c_base.clone();
                let c_d = c_base.clone();
                let c_i = c_base.clone();
                axis_stepper(
                    label,
                    color,
                    move || {
                        let _ = ui.model_revision.get();
                        let val = active_model_index(&c_r, ui)
                            .map(|i| c_r.model_transform_3d(i).scale[axis])
                            .unwrap_or(1.0);
                        SharedString::from(format!("{val:.2}"))
                    },
                    move || {
                        if let Some(i) = active_model_index(&c_d, ui) {
                            let mut d = [0.0; 3];
                            d[axis] = -0.10;
                            c_d.nudge_model_transform_3d(i, [0.0; 3], [0.0; 3], d);
                        }
                    },
                    move || {
                        if let Some(i) = active_model_index(&c_i, ui) {
                            let mut d = [0.0; 3];
                            d[axis] = 0.10;
                            c_i.nudge_model_transform_3d(i, [0.0; 3], [0.0; 3], d);
                        }
                    },
                )
            };
            let c_uni_d = c_base.clone();
            let c_uni_i = c_base.clone();
            let c_reset = c_base.clone();

            view()
                .flex()
                .flex_col()
                .w_full()
                .gap(px(3.0))
                .child(
                    view()
                        .flex()
                        .flex_row()
                        .gap(px(3.0))
                        .pb(px(3.0))
                        .child(b3d_toggle(
                            "移动",
                            move || !matches!(w3d.tool.get(), Tool3D::Rotate | Tool3D::Scale),
                            move || {
                                w3d.tool.set(Tool3D::Move);
                                w3d.set_hint("轴柄模式：拖动红 X / 绿 Y / 蓝 Z 轴移动人物");
                            },
                        ))
                        .child(b3d_toggle(
                            "旋转",
                            move || w3d.tool.get() == Tool3D::Rotate,
                            move || {
                                w3d.tool.set(Tool3D::Rotate);
                                w3d.set_hint("轴柄模式：拖动红 X / 绿 Y / 蓝 Z 轴旋转人物");
                            },
                        ))
                        .child(b3d_toggle(
                            "缩放",
                            move || w3d.tool.get() == Tool3D::Scale,
                            move || {
                                w3d.tool.set(Tool3D::Scale);
                                w3d.set_hint("轴柄模式：拖动红 X / 绿 Y / 蓝 Z 轴缩放（按住 Shift 等比）");
                            },
                        ))
                        .child(b3d_action("重置", move || {
                            if let Some(i) = active_model_index(&c_reset, ui) {
                                c_reset.reset_model_transform_3d(i);
                                w3d.set_hint("已重置人物位置、旋转与缩放");
                            }
                        })),
                )
                .child(make_pos(0, "位置 X", B3D_AXIS_X))
                .child(make_pos(1, "位置 Y", B3D_AXIS_Y))
                .child(make_pos(2, "位置 Z", B3D_AXIS_Z))
                .child(view().h(px(3.0)))
                .child(make_rot(0, "旋转 X", B3D_AXIS_X))
                .child(make_rot(1, "旋转 Y", B3D_AXIS_Y))
                .child(make_rot(2, "旋转 Z", B3D_AXIS_Z))
                .child(view().h(px(3.0)))
                .child(make_scl(0, "缩放 X", B3D_AXIS_X))
                .child(make_scl(1, "缩放 Y", B3D_AXIS_Y))
                .child(make_scl(2, "缩放 Z", B3D_AXIS_Z))
                .child(
                    view()
                        .flex()
                        .flex_row()
                        .gap(px(4.0))
                        .pt(px(2.0))
                        .child(b3d_action("等比缩小 −", move || {
                            if let Some(i) = active_model_index(&c_uni_d, ui) {
                                c_uni_d.nudge_model_transform_3d(i, [0.0; 3], [0.0; 3], [-0.10; 3]);
                            }
                        }))
                        .child(b3d_action("等比放大 +", move || {
                            if let Some(i) = active_model_index(&c_uni_i, ui) {
                                c_uni_i.nudge_model_transform_3d(i, [0.0; 3], [0.0; 3], [0.10; 3]);
                            }
                        })),
                )
                .into_element()
        }))
        .child(accordion(ui, SEC_DELTA, "增量变换 (Delta Transform)", || {
            placeholder_note("占位：增量位置 / 旋转 / 缩放偏移")
        }))
        .child(accordion(ui, SEC_RELATIONS, "关系 (Relations)", || {
            placeholder_note("占位：父级对象与追踪轴设置")
        }))
        .child(accordion(ui, SEC_COLLECTIONS, "集合 (Collections)", || {
            placeholder_note("所属集合：Collection（占位）")
        }))
        .child(accordion(ui, SEC_INSTANCING, "实例化 (Instancing)", || {
            placeholder_note("占位：无实例化")
        }))
        .child(accordion(ui, SEC_MOTION_PATHS, "运动路径 (Motion Paths)", || {
            placeholder_note("占位：运动轨迹可视化")
        }))
        .child(accordion(ui, SEC_SHADING, "着色 (Shading)", || {
            placeholder_note("占位：平滑着色 / 阴影终端配置")
        }))
        .child(accordion(ui, SEC_VISIBILITY, "可见性 (Visibility)", || {
            placeholder_note("占位：视口与渲染可见性开关（可在大纲视图切换）")
        }))
        .child(accordion(ui, SEC_VIEWPORT, "视图显示 (Viewport Display)", || {
            placeholder_note("占位：线框叠加 / 边界框 / 对象颜色")
        }))
        .child(accordion(ui, SEC_ANIMATION, "动画 (Animation)", || {
            placeholder_note("占位：动作槽与关键帧通道")
        }))
        .child(accordion(ui, SEC_CUSTOM, "自定义属性 (Custom Properties)", || {
            placeholder_note("占位：用户自定义键值属性")
        }))
}

fn output_tab(controller: AppController, ui: WorkbenchSignals) -> impl IntoElement {
    let cam_ctrl = controller.clone();
    let pet_open_ctrl = controller.clone();
    let pet_src_ctrl = controller.clone();
    let obs_ctrl = controller.clone();
    let studio_c = controller.clone();
    let green_c = controller.clone();
    let pet_c = controller;
    let w3d = ui.w3d;

    let pet_sources: [(&'static str, PetOutputSource); 3] = [
        ("跟随工作区", PetOutputSource::FollowWorkspace),
        ("3D 转 2D", PetOutputSource::Scene3DAs2D),
        ("2D 角色", PetOutputSource::Live2D),
    ];

    view()
        .flex()
        .flex_col()
        .w_full()
        .gap(px(6.0))
        .child(camera_panel::camera_preview_panel(cam_ctrl, ui))
        .child(
            panel_card()
                .p(px(8.0))
                .gap(px(6.0))
                .child(
                    text("桌宠通用输出（3D 转 2D 透明）")
                        .text_xs()
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(rgb(B3D_TEXT_PRIMARY)),
                )
                .child(
                    text(move || {
                        let dim = ui
                            .pet_output_source
                            .get()
                            .resolved_dimension(ui.workspace.get());
                        let src = match dim {
                            RenderDimension::Mode3D => "3D 转 2D 透明画面",
                            RenderDimension::Mode2D => "2D Live2D 画面",
                        };
                        SharedString::from(if ui.pet_open.get() {
                            format!("运行中 · 输出源：{src}")
                        } else {
                            format!("未开启 · 预设输出源：{src}")
                        })
                    })
                    .text_xs()
                    .text_color(rgb(B3D_TEXT_SECONDARY)),
                )
                .child(
                    view()
                        .flex()
                        .flex_row()
                        .flex_wrap()
                        .gap(px(4.0))
                        .children(pet_sources.into_iter().map(move |(label, source)| {
                            let c = pet_src_ctrl.clone();
                            b3d_toggle(
                                label,
                                move || ui.pet_output_source.get() == source,
                                move || {
                                    ui.set_pet_output_source(&c, source);
                                    w3d.set_hint(format!("桌宠输出源已切换：{label}"));
                                },
                            )
                        })),
                )
                .child(
                    view()
                        .flex()
                        .flex_row()
                        .gap(px(4.0))
                        .child(b3d_toggle(
                            "开启桌宠",
                            move || ui.pet_open.get(),
                            move || {
                                let opened = ui.toggle_pet(&pet_open_ctrl);
                                w3d.set_hint(if opened {
                                    "已开启通用桌宠输出（支持 3D 转 2D 透明渲染）"
                                } else {
                                    "已关闭桌宠输出"
                                });
                            },
                        ))
                        .child(when(
                            move || ui.pet_open.get(),
                            move || {
                                b3d_toggle(
                                    "点击穿透",
                                    move || ui.pet_click_through.get(),
                                    move || {
                                        let on = ui.toggle_pet_click_through();
                                        w3d.set_hint(if on {
                                            "桌宠点击穿透已开启"
                                        } else {
                                            "桌宠点击穿透已关闭"
                                        });
                                    },
                                )
                            },
                        )),
                ),
        )
        .child(super::obs_card::obs_output_card(obs_ctrl, ui))
        .child(
            panel_card()
                .p(px(8.0))
                .gap(px(6.0))
                .child(
                    text("窗口输出模式")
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
                            "Studio",
                            move || ui.mode.get() == DisplayMode::Studio,
                            move || {
                                studio_c.set_display_mode(DisplayMode::Studio);
                                ui.mode.set(DisplayMode::Studio);
                                ui.lighting_on.set(true);
                            },
                        ))
                        .child(b3d_toggle(
                            "直播绿幕",
                            move || ui.mode.get() == DisplayMode::Broadcast,
                            move || {
                                green_c.set_display_mode(DisplayMode::Broadcast);
                                ui.mode.set(DisplayMode::Broadcast);
                                ui.lighting_on.set(true);
                            },
                        ))
                        .child(b3d_toggle(
                            "桌宠透明",
                            move || ui.mode.get() == DisplayMode::DesktopPet,
                            move || {
                                pet_c.set_display_mode(DisplayMode::DesktopPet);
                                ui.mode.set(DisplayMode::DesktopPet);
                                ui.lighting_on.set(true);
                            },
                        )),
                )
                .child(value_row("分辨率 X", "1920 px", false))
                .child(value_row("分辨率 Y", "1080 px", false))
                .child(value_row("帧率", "60 fps", false)),
        )
}

fn tool_scene_tab(
    tab: PropertiesTab3D,
    controller: AppController,
    ui: WorkbenchSignals,
) -> impl IntoElement {
    let w3d = ui.w3d;
    let persp = controller.clone();
    let front = controller.clone();
    let top = controller.clone();
    let right = controller.clone();
    let home = controller.clone();
    let count = controller;

    view().flex().flex_col().w_full().gap(px(6.0)).child(
        panel_card()
            .p(px(8.0))
            .gap(px(6.0))
            .child(
                text(tab.title())
                    .text_xs()
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(rgb(B3D_TEXT_PRIMARY)),
            )
            .child(
                text(move || {
                    let _ = ui.model_revision.get();
                    let objects = count.objects_3d();
                    SharedString::from(format!(
                        "已加载 {} 个模型 · {} 个三角面",
                        objects.len(),
                        objects.iter().map(|o| o.1).sum::<usize>()
                    ))
                })
                .text_xs()
                .text_color(rgb(B3D_TEXT_SECONDARY)),
            )
            .child(
                view()
                    .flex()
                    .flex_row()
                    .gap(px(4.0))
                    .child(b3d_action("透视", move || {
                        persp.camera_preset_3d(-0.95, 0.32, false);
                        w3d.ortho_view.set(false);
                        w3d.view_label.set(SharedString::from("用户透视"));
                    }))
                    .child(b3d_action("前视", move || {
                        front.camera_preset_3d(-std::f32::consts::FRAC_PI_2, 0.0, true);
                        w3d.ortho_view.set(true);
                        w3d.view_label.set(SharedString::from("前正交"));
                    }))
                    .child(b3d_action("顶视", move || {
                        top.camera_preset_3d(-std::f32::consts::FRAC_PI_2, 1.569, true);
                        w3d.ortho_view.set(true);
                        w3d.view_label.set(SharedString::from("顶正交"));
                    }))
                    .child(b3d_action("右视", move || {
                        right.camera_preset_3d(0.0, 0.0, true);
                        w3d.ortho_view.set(true);
                        w3d.view_label.set(SharedString::from("右正交"));
                    })),
            )
            .child(b3d_action("适配视图", move || {
                home.reset_camera_and_pose();
                w3d.ortho_view.set(false);
                w3d.view_label.set(SharedString::from("用户透视"));
            })),
    )
}

fn generic_placeholder_tab(tab: PropertiesTab3D, ui: WorkbenchSignals) -> impl IntoElement {
    let w3d = ui.w3d;
    panel_card()
        .p(px(8.0))
        .gap(px(6.0))
        .child(
            text(tab.title())
                .text_xs()
                .font_weight(FontWeight::MEDIUM)
                .text_color(rgb(B3D_TEXT_PRIMARY)),
        )
        .child(
            text("当前为 Blender 风格占位面板，具体 3D 功能确定后可直接在此接入。")
                .text_xs()
                .text_color(rgb(B3D_TEXT_MUTED)),
        )
        .child(b3d_action("+ 添加占位项", move || {
            w3d.set_hint(format!("占位：{}操作待接入", tab.title()));
        }))
}
