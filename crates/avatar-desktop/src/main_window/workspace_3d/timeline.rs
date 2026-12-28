//! Native 3D VMD timeline transport and frame ruler.
use super::{b3d_action, b3d_toggle, core::OutlinerItem, editor_frame, header_strip};
use crate::{
    background_task::BlockingTask,
    core::AppController,
    main_window::{WorkbenchSignals, widgets::*},
};
use avatar_pipeline::TimelineSnapshot3D;
use nsh_core::{
    file_dialog::{FileFilter, OpenDialog},
    prelude::*,
};

pub(super) fn apply(ui: WorkbenchSignals, result: Result<TimelineSnapshot3D, String>) {
    match result {
        Ok(state) => ui.w3d.timeline.set(state),
        Err(e) => ui.w3d.set_hint(format!("VMD：{e}")),
    }
}
pub(super) fn import_vmd(controller: AppController, ui: WorkbenchSignals, blend: bool) {
    if ui.w3d.timeline_importing.get() {
        return;
    }
    let target = match ui.w3d.selected.get() {
        OutlinerItem::Model(i) => Some(i),
        _ => controller.selected_model_3d(),
    };
    let Some(target) = target else {
        ui.w3d.set_hint("请先选择带骨骼的 3D 模型");
        return;
    };
    ui.w3d.timeline_importing.set(true);
    let mut dialog = OpenDialog::files()
        .title("导入 VMD 骨骼动作")
        .multiple(false)
        .filter(FileFilter::new("VMD 动作", ["vmd"]));
    if let Ok(root) = std::path::Path::new("models/3D").canonicalize() {
        dialog = dialog.directory(root);
    }
    let pick = pick_paths(dialog);
    spawn(async move {
        match pick.await {
            Ok(Some(paths)) => {
                if let Some(path) = paths.into_iter().next() {
                    let result = BlockingTask::spawn(move || {
                        if blend {
                            controller.import_blend_vmd_3d(&path)
                        } else {
                            controller.import_vmd_3d(&path, target)
                        }
                    })
                    .await;
                    match &result {
                        Ok(s) => ui.w3d.set_hint(format!(
                            "VMD 已导入：匹配 {}/{} 骨骼轨道",
                            s.matched_tracks, s.total_tracks
                        )),
                        Err(e) => ui.w3d.set_hint(format!("VMD 导入失败：{e}")),
                    }
                    if let Ok(state) = result {
                        ui.w3d.timeline.set(state);
                    }
                }
            }
            Ok(None) => {}
            Err(e) => ui.w3d.set_hint(format!("文件选择失败：{e}")),
        }
        ui.w3d.timeline_importing.set(false);
    });
}
fn transport(controller: AppController, ui: WorkbenchSignals) -> impl IntoElement {
    let w = ui.w3d;
    let first = controller.clone();
    let prev = controller.clone();
    let play = controller.clone();
    let next = controller.clone();
    let last = controller.clone();
    let looping = controller.clone();
    view()
        .flex()
        .flex_row()
        .items_center()
        .gap(px(3.))
        .child(b3d_action("|◀", move || {
            apply(ui, first.seek_timeline_3d(0))
        }))
        .child(b3d_action("◀", move || {
            apply(
                ui,
                prev.seek_timeline_3d(prev.timeline_3d().frame.saturating_sub(1)),
            )
        }))
        .child(
            view()
                .flex_none()
                .px(px(8.))
                .py(px(3.))
                .rounded(px(B3D_CONTROL_RADIUS))
                .cursor_pointer()
                .bg(move || {
                    rgb(if w.timeline.get().playing {
                        B3D_ACCENT
                    } else {
                        B3D_BG_SUBPANEL
                    })
                })
                .on_press(move || {
                    apply(
                        ui,
                        play.set_timeline_playing_3d(!play.timeline_3d().playing),
                    )
                })
                .child(
                    text(move || {
                        if w.timeline.get().playing {
                            "⏸"
                        } else {
                            "▶"
                        }
                    })
                    .text_xs()
                    .text_color(rgb(B3D_TEXT_PRIMARY)),
                ),
        )
        .child(b3d_action("▶|", move || {
            apply(
                ui,
                next.seek_timeline_3d(next.timeline_3d().frame.saturating_add(1)),
            )
        }))
        .child(b3d_action("⏭", move || {
            apply(ui, last.seek_timeline_3d(last.timeline_3d().end))
        }))
        .child(b3d_toggle(
            "循环",
            move || w.timeline.get().name.is_some() && w.timeline.get().looping,
            move || {
                apply(
                    ui,
                    looping.set_timeline_looping_3d(!looping.timeline_3d().looping),
                )
            },
        ))
}
fn ruler(controller: AppController, ui: WorkbenchSignals) -> impl IntoElement {
    let w = ui.w3d;
    view()
        .flex()
        .flex_col()
        .w_full()
        .gap(px(2.))
        .bg(rgb(B3D_BG_FIELD))
        .child(
            view()
                .flex()
                .flex_row()
                .w_full()
                .h(px(24.))
                .items_center()
                .justify_between()
                .children((0..=10u32).map(move |i| {
                    let c = controller.clone();
                    let frame = move || ((w.timeline.get().end as u64 * i as u64) / 10) as u32;
                    view()
                        .flex_1()
                        .items_center()
                        .cursor_pointer()
                        .rounded(px(B3D_CONTROL_RADIUS))
                        .bg(move || {
                            let state = w.timeline.get();
                            let f = frame();
                            rgb(if state.name.is_some() && state.frame == f {
                                B3D_ACCENT
                            } else {
                                B3D_BG_FIELD
                            })
                        })
                        .hover(|s| s.bg(rgb(B3D_BG_HOVER)))
                        .on_press(move || apply(ui, c.seek_timeline_3d(frame())))
                        .child(
                            text(move || SharedString::from(frame().to_string()))
                                .text_xs()
                                .text_color(rgb(B3D_TEXT_SECONDARY)),
                        )
                })),
        )
        .child(
            view()
                .flex()
                .flex_row()
                .h(px(4.))
                .w_full()
                .bg(rgb(B3D_BG_PANEL))
                .child(
                    view()
                        .h_full()
                        .flex_grow(move || {
                            let s = w.timeline.get();
                            if s.end == 0 {
                                0.0
                            } else {
                                s.frame as f32 / s.end as f32
                            }
                        })
                        .bg(rgb(B3D_ACCENT)),
                )
                .child(view().h_full().flex_grow(move || {
                    let s = w.timeline.get();
                    if s.end == 0 {
                        1.0
                    } else {
                        1.0 - s.frame as f32 / s.end as f32
                    }
                })),
        )
}
pub fn timeline_panel(controller: AppController, ui: WorkbenchSignals) -> impl IntoElement {
    let w = ui.w3d;
    let import = controller.clone();
    let clear = controller.clone();
    let ruler_ctrl = controller.clone();
    editor_frame()
        .flex_none()
        .w_full()
        .h(move || px(w.timeline_height.get()))
        .child(
            header_strip()
                .justify_between()
                .child(
                    view()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap(px(4.))
                        .child(
                            text("时间轴")
                                .text_xs()
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(rgb(B3D_TEXT_PRIMARY)),
                        )
                        .child(b3d_action("+ VMD", move || {
                            import_vmd(import.clone(), ui, false)
                        }))
                        .child(b3d_action("卸载", move || {
                            apply(ui, clear.clear_timeline_3d())
                        })),
                )
                .child(transport(controller, ui))
                .child(
                    text(move || {
                        let s = w.timeline.get();
                        SharedString::from(format!(
                            "{} 帧 {} / {} · 30 fps",
                            if s.selected_key { "◆" } else { "◇" },
                            s.frame,
                            s.end
                        ))
                    })
                    .text_xs()
                    .text_color(rgb(B3D_TEXT_PRIMARY)),
                ),
        )
        .child(ruler(ruler_ctrl, ui))
        .child(
            view()
                .flex()
                .flex_col()
                .flex_1()
                .w_full()
                .p(px(6.))
                .gap(px(3.))
                .child(
                    text(move || {
                        let s = w.timeline.get();
                        SharedString::from(if w.timeline_importing.get() {
                            "正在导入 VMD…".to_owned()
                        } else if let Some(name) = s.name {
                            format!(
                                "{} · {} · {} / {} 骨骼轨道",
                                name,
                                s.target.unwrap_or_default(),
                                s.matched_tracks,
                                s.total_tracks
                            )
                        } else {
                            "选择角色后点击 + VMD 导入骨骼动作".to_owned()
                        })
                    })
                    .text_xs()
                    .truncate()
                    .text_color(rgb(B3D_TEXT_SECONDARY)),
                ),
        )
}
