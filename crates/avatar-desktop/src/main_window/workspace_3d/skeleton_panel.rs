//! 3D Skeleton visualization & interactive bone rotation posing panel.

use nsh_core::prelude::*;

use super::{b3d_action, b3d_toggle, core::OutlinerItem, properties_panels::panel_card};
use crate::core::{AppController, BoneInfo3D};
use crate::main_window::{WorkbenchSignals, widgets::*};

fn active_model_index(controller: &AppController, ui: WorkbenchSignals) -> Option<usize> {
    let count = controller.objects_3d().len();
    if count == 0 {
        return None;
    }
    match ui.w3d.selected.get() {
        OutlinerItem::Model(i) if i < count => Some(i),
        _ => Some(0),
    }
}

fn find_key_bone(bones: &[BoneInfo3D], needles: &[&str]) -> Option<usize> {
    for needle in needles {
        if let Some(b) = bones.iter().find(|b| {
            b.name == *needle || b.name_en.eq_ignore_ascii_case(needle) || b.name.contains(needle)
        }) {
            return Some(b.index);
        }
    }
    None
}

fn axis_rot_row(
    axis_name: &'static str,
    axis_idx: usize,
    value_deg: f32,
    obj_idx: usize,
    bone_idx: usize,
    current: [f32; 3],
    controller: AppController,
) -> impl IntoElement {
    let c_m15 = controller.clone();
    let c_m5 = controller.clone();
    let c_zero = controller.clone();
    let c_p5 = controller.clone();
    let c_p15 = controller;

    let nudge = move |c: &AppController, delta: f32| {
        let mut r = current;
        r[axis_idx] = (r[axis_idx] + delta).clamp(-180.0, 180.0);
        c.set_bone_rotation_3d(obj_idx, bone_idx, r);
    };

    view()
        .flex()
        .flex_row()
        .w_full()
        .items_center()
        .gap(px(3.0))
        .child(
            view().w(px(36.0)).flex_none().child(
                text(axis_name)
                    .text_xs()
                    .text_color(rgb(B3D_TEXT_SECONDARY)),
            ),
        )
        .child(b3d_action("-15", move || nudge(&c_m15, -15.0)))
        .child(b3d_action("-5", move || nudge(&c_m5, -5.0)))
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
                .cursor_pointer()
                .on_press(move || {
                    let mut r = current;
                    r[axis_idx] = 0.0;
                    c_zero.set_bone_rotation_3d(obj_idx, bone_idx, r);
                })
                .child(
                    text(format!("{value_deg:.0}°"))
                        .text_xs()
                        .text_color(rgb(B3D_TEXT_PRIMARY)),
                ),
        )
        .child(b3d_action("+5", move || nudge(&c_p5, 5.0)))
        .child(b3d_action("+15", move || nudge(&c_p15, 15.0)))
}

pub(super) fn skeleton_panel(controller: AppController, ui: WorkbenchSignals) -> impl IntoElement {
    let w3d = ui.w3d;
    let c_show = controller.clone();
    let c_xray = controller.clone();
    let c_body = controller;

    view()
        .flex()
        .flex_col()
        .w_full()
        .gap(px(6.0))
        // Display options
        .child(
            panel_card()
                .p(px(8.0))
                .gap(px(6.0))
                .child(
                    text("骨骼显示与姿态测试")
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
                            "显示骨骼",
                            move || w3d.render_opts.get().show_bones,
                            move || {
                                let o = c_show
                                    .update_render_options_3d(|o| o.show_bones = !o.show_bones);
                                w3d.render_opts.set(o);
                            },
                        ))
                        .child(b3d_toggle(
                            "透视穿透",
                            move || w3d.render_opts.get().bones_xray,
                            move || {
                                let o = c_xray
                                    .update_render_options_3d(|o| o.bones_xray = !o.bones_xray);
                                w3d.render_opts.set(o);
                            },
                        )),
                ),
        )
        // Dynamic bone selector + pose controls
        .child(dynamic(move || {
            let _ = ui.model_revision.get();
            let Some(obj_idx) = active_model_index(&c_body, ui) else {
                return vec![
                    panel_card()
                        .p(px(8.0))
                        .child(
                            text("尚未加载 3D 模型；请在大纲视图点击「达妮娅」或「+ 导入」。")
                                .text_xs()
                                .text_color(rgb(B3D_TEXT_MUTED)),
                        )
                        .into_element(),
                ];
            };
            let bones = c_body.model_bones_3d(obj_idx);
            if bones.is_empty() {
                return vec![
                    panel_card()
                        .p(px(8.0))
                        .child(
                            text("当前模型不含骨骼数据（PMX 绑骨模型支持完整骨骼与姿态）。")
                                .text_xs()
                                .text_color(rgb(B3D_TEXT_MUTED)),
                        )
                        .into_element(),
                ];
            }

            let selected_idx = c_body.selected_bone_3d(obj_idx).unwrap_or_else(|| {
                find_key_bone(&bones, &["頭", "头", "head", "上半身", "センター"]).unwrap_or(0)
            });
            let active_bone = &bones[selected_idx.min(bones.len() - 1)];
            let reset_ctrl = c_body.clone();

            let key_presets: [(&str, &[&str]); 6] = [
                ("上半身", &["上半身", "upper body"]),
                ("头部", &["頭", "头", "head"]),
                ("左臂", &["左腕", "左肩", "arm_l"]),
                ("右臂", &["右腕", "右肩", "arm_r"]),
                ("左腿", &["左足", "leg_l"]),
                ("右腿", &["右足", "leg_r"]),
            ];
            let mut key_row = view().flex().flex_row().flex_wrap().gap(px(3.0));
            for (label, needles) in key_presets {
                if let Some(bidx) = find_key_bone(&bones, needles) {
                    let sel_c = c_body.clone();
                    key_row = key_row.child(b3d_action(label, move || {
                        sel_c.select_bone_3d(obj_idx, Some(bidx));
                    }));
                }
            }

            let pose_card = panel_card()
                .p(px(8.0))
                .gap(px(5.0))
                .child(
                    view()
                        .flex()
                        .flex_row()
                        .items_center()
                        .justify_between()
                        .child(
                            text(format!(
                                "#{} {}（共 {} 根）",
                                active_bone.index,
                                active_bone.name,
                                bones.len()
                            ))
                            .text_xs()
                            .font_weight(FontWeight::MEDIUM)
                            .truncate()
                            .text_color(rgb(B3D_ORANGE)),
                        )
                        .child(b3d_action("重置姿态", move || {
                            reset_ctrl.reset_bone_pose_3d(obj_idx);
                            w3d.set_hint("已重置全部骨骼姿态");
                        })),
                )
                .child(key_row)
                .child(axis_rot_row(
                    "旋 X",
                    0,
                    active_bone.rotation_deg[0],
                    obj_idx,
                    active_bone.index,
                    active_bone.rotation_deg,
                    c_body.clone(),
                ))
                .child(axis_rot_row(
                    "旋 Y",
                    1,
                    active_bone.rotation_deg[1],
                    obj_idx,
                    active_bone.index,
                    active_bone.rotation_deg,
                    c_body.clone(),
                ))
                .child(axis_rot_row(
                    "旋 Z",
                    2,
                    active_bone.rotation_deg[2],
                    obj_idx,
                    active_bone.index,
                    active_bone.rotation_deg,
                    c_body.clone(),
                ));

            let mut list_card = panel_card().p(px(6.0)).gap(px(2.0)).child(
                text("骨骼列表（前 80 根）")
                    .text_xs()
                    .text_color(rgb(B3D_TEXT_MUTED)),
            );
            for bone in bones.iter().take(80) {
                let is_sel = bone.index == active_bone.index;
                let has_rot = bone.rotation_deg.iter().any(|v| v.abs() > 0.1);
                let sel_c = c_body.clone();
                let bidx = bone.index;
                list_card = list_card.child(
                    view()
                        .flex()
                        .flex_row()
                        .w_full()
                        .h(px(20.0))
                        .px(px(5.0))
                        .items_center()
                        .justify_between()
                        .rounded(px(B3D_CONTROL_RADIUS))
                        .cursor_pointer()
                        .bg(rgb(if is_sel {
                            B3D_SELECTED_ROW
                        } else {
                            B3D_BG_PANEL
                        }))
                        .hover(|s| s.bg(rgb(B3D_BG_HOVER)))
                        .on_press(move || sel_c.select_bone_3d(obj_idx, Some(bidx)))
                        .child(
                            text(format!("{:02} {}", bone.index, bone.name))
                                .text_xs()
                                .truncate()
                                .text_color(rgb(if is_sel { 0xffffff } else { B3D_TEXT_PRIMARY })),
                        )
                        .child(
                            text(if has_rot { "●" } else { "" })
                                .text_xs()
                                .text_color(rgb(B3D_ORANGE)),
                        ),
                );
            }

            vec![
                pose_card.into_element(),
                super::ik_panel::ik_panel(c_body.clone(), ui, obj_idx).into_element(),
                list_card.into_element(),
            ]
        }))
}
