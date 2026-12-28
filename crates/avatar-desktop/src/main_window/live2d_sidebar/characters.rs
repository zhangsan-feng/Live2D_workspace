//! Top-right Character Library outliner for the 2D Live2D workspace (mirrors 3D Outliner):
//! collapsible header with quick import/directory actions, character folder tree, and status bar.

use avatar_asset::live2d::{DiscoveredLive2DRig, RigThumbnail};
use nsh_core::{element::ImageSrc, prelude::*};

use super::super::{WorkbenchSignals, live2d_bar, widgets::*};
use crate::core::AppController;

#[derive(Clone)]
struct CharacterGroup {
    name: String,
    items: Vec<DiscoveredLive2DRig>,
}

fn group_discovered_rigs(rigs: &[DiscoveredLive2DRig]) -> Vec<CharacterGroup> {
    let mut groups: Vec<CharacterGroup> = Vec::new();
    for rig in rigs {
        if let Some(g) = groups.iter_mut().find(|g| g.name == rig.group_name) {
            g.items.push(rig.clone());
        } else {
            groups.push(CharacterGroup {
                name: rig.group_name.clone(),
                items: vec![rig.clone()],
            });
        }
    }
    groups
}

/// Outliner-style Character Library stacked at the top of the 2D right dock.
pub(in crate::main_window) fn character_outliner_panel(
    controller: AppController,
    ui: WorkbenchSignals,
) -> impl IntoElement {
    let groups = group_discovered_rigs(controller.discovered_live2d_rigs());
    let total_rigs = controller.discovered_live2d_rigs().len();
    if ui.live2d_expanded_groups.get().is_none() {
        ui.live2d_expanded_groups.set(Some(
            groups
                .first()
                .map(|g| vec![g.name.clone()])
                .unwrap_or_default(),
        ));
    }
    let import_ctrl = controller.clone();
    let folder_ctrl = controller.clone();
    let unload_ctrl = controller.clone();
    let dock = ui.l2d_dock;

    view()
        .flex()
        .flex_col()
        .flex_1()
        .w_full()
        .min_h(px(0.0))
        .overflow_hidden()
        .child(outliner_header(total_rigs, import_ctrl, folder_ctrl, ui))
        .child(when(
            move || dock.library_expanded.get(),
            move || {
                let list_ctrl = controller.clone();
                let unload_c = unload_ctrl.clone();
                let groups_list = groups.clone();
                view()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .w_full()
                    .min_h(px(0.0))
                    .overflow_hidden()
                    .child(
                        scroll().flex_1().w_full().min_h(px(0.0)).child(
                            view()
                                .flex()
                                .flex_col()
                                .w_full()
                                .p(px(8.0))
                                .gap(px(6.0))
                                .children(groups_list.into_iter().enumerate().map(|(idx, group)| {
                                    folder_group(list_ctrl.clone(), ui, group, idx == 0)
                                        .into_element()
                                }))
                                .child(when(
                                    move || {
                                        !ui.live2d_active_path.get().is_empty()
                                            || ui.live2d_loading.get()
                                    },
                                    move || unload_card(unload_c.clone(), ui),
                                )),
                        ),
                    )
                    .child(
                        view()
                            .flex_none()
                            .w_full()
                            .px(px(8.0))
                            .py(px(4.0))
                            .bg(rgb(L2D_BG_CARD))
                            .border_t(px(1.0))
                            .border_color(rgb(L2D_BORDER_SOFT))
                            .child(
                                text(move || ui.live2d_status.get())
                                    .text_xs()
                                    .truncate()
                                    .text_color(rgb(L2D_TEXT_MUTED)),
                            ),
                    )
            },
        ))
}

fn outliner_header(
    total_rigs: usize,
    import_ctrl: AppController,
    folder_ctrl: AppController,
    ui: WorkbenchSignals,
) -> impl IntoElement {
    let dock = ui.l2d_dock;
    view()
        .flex()
        .flex_row()
        .flex_none()
        .w_full()
        .h(px(30.0))
        .px(px(8.0))
        .gap(px(4.0))
        .items_center()
        .justify_between()
        .bg(rgb(L2D_BG_CARD))
        .border_b(move || px(if dock.library_expanded.get() { 1.0 } else { 0.0 }))
        .border_color(rgb(L2D_BORDER_SOFT))
        .child(
            view()
                .flex()
                .flex_row()
                .flex_1()
                .min_w(px(0.0))
                .items_center()
                .gap(px(5.0))
                .cursor_pointer()
                .on_press(move || {
                    dock.library_expanded.update(|v| *v = !*v);
                })
                .child(
                    text(move || {
                        SharedString::from(if dock.library_expanded.get() {
                            "▾"
                        } else {
                            "▸"
                        })
                    })
                    .text_xs()
                    .text_color(rgb(L2D_TEXT_MUTED)),
                )
                .child(
                    text("角色库")
                        .text_xs()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(rgb(L2D_TEXT_PRIMARY)),
                )
                .child(
                    text(SharedString::from(format!("({total_rigs})")))
                        .text_xs()
                        .text_color(rgb(L2D_TEXT_MUTED)),
                ),
        )
        .child(
            view()
                .flex()
                .flex_none()
                .flex_row()
                .items_center()
                .gap(px(4.0))
                .child(header_action_pill("目录", move || {
                    if let Some(dir) = folder_ctrl.active_rig_dir() {
                        let _ = open_path(dir.to_string_lossy().as_ref());
                    }
                }))
                .child(
                    view()
                        .flex()
                        .flex_none()
                        .h(px(20.0))
                        .px(px(7.0))
                        .items_center()
                        .justify_center()
                        .rounded(px(5.0))
                        .bg(rgb(L2D_ACCENT))
                        .hover(|s| s.bg(rgb(L2D_ACCENT_HOVER)))
                        .cursor_pointer()
                        .on_press(move || {
                            live2d_bar::import_live2d_dialog(import_ctrl.clone(), ui);
                        })
                        .child(
                            text("+ 导入")
                                .text_xs()
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(rgb(0xffffff)),
                        ),
                ),
        )
}

fn header_action_pill(label: &'static str, on_click: impl Fn() + 'static) -> impl IntoElement {
    view()
        .flex()
        .flex_none()
        .h(px(20.0))
        .px(px(6.0))
        .items_center()
        .justify_center()
        .rounded(px(5.0))
        .bg(rgb(L2D_BG_PILL))
        .border(px(1.0))
        .border_color(rgb(L2D_BORDER_SOFT))
        .hover(|s| s.bg(rgb(L2D_BG_HOVER)))
        .cursor_pointer()
        .on_press(on_click)
        .child(text(label).text_xs().text_color(rgb(L2D_TEXT_SECONDARY)))
}

fn folder_group(
    controller: AppController,
    ui: WorkbenchSignals,
    group: CharacterGroup,
    initially_open: bool,
) -> impl IntoElement {
    let expanded = signal(
        ui.live2d_expanded_groups
            .get()
            .map_or(initially_open, |names| names.contains(&group.name)),
    );
    let folder_key = group.name.clone();
    let group_title = SharedString::from(group.name);
    let items = group.items;

    view()
        .flex()
        .flex_col()
        .w_full()
        .gap(px(6.0))
        .child(
            view()
                .flex()
                .flex_row()
                .w_full()
                .px(px(6.0))
                .py(px(5.0))
                .gap(px(6.0))
                .items_center()
                .rounded(px(8.0))
                .cursor_pointer()
                .hover(|s| s.bg(rgb(L2D_BG_HOVER)))
                .on_press(move || {
                    let open = !expanded.get();
                    expanded.set(open);
                    ui.live2d_expanded_groups.update(|saved| {
                        let names = saved.get_or_insert_with(Vec::new);
                        names.retain(|name| name != &folder_key);
                        if open {
                            names.push(folder_key.clone());
                        }
                    });
                })
                .child(
                    text(move || SharedString::from(if expanded.get() { "⌄" } else { "›" }))
                        .text_xs()
                        .text_color(rgb(L2D_TEXT_MUTED)),
                )
                .child(text("📁").text_xs().text_color(rgb(L2D_TEXT_SECONDARY)))
                .child(
                    text(group_title)
                        .text_xs()
                        .font_weight(FontWeight::SEMIBOLD)
                        .truncate()
                        .text_color(rgb(L2D_TEXT_PRIMARY)),
                ),
        )
        .child(when(
            move || expanded.get(),
            move || {
                let c = controller.clone();
                view()
                    .flex()
                    .flex_col()
                    .w_full()
                    .gap(px(6.0))
                    .pl(px(4.0))
                    .children(
                        items
                            .clone()
                            .into_iter()
                            .map(move |entry| rig_card(c.clone(), ui, entry).into_element()),
                    )
            },
        ))
}

fn rig_card(
    controller: AppController,
    ui: WorkbenchSignals,
    entry: DiscoveredLive2DRig,
) -> impl IntoElement {
    let press_path = entry
        .rig_path
        .canonicalize()
        .unwrap_or_else(|_| entry.rig_path.clone());
    let path_key = SharedString::from(press_path.to_string_lossy().into_owned());
    let selected_key = path_key.clone();
    let selected_key_border = path_key.clone();
    let title = SharedString::from(entry.variant_name.clone());
    let subtitle = SharedString::from(format!(
        "{}×{} · {} 层",
        entry.canvas_width, entry.canvas_height, entry.part_count
    ));
    let badge_char = entry
        .group_name
        .chars()
        .next()
        .map(|c| c.to_string())
        .unwrap_or_else(|| "2D".to_owned());

    view()
        .flex()
        .flex_row()
        .w_full()
        .p(px(8.0))
        .gap(px(10.0))
        .items_center()
        .rounded(px(12.0))
        .border(px(1.0))
        .cursor_pointer()
        .bg(move || {
            let is_sel = super::super::live2d_switch::selected_path(ui) == selected_key;
            rgb(if is_sel {
                L2D_ACCENT_SOFT
            } else {
                L2D_BG_CARD
            })
        })
        .border_color(move || {
            let is_sel = super::super::live2d_switch::selected_path(ui) == selected_key_border;
            rgb(if is_sel {
                L2D_ACCENT_BORDER
            } else {
                L2D_BORDER_SOFT
            })
        })
        .hover(|s| s.bg(rgb(L2D_BG_HOVER)))
        .on_press(move || {
            live2d_bar::load_rig_async(controller.clone(), ui, press_path.clone());
        })
        .child(thumbnail_box(entry.thumbnail, badge_char))
        .child(
            view()
                .flex()
                .flex_col()
                .flex_1()
                .min_w(px(0.0))
                .gap(px(3.0))
                .child(
                    text(title)
                        .text_xs()
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(rgb(L2D_TEXT_PRIMARY)),
                )
                .child(
                    text(subtitle)
                        .text_xs()
                        .truncate()
                        .text_color(rgb(L2D_TEXT_MUTED)),
                ),
        )
}

fn thumbnail_box(thumb: Option<RigThumbnail>, fallback_label: String) -> impl IntoElement {
    let base = view()
        .flex()
        .flex_none()
        .w(px(40.0))
        .h(px(48.0))
        .rounded(px(8.0))
        .bg(rgb(L2D_BG_PILL))
        .border(px(1.0))
        .border_color(rgb(L2D_BORDER_SOFT))
        .items_center()
        .justify_center()
        .overflow_hidden();

    if let Some(t) = thumb {
        let src = ImageSrc::rgba(t.width, t.height, t.rgba8).size(size(px(40.0), px(48.0)));
        base.child(
            image(src)
                .w(px(40.0))
                .h(px(48.0))
                .object_fit(ResizeMode::Cover),
        )
    } else {
        base.child(
            text(SharedString::from(fallback_label))
                .text_xs()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(rgb(L2D_ACCENT_TEXT)),
        )
    }
}

fn unload_card(controller: AppController, ui: WorkbenchSignals) -> impl IntoElement {
    view()
        .flex()
        .flex_row()
        .w_full()
        .mt(px(4.0))
        .px(px(10.0))
        .py(px(7.0))
        .items_center()
        .justify_between()
        .rounded(px(10.0))
        .border(px(1.0))
        .cursor_pointer()
        .bg(move || {
            let active = super::super::live2d_switch::selected_path(ui).is_empty();
            rgb(if active { L2D_ACCENT_SOFT } else { L2D_BG_PILL })
        })
        .border_color(move || {
            let active = super::super::live2d_switch::selected_path(ui).is_empty();
            rgb(if active {
                L2D_ACCENT_BORDER
            } else {
                L2D_BORDER_SOFT
            })
        })
        .hover(|s| s.bg(rgb(L2D_BG_HOVER)))
        .on_press(move || {
            super::super::live2d_switch::cancel(ui);
            controller.cancel_live2d_load();
            ui.live2d_uploading.set(false);
            controller.unload_live2d_rig();
            ui.live2d_active_path.set(SharedString::from(""));
            ui.live2d_zoom_pct.set(100);
            ui.live2d_status.set(SharedString::from("未加载角色"));
            ui.live2d_revision.update(|n| *n = n.wrapping_add(1));
            ui.layer_revision.update(|n| *n = n.wrapping_add(1));
        })
        .child(
            text("卸载当前角色")
                .text_xs()
                .font_weight(FontWeight::MEDIUM)
                .text_color(rgb(L2D_TEXT_SECONDARY)),
        )
        .child(text("清空").text_xs().text_color(rgb(L2D_TEXT_MUTED)))
}
