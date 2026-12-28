//! Official LangCore-style floating capsule top menu bar for the 2D Live2D workspace only.
//! Rendered inside the 2D workspace below the standalone window title bar.

use avatar_core::{BackgroundMode, Live2DTrackingMode};
use nsh_core::{element::ImageSrc, prelude::*};

use super::{WorkbenchSignals, live2d_bar, widgets::*};
use crate::core::AppController;

const BAR_HEIGHT: f32 = 46.0;

pub(super) fn top_menu_bar(controller: AppController, ui: WorkbenchSignals) -> impl IntoElement {
    let role_ctrl = controller.clone();
    let import_ctrl = controller.clone();
    let folder_ctrl = controller.clone();
    let mode_ctrl = controller.clone();
    let physics_ctrl = controller.clone();
    let wire_ctrl = controller.clone();
    let light_ctrl = controller.clone();
    let reset_ctrl = controller;

    view()
        .flex()
        .flex_none()
        .w_full()
        .px(px(10.0))
        .pt(px(8.0))
        .pb(px(8.0))
        .bg(rgb(L2D_BG_SURFACE))
        .child(
            view()
                .flex()
                .flex_row()
                .w_full()
                .h(px(BAR_HEIGHT))
                .px(px(10.0))
                .gap(px(8.0))
                .items_center()
                .justify_between()
                .rounded(px(L2D_CARD_RADIUS))
                .bg(rgb(L2D_BG_CONTROL))
                .border(px(1.0))
                .border_color(rgb(L2D_BORDER))
                // Left cluster: character selector capsule, import CTA, model folder shortcut
                .child(
                    view()
                        .flex()
                        .flex_none()
                        .flex_row()
                        .items_center()
                        .gap(px(7.0))
                        .child(character_capsule(role_ctrl, ui))
                        .child(primary_pill("↓ 导入角色", move || {
                            ui.live2d_bg_menu_open.set(false);
                            live2d_bar::import_live2d_dialog(import_ctrl.clone(), ui);
                        }))
                        .child(neutral_pill("打开目录 ↗", move || {
                            ui.live2d_bg_menu_open.set(false);
                            if let Some(dir) = folder_ctrl.active_rig_dir() {
                                let _ = open_path(dir.to_string_lossy().as_ref());
                            }
                        })),
                )
                .child(view().flex_1().min_w(px(12.0)))
                // Right cluster: tracking mode, background selector, display toggles & reset
                .child(
                    view()
                        .flex()
                        .flex_none()
                        .flex_row()
                        .items_center()
                        .gap(px(6.0))
                        .child(tracking_capsule(mode_ctrl, ui))
                        .child(background_trigger(ui))
                        .child(toggle_pill(
                            "物理",
                            move || ui.physics_on.get(),
                            move || ui.physics_on.set(physics_ctrl.toggle_physics()),
                        ))
                        .child(toggle_pill(
                            "线框",
                            move || ui.live2d_wireframe.get(),
                            move || ui.live2d_wireframe.set(wire_ctrl.toggle_live2d_wireframe()),
                        ))
                        .child(toggle_pill(
                            "光照",
                            move || ui.lighting_on.get(),
                            move || ui.lighting_on.set(light_ctrl.toggle_lighting()),
                        ))
                        .child(soft_accent_pill("重置姿态", move || {
                            ui.live2d_bg_menu_open.set(false);
                            reset_ctrl.reset_camera_and_pose();
                            ui.live2d_expr.set(SharedString::from("default"));
                            ui.live2d_vowel.set(SharedString::from("REST"));
                            ui.live2d_hand_l.set(0);
                            ui.live2d_hand_r.set(0);
                            ui.live2d_zoom_pct.set(95);
                            ui.live2d_fx_rev.update(|n| *n = n.wrapping_add(1));
                            ui.layer_revision.update(|n| *n = n.wrapping_add(1));
                        })),
                ),
        )
}

fn character_capsule(controller: AppController, ui: WorkbenchSignals) -> impl IntoElement {
    let avatar_ctrl = controller.clone();
    let label_ctrl = controller;

    view()
        .flex()
        .flex_none()
        .flex_row()
        .h(px(32.0))
        .pl(px(5.0))
        .pr(px(10.0))
        .gap(px(6.0))
        .items_center()
        .rounded(px(L2D_PILL_RADIUS))
        .border(px(1.0))
        .cursor_pointer()
        .bg(move || {
            rgb(if ui.live2d_library_open.get() {
                L2D_ACCENT_SOFT
            } else {
                L2D_BG_PILL
            })
        })
        .border_color(move || {
            rgb(if ui.live2d_library_open.get() {
                L2D_ACCENT_BORDER
            } else {
                L2D_BORDER
            })
        })
        .hover(|s| s.bg(rgb(L2D_BG_HOVER)))
        .on_press(move || {
            ui.live2d_bg_menu_open.set(false);
            ui.live2d_library_open.update(|v| *v = !*v);
        })
        .child(dynamic(move || {
            let _ = ui.live2d_revision.get();
            let active_path = ui.live2d_active_path.get();
            let meta_name = avatar_ctrl.live2d_meta().display_name;
            let thumb = avatar_ctrl.discovered_live2d_rigs().iter().find_map(|rig| {
                let canon = rig
                    .rig_path
                    .canonicalize()
                    .unwrap_or_else(|_| rig.rig_path.clone());
                if canon.to_string_lossy() == active_path.as_ref() {
                    rig.thumbnail.clone()
                } else {
                    None
                }
            });
            let badge = meta_name
                .chars()
                .next()
                .map(|c| c.to_string())
                .unwrap_or_else(|| "2D".to_owned());

            let circle = view()
                .flex()
                .flex_none()
                .w(px(22.0))
                .h(px(22.0))
                .rounded(px(L2D_PILL_RADIUS))
                .bg(rgb(L2D_ACCENT_SOFT))
                .items_center()
                .justify_center()
                .overflow_hidden();

            let avatar = if let Some(t) = thumb {
                let src =
                    ImageSrc::rgba(t.width, t.height, t.rgba8).size(size(px(22.0), px(22.0)));
                circle.child(
                    image(src)
                        .w(px(22.0))
                        .h(px(22.0))
                        .object_fit(ResizeMode::Cover),
                )
            } else {
                circle.child(
                    text(SharedString::from(badge))
                        .text_xs()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(rgb(L2D_ACCENT)),
                )
            };
            vec![avatar.into_element()]
        }))
        .child(
            text(move || {
                let _ = ui.live2d_revision.get();
                let name = label_ctrl.live2d_meta().display_name;
                SharedString::from(if name.is_empty() {
                    "选择角色".to_owned()
                } else {
                    name
                })
            })
            .text_xs()
            .font_weight(FontWeight::SEMIBOLD)
            .truncate()
            .text_color(rgb(L2D_TEXT_PRIMARY)),
        )
        .child(
            text(move || {
                SharedString::from(if ui.live2d_library_open.get() {
                    "⌃"
                } else {
                    "⌄"
                })
            })
            .text_xs()
            .text_color(rgb(L2D_TEXT_MUTED)),
        )
}

fn tracking_capsule(controller: AppController, ui: WorkbenchSignals) -> impl IntoElement {
    let modes = [
        ("跟随", Live2DTrackingMode::Cursor),
        ("系统", Live2DTrackingMode::SystemInput),
        ("姿态", Live2DTrackingMode::Pose),
        ("演示", Live2DTrackingMode::Demo),
        ("手动", Live2DTrackingMode::Manual),
    ];

    view()
        .flex()
        .flex_none()
        .flex_row()
        .h(px(30.0))
        .p(px(2.0))
        .gap(px(2.0))
        .items_center()
        .rounded(px(L2D_PILL_RADIUS))
        .bg(rgb(L2D_BG_PILL))
        .border(px(1.0))
        .border_color(rgb(L2D_BORDER_SOFT))
        .children(modes.into_iter().map(move |(label, mode)| {
            let c = controller.clone();
            view()
                .flex()
                .flex_none()
                .h_full()
                .px(px(9.0))
                .items_center()
                .justify_center()
                .rounded(px(L2D_PILL_RADIUS))
                .cursor_pointer()
                .bg(move || {
                    rgb(if ui.live2d_mode.get() == mode {
                        L2D_ACCENT
                    } else {
                        L2D_BG_PILL
                    })
                })
                .hover(|s| s.bg(rgb(L2D_BG_HOVER)))
                .on_press(move || {
                    c.set_live2d_tracking_mode(mode);
                    ui.live2d_mode.set(mode);
                })
                .child(
                    text(label)
                        .text_xs()
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(move || {
                            rgb(if ui.live2d_mode.get() == mode {
                                0xffffff
                            } else {
                                L2D_TEXT_SECONDARY
                            })
                        }),
                )
        }))
}

fn background_label(mode: BackgroundMode) -> &'static str {
    match mode {
        BackgroundMode::WhiteGrid => "网格",
        BackgroundMode::StudioDark => "深色",
        BackgroundMode::Transparent => "透明",
        BackgroundMode::ChromaGreen => "绿幕",
    }
}

fn background_trigger(ui: WorkbenchSignals) -> impl IntoElement {
    view()
        .flex()
        .flex_none()
        .flex_row()
        .h(px(30.0))
        .px(px(10.0))
        .gap(px(5.0))
        .items_center()
        .rounded(px(L2D_PILL_RADIUS))
        .border(px(1.0))
        .cursor_pointer()
        .bg(move || {
            rgb(if ui.live2d_bg_menu_open.get() {
                L2D_ACCENT_SOFT
            } else {
                L2D_BG_PILL
            })
        })
        .border_color(move || {
            rgb(if ui.live2d_bg_menu_open.get() {
                L2D_ACCENT_BORDER
            } else {
                L2D_BORDER_SOFT
            })
        })
        .hover(|s| s.bg(rgb(L2D_BG_HOVER)))
        .on_press(move || ui.live2d_bg_menu_open.update(|v| *v = !*v))
        .child(
            text(move || {
                let label = background_label(ui.live2d_bg_mode.get());
                SharedString::from(format!("⊞ {label}"))
            })
            .text_xs()
            .font_weight(FontWeight::MEDIUM)
            .text_color(move || {
                rgb(if ui.live2d_bg_menu_open.get() {
                    L2D_ACCENT_TEXT
                } else {
                    L2D_TEXT_SECONDARY
                })
            }),
        )
        .child(text("⌄").text_xs().text_color(rgb(L2D_TEXT_MUTED)))
}

/// Floating background selector dropdown positioned below the 2D top menu bar.
pub(super) fn bg_menu_popover(controller: AppController, ui: WorkbenchSignals) -> impl IntoElement {
    let items: [(&'static str, BackgroundMode); 4] = [
        ("白网格", BackgroundMode::WhiteGrid),
        ("深色画布", BackgroundMode::StudioDark),
        ("透明背景", BackgroundMode::Transparent),
        ("绿幕背景", BackgroundMode::ChromaGreen),
    ];

    view()
        .absolute()
        .top(px(0.0))
        .left(px(0.0))
        .right(px(0.0))
        .bottom(px(0.0))
        .child(
            view()
                .absolute()
                .top(px(0.0))
                .left(px(0.0))
                .right(px(0.0))
                .bottom(px(0.0))
                .on_press(move || ui.live2d_bg_menu_open.set(false)),
        )
        .child(
            view()
                .absolute()
                .top(px(TITLE_HEIGHT + BAR_HEIGHT + 12.0))
                .right(px(244.0))
                .w(px(144.0))
                .p(px(6.0))
                .gap(px(3.0))
                .flex()
                .flex_col()
                .rounded(px(14.0))
                .bg(rgb(L2D_BG_CONTROL))
                .border(px(1.0))
                .border_color(rgb(L2D_BORDER))
                .children(items.into_iter().map(move |(label, mode)| {
                    let c = controller.clone();
                    view()
                        .flex()
                        .flex_row()
                        .w_full()
                        .h(px(30.0))
                        .px(px(10.0))
                        .items_center()
                        .justify_between()
                        .rounded(px(9.0))
                        .cursor_pointer()
                        .bg(move || {
                            rgb(if ui.live2d_bg_mode.get() == mode {
                                L2D_ACCENT_SOFT
                            } else {
                                L2D_BG_CONTROL
                            })
                        })
                        .hover(|s| s.bg(rgb(L2D_BG_HOVER)))
                        .on_press(move || {
                            c.set_background_mode(mode);
                            ui.live2d_bg_mode.set(mode);
                            ui.live2d_bg_menu_open.set(false);
                        })
                        .child(
                            text(label)
                                .text_xs()
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(move || {
                                    rgb(if ui.live2d_bg_mode.get() == mode {
                                        L2D_ACCENT_TEXT
                                    } else {
                                        L2D_TEXT_PRIMARY
                                    })
                                }),
                        )
                        .child(
                            text(move || {
                                SharedString::from(if ui.live2d_bg_mode.get() == mode {
                                    "✓"
                                } else {
                                    ""
                                })
                            })
                            .text_xs()
                            .text_color(rgb(L2D_ACCENT)),
                        )
                })),
        )
}

fn primary_pill(label: &'static str, on_click: impl Fn() + 'static) -> impl IntoElement {
    view()
        .flex()
        .flex_none()
        .h(px(30.0))
        .px(px(12.0))
        .items_center()
        .justify_center()
        .rounded(px(L2D_PILL_RADIUS))
        .bg(rgb(L2D_ACCENT))
        .hover(|s| s.bg(rgb(L2D_ACCENT_HOVER)))
        .cursor_pointer()
        .on_press(move || on_click())
        .child(
            text(label)
                .text_xs()
                .font_weight(FontWeight::MEDIUM)
                .text_color(rgb(0xffffff)),
        )
}

fn soft_accent_pill(label: &'static str, on_click: impl Fn() + 'static) -> impl IntoElement {
    view()
        .flex()
        .flex_none()
        .h(px(30.0))
        .px(px(10.0))
        .items_center()
        .justify_center()
        .rounded(px(L2D_PILL_RADIUS))
        .bg(rgb(L2D_ACCENT_SOFT))
        .hover(|s| s.bg(rgb(L2D_BG_HOVER)))
        .cursor_pointer()
        .on_press(move || on_click())
        .child(
            text(label)
                .text_xs()
                .font_weight(FontWeight::MEDIUM)
                .text_color(rgb(L2D_ACCENT_TEXT)),
        )
}

fn neutral_pill(label: &'static str, on_click: impl Fn() + 'static) -> impl IntoElement {
    view()
        .flex()
        .flex_none()
        .h(px(30.0))
        .px(px(10.0))
        .items_center()
        .justify_center()
        .rounded(px(L2D_PILL_RADIUS))
        .bg(rgb(L2D_BG_PILL))
        .border(px(1.0))
        .border_color(rgb(L2D_BORDER_SOFT))
        .hover(|s| s.bg(rgb(L2D_BG_HOVER)))
        .cursor_pointer()
        .on_press(move || on_click())
        .child(
            text(label)
                .text_xs()
                .font_weight(FontWeight::MEDIUM)
                .text_color(rgb(L2D_TEXT_SECONDARY)),
        )
}

fn toggle_pill(
    label: &'static str,
    active: impl Fn() -> bool + Copy + 'static,
    on_click: impl Fn() + 'static,
) -> impl IntoElement {
    view()
        .flex()
        .flex_none()
        .h(px(30.0))
        .px(px(10.0))
        .items_center()
        .justify_center()
        .rounded(px(L2D_PILL_RADIUS))
        .border(px(1.0))
        .cursor_pointer()
        .bg(move || {
            rgb(if active() {
                L2D_ACCENT_SOFT
            } else {
                L2D_BG_PILL
            })
        })
        .border_color(move || {
            rgb(if active() {
                L2D_ACCENT_BORDER
            } else {
                L2D_BORDER_SOFT
            })
        })
        .hover(|s| s.bg(rgb(L2D_BG_HOVER)))
        .on_press(move || on_click())
        .child(
            text(label)
                .text_xs()
                .font_weight(FontWeight::MEDIUM)
                .text_color(move || {
                    rgb(if active() {
                        L2D_ACCENT_TEXT
                    } else {
                        L2D_TEXT_SECONDARY
                    })
                }),
        )
}
