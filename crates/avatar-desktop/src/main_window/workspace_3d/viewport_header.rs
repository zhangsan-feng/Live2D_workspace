//! Basic 3D viewport editing menu strip; display controls live in the right properties dock.

use nsh_core::prelude::*;

use super::{header_menu_btn, header_strip, import_models_3d};
use crate::core::AppController;
use crate::main_window::{WorkbenchSignals, widgets::*};

pub fn viewport_header(controller: AppController, ui: WorkbenchSignals) -> impl IntoElement {
    let w3d = ui.w3d;
    let add_ctrl = controller.clone();
    let view_ctrl = controller.clone();
    header_strip()
        // Left cluster: mode + menus
        .child(
            view()
                .flex()
                .flex_none()
                .flex_row()
                .items_center()
                .gap(px(4.0))
                .child(
                    view()
                        .flex_none()
                        .px(px(6.0))
                        .py(px(2.0))
                        .rounded(px(B3D_CONTROL_RADIUS))
                        .bg(rgb(B3D_BG_SUBPANEL))
                        .border(px(1.0))
                        .border_color(rgb(B3D_BORDER))
                        .cursor_pointer()
                        .hover(|s| s.bg(rgb(B3D_BG_HOVER)))
                        .on_press(move || {
                            let next = w3d.mode.get().next();
                            w3d.mode.set(next);
                            w3d.set_hint(format!("模式：{}", next.label()));
                        })
                        .child(
                            text(move || {
                                SharedString::from(format!("{} ∨", w3d.mode.get().label()))
                            })
                            .text_xs()
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(rgb(B3D_TEXT_PRIMARY)),
                        ),
                )
                .child(header_menu_btn("视图", move || {
                    view_ctrl.reset_camera_and_pose();
                    w3d.ortho_view.set(false);
                    w3d.view_label.set(SharedString::from("用户透视"));
                    w3d.set_hint("已重置 3D 视口视角");
                }))
                .child(header_menu_btn("添加", move || {
                    import_models_3d(add_ctrl.clone(), ui);
                }))
                .child(header_menu_btn("选择", move || {
                    w3d.set_hint("提示：在大纲视图点击模型/骨骼可选中");
                })),
        )
}
