//! Official-style 2D left workspace: floating Expressions card, Face Tracking card,
//! bottom Character Library pill banner, and collapsible Character Library view.

mod characters;
mod expression;

use nsh_core::{element::ImageSrc, prelude::*};

use super::{WorkbenchSignals, face_tracking, widgets::*};
use crate::core::AppController;

const SIDEBAR_WIDTH: f32 = 264.0;

pub(super) fn sidebar(controller: AppController, ui: WorkbenchSignals) -> impl IntoElement {
    let expr_ctrl = controller.clone();
    let tracking_ctrl = controller.clone();
    let banner_ctrl = controller.clone();

    view()
        .flex()
        .flex_col()
        .flex_none()
        .w(px(SIDEBAR_WIDTH))
        .h_full()
        .min_h(px(0.0))
        .pl(px(10.0))
        .pr(px(8.0))
        .pb(px(10.0))
        .gap(px(10.0))
        .bg(rgb(L2D_BG_SURFACE))
        .overflow_hidden()
        .child(when(
            move || ui.live2d_library_open.get(),
            move || characters::character_library(controller.clone(), ui),
        ))
        .child(when(
            move || !ui.live2d_library_open.get(),
            move || {
                view()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .w_full()
                    .min_h(px(0.0))
                    .gap(px(10.0))
                    .overflow_hidden()
                    .child(expression::expression_card(expr_ctrl.clone(), ui))
                    .child(face_tracking::panel(tracking_ctrl.clone(), ui))
                    .child(library_banner(banner_ctrl.clone(), ui))
            },
        ))
}

fn library_banner(controller: AppController, ui: WorkbenchSignals) -> impl IntoElement {
    let rigs = controller.discovered_live2d_rigs();
    let count = rigs.len();
    let previews: Vec<_> = rigs
        .iter()
        .take(3)
        .map(|rig| {
            let badge = rig
                .group_name
                .chars()
                .next()
                .map(|c| c.to_string())
                .unwrap_or_else(|| "2D".to_owned());
            (rig.thumbnail.clone(), badge)
        })
        .collect();

    view()
        .flex()
        .flex_row()
        .flex_none()
        .w_full()
        .h(px(46.0))
        .px(px(10.0))
        .gap(px(8.0))
        .items_center()
        .rounded(px(L2D_PILL_RADIUS))
        .bg(rgb(L2D_ACCENT))
        .hover(|s| s.bg(rgb(L2D_ACCENT_HOVER)))
        .cursor_pointer()
        .on_press(move || {
            ui.live2d_bg_menu_open.set(false);
            ui.live2d_library_open.set(true);
        })
        .child(
            view()
                .flex()
                .flex_none()
                .flex_row()
                .items_center()
                .gap(px(3.0))
                .children(previews.into_iter().map(|(thumb, badge)| {
                    let circle = view()
                        .flex()
                        .flex_none()
                        .w(px(24.0))
                        .h(px(24.0))
                        .rounded(px(L2D_PILL_RADIUS))
                        .bg(rgb(L2D_ACCENT_SOFT))
                        .border(px(1.5))
                        .border_color(rgb(0xffffff))
                        .items_center()
                        .justify_center()
                        .overflow_hidden();

                    if let Some(t) = thumb {
                        let src = ImageSrc::rgba(t.width, t.height, t.rgba8)
                            .size(size(px(24.0), px(24.0)));
                        circle
                            .child(
                                image(src)
                                    .w(px(24.0))
                                    .h(px(24.0))
                                    .object_fit(ResizeMode::Cover),
                            )
                            .into_element()
                    } else {
                        circle
                            .child(
                                text(SharedString::from(badge))
                                    .text_xs()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(rgb(L2D_ACCENT)),
                            )
                            .into_element()
                    }
                })),
        )
        .child(
            view()
                .flex()
                .flex_col()
                .flex_1()
                .min_w(px(0.0))
                .gap(px(1.0))
                .child(
                    text("角色库")
                        .text_xs()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(rgb(0xffffff)),
                )
                .child(
                    text(SharedString::from(format!("切换 / 导入本地角色 ({count})")))
                        .text_xs()
                        .truncate()
                        .text_color(rgb(L2D_ACCENT_SOFT)),
                ),
        )
        .child(text("›").text_sm().text_color(rgb(L2D_ACCENT_SOFT)))
}
