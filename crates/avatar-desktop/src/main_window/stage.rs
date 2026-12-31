//! Central native `wgpu` viewport shared persistently by both 2D and 3D workspaces.

use std::{cell::{Cell, RefCell}, rc::Rc};

use avatar_core::scene3d::{Axis3D, TransformOp3D};
use nsh_core::prelude::*;
use nsh_gpu::GpuViewExt;

use super::{
    WorkbenchSignals, live2d_layers_tab::warp_viewport, live2d_overlay, viewport_input,
    workspace_3d::{
        self,
        core::{OutlinerItem, Tool3D},
    },
};
use crate::core::AppController;

fn active_transform_op(tool: Tool3D) -> TransformOp3D {
    match tool {
        Tool3D::Rotate => TransformOp3D::Rotate,
        Tool3D::Scale => TransformOp3D::Scale,
        _ => TransformOp3D::Move,
    }
}

/// Renders the full-bleed `gpu_view` canvas with:
/// - Floating HUD pills composited over the GPU surface in 2D workspace
/// - Uninterrupted GPU canvas with interactive character selection & XYZ gizmo in 3D workspace
pub fn viewport_stage(
    controller: AppController,
    ui: WorkbenchSignals,
    stage_bounds: Rc<Cell<Bounds<Points>>>,
) -> impl IntoElement {
    let renderer_ctrl = controller.clone();
    let zoom_ctrl = controller.clone();
    let press_ctrl = controller.clone();
    let move_ctrl = controller.clone();
    let up_ctrl = controller.clone();
    let leave_ctrl = controller.clone();
    let overlay_ctrl = controller.clone();
    let skeleton_ctrl = controller.clone();
    let warp_overlay_ctrl = controller.clone();
    let overlay_3d_ctrl = controller;
    let last_drag = Rc::new(Cell::new(None::<[f32; 2]>));
    let press_pan = last_drag.clone();
    let release_pan = last_drag.clone();
    let warp_drag = Rc::new(RefCell::new(warp_viewport::DragSession::default()));
    let warp_press = warp_drag.clone();
    let warp_move = warp_drag.clone();
    let warp_up = warp_drag.clone();
    let warp_leave = warp_drag.clone();
    let leave_drag = last_drag.clone();
    let active_axis = Rc::new(Cell::new(None::<(Axis3D, [f32; 2])>));
    let press_axis = active_axis.clone();
    let move_axis = active_axis.clone();
    let up_axis = active_axis.clone();
    let leave_axis = active_axis;
    let layout_bounds = stage_bounds.clone();
    let press_bounds = stage_bounds.clone();
    let move_bounds = stage_bounds.clone();

    view()
        .flex()
        .flex_col()
        .flex_1()
        .min_w(px(0.0))
        .min_h(px(0.0))
        .overflow_hidden()
        .on_layout(move |bounds: &Bounds<Points>| layout_bounds.set(*bounds))
        .child(
            gpu_view()
                .renderer(move || renderer_ctrl.build_gpu_renderer())
                .on_press_down(move |event: &PressEvent| {
                    if !ui.is_3d() {
                        if ui.l2d_dock.active_resize.get().is_none() {
                            let b = press_bounds.get();
                            if warp_press.borrow_mut().begin(
                                &press_ctrl,
                                ui,
                                [b.size.width.0, b.size.height.0],
                                [event.position.x.0, event.position.y.0],
                            ) {
                                press_pan.set(None);
                            }
                        }
                        return;
                    }
                    if ui.w3d.active_resize.get().is_some()
                        || ui.w3d.render_opts.get().preview_2d_mode
                    {
                        return;
                    }
                    let pos = [event.position.x.0, event.position.y.0];
                    let b = press_bounds.get();
                    let vp = [b.size.width.0, b.size.height.0];
                    let (picked, axis) = press_ctrl.pick_or_begin_gizmo_3d(pos, vp);
                    match picked {
                        Some(idx) => {
                            ui.w3d.selected.set(OutlinerItem::Model(idx));
                            if let Some(ax) = axis {
                                press_axis.set(Some((ax, pos)));
                                let op_name = match active_transform_op(ui.w3d.tool.get()) {
                                    TransformOp3D::Move => "移动",
                                    TransformOp3D::Rotate => "旋转",
                                    TransformOp3D::Scale => "缩放",
                                };
                                ui.w3d
                                    .set_hint(format!("拖动人物 {} 轴（{op_name}）", ax.label()));
                            } else {
                                press_axis.set(None);
                                ui.w3d.set_hint(
                                    "已选中人物：可拖动红 X / 绿 Y / 蓝 Z 轴，或在右侧「物」页精调 XYZ",
                                );
                            }
                        }
                        None => {
                            press_axis.set(None);
                            if matches!(ui.w3d.selected.get(), OutlinerItem::Model(_)) {
                                ui.w3d.selected.set(OutlinerItem::PlaceholderCube);
                            }
                            ui.w3d.set_hint("已取消选中人物");
                        }
                    }
                })
                .on_mouse_move(move |event: &MouseEvent| {
                    let pos = [event.position.x.0, event.position.y.0];
                    if !ui.is_3d() && ui.l2d_dock.active_resize.get().is_some() {
                        last_drag.set(None);
                        return;
                    }
                    if warp_move.borrow().dragging() {
                        last_drag.set(None);
                        if event.pressed_button == Some(MouseButton::Left) {
                            warp_move.borrow_mut().move_to(&move_ctrl, ui, pos);
                        } else {
                            warp_move.borrow_mut().finish(&move_ctrl, ui, Some(pos));
                        }
                        return;
                    }
                    if super::live2d_layers_tab::skeleton_overlay_visible(ui) {
                        last_drag.set(None);
                        return;
                    }
                    if ui.is_3d() {
                        if ui.w3d.active_resize.get().is_some() {
                            last_drag.set(None);
                            move_axis.set(None);
                            return;
                        }
                        if event.pressed_button == Some(MouseButton::Left)
                            && let Some((axis, prev)) = move_axis.get()
                        {
                            move_axis.set(Some((axis, pos)));
                            let b = move_bounds.get();
                            let vp = [b.size.width.0, b.size.height.0];
                            let op = active_transform_op(ui.w3d.tool.get());
                            move_ctrl.drag_gizmo_axis_3d(
                                axis,
                                op,
                                [pos[0] - prev[0], pos[1] - prev[1]],
                                vp,
                                event.modifiers.shift,
                            );
                            return;
                        }
                        if event.pressed_button == Some(MouseButton::Middle) {
                            if let Some(prev) = last_drag.replace(Some(pos)) {
                                if !event.modifiers.shift && ui.w3d.ortho_view.get() {
                                    ui.w3d.ortho_view.set(false);
                                    ui.w3d.view_label.set(SharedString::from("用户透视"));
                                }
                                move_ctrl.drag_camera_3d(
                                    pos[0] - prev[0],
                                    pos[1] - prev[1],
                                    event.modifiers.shift,
                                );
                            }
                        } else {
                            last_drag.set(None);
                            if event.pressed_button != Some(MouseButton::Left)
                                && move_axis.take().is_some()
                            {
                                move_ctrl.end_gizmo_drag_3d();
                            }
                        }
                    } else if matches!(
                        event.pressed_button,
                        Some(MouseButton::Left | MouseButton::Middle)
                    ) {
                        if let Some(prev) = last_drag.replace(Some(pos)) {
                            if let Some(delta) = viewport_input::normalized_pan(
                                [pos[0] - prev[0], pos[1] - prev[1]],
                                [
                                    stage_bounds.get().size.width.0,
                                    stage_bounds.get().size.height.0,
                                ],
                            ) {
                                move_ctrl.pan_2d(delta[0], delta[1]);
                            }
                        }
                    } else {
                        last_drag.set(None);
                    }
                })
                .on_mouse_up(move |event: &MouseEvent| {
                    if warp_up.borrow().dragging() {
                        warp_up.borrow_mut().finish(
                            &up_ctrl,
                            ui,
                            Some([event.position.x.0, event.position.y.0]),
                        );
                        release_pan.set(None);
                    }
                    if up_axis.take().is_some() {
                        up_ctrl.end_gizmo_drag_3d();
                    }
                })
                .on_mouse_leave(move |_: &MouseEvent| {
                    leave_drag.set(None);
                    warp_leave.borrow_mut().finish(&leave_ctrl, ui, None);
                    if leave_axis.take().is_some() {
                        leave_ctrl.end_gizmo_drag_3d();
                    }
                })
                .on_wheel(move |event: &WheelEvent| {
                    if warp_drag.borrow().dragging() {
                        return;
                    }
                    let steps = if ui.is_3d() {
                        viewport_input::wheel_zoom_steps(event.delta)
                    } else {
                        viewport_input::wheel_zoom_steps_2d(event.delta)
                    };
                    if steps != 0.0 {
                        let val = zoom_ctrl.nudge_zoom(steps);
                        if !ui.is_3d() {
                            ui.live2d_zoom_pct.set((val * 100.0).round() as i32);
                        }
                    }
                })
                .relative()
                .flex()
                .flex_col()
                .flex_1()
                .w_full()
                .min_h(px(0.0))
                .overflow_hidden()
                .child(when(
                    move || warp_viewport::active(ui),
                    move || warp_viewport::overlay(warp_overlay_ctrl.clone(), ui),
                ))
                .child(when(
                    move || super::live2d_layers_tab::skeleton_overlay_visible(ui),
                    move || super::live2d_bones::skeleton_viewport_overlay(skeleton_ctrl.clone(),ui),
                ))
                .child(when(
                    move || !ui.is_3d(),
                    move || live2d_overlay::viewport_overlays(overlay_ctrl.clone(), ui),
                ))
                .child(when(
                    move || ui.is_3d(),
                    move || workspace_3d::viewport_overlays(overlay_3d_ctrl.clone(), ui),
                ))
                .child(when(
                    move || !ui.is_3d() && (ui.live2d_loading.get() || ui.live2d_uploading.get()),
                    move || super::live2d_switch::loading_overlay(ui),
                )),
        )
}
