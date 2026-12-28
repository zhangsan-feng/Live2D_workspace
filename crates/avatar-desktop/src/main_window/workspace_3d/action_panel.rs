//! Independent action properties: animation, blend, keyframes and expressions.
use super::{
    b3d_action, b3d_toggle,
    core::OutlinerItem,
    properties_panels::panel_card,
    timeline::{apply, import_vmd},
};
use crate::{
    core::AppController,
    main_window::{WorkbenchSignals, widgets::*},
};
use avatar_pipeline::BuiltinAction3D;
use nsh_core::prelude::*;
fn target(c: &AppController, ui: WorkbenchSignals) -> Option<usize> {
    match ui.w3d.selected.get() {
        OutlinerItem::Model(i) if i < c.objects_3d().len() => Some(i),
        _ => c.selected_model_3d(),
    }
}
fn card(title: &str) -> View {
    panel_card().p(px(6.)).gap(px(5.)).child(
        text(title.to_owned())
            .text_xs()
            .font_weight(FontWeight::MEDIUM)
            .text_color(rgb(B3D_TEXT_PRIMARY)),
    )
}
fn row() -> View {
    view()
        .flex()
        .flex_row()
        .flex_wrap()
        .gap(px(3.))
        .items_center()
}
pub(super) fn action_panel(c: AppController, ui: WorkbenchSignals) -> impl IntoElement {
    let w = ui.w3d;
    let imports = c.clone();
    let blend = c.clone();
    let new = c.clone();
    let clear = c.clone();
    let save = c.clone();
    let play = c.clone();
    let loop_c = c.clone();
    let less = c.clone();
    let more = c.clone();
    let unblend = c.clone();
    let add = c.clone();
    let del = c.clone();
    let prev = c.clone();
    let next = c.clone();
    let expr = c.clone();
    let shorter = c.clone();
    let longer = c.clone();
    view()
        .flex()
        .flex_col()
        .w_full()
        .gap(px(6.))
        .child(
            card("动作库").child(
                row().children(
                    [
                        ("待机", BuiltinAction3D::Idle),
                        ("点头", BuiltinAction3D::Nod),
                        ("摇头", BuiltinAction3D::Shake),
                        ("摆手", BuiltinAction3D::Wave),
                    ]
                    .into_iter()
                    .map(move |(label, kind)| {
                        let c = c.clone();
                        b3d_action(label, move || {
                            if let Some(i) = target(&c, ui) {
                                let result = c
                                    .builtin_action_3d(i, kind)
                                    .and_then(|_| c.set_timeline_playing_3d(true));
                                apply(ui, result);
                                w.timeline_open.set(true);
                            } else {
                                w.set_hint("请先选择角色");
                            }
                        })
                    }),
                ),
            ),
        )
        .child(
            card("当前动作")
                .child(
                    text(move || {
                        let s = w.timeline.get();
                        SharedString::from(format!(
                            "{} · {}/{} 帧 · {} 表情轨道",
                            s.name.unwrap_or("未载入".into()),
                            s.frame,
                            s.end,
                            s.morph_tracks
                        ))
                    })
                    .text_xs()
                    .text_color(rgb(B3D_TEXT_SECONDARY)),
                )
                .child(
                    row()
                        .child(b3d_action("导入 VMD", move || {
                            import_vmd(imports.clone(), ui, false)
                        }))
                        .child(b3d_action("新动作", move || {
                            if let Some(i) = target(&new, ui) {
                                apply(ui, new.new_action_3d(i));
                                w.timeline_open.set(true);
                            }
                        }))
                        .child(b3d_action("保存 VMD", move || {
                            save_motion(save.clone(), ui)
                        }))
                        .child(b3d_action("卸载", move || {
                            apply(ui, clear.clear_timeline_3d())
                        })),
                )
                .child(
                    row()
                        .child(b3d_toggle(
                            "播放",
                            move || w.timeline.get().playing,
                            move || {
                                apply(
                                    ui,
                                    play.set_timeline_playing_3d(!play.timeline_3d().playing),
                                )
                            },
                        ))
                        .child(b3d_toggle(
                            "循环",
                            move || w.timeline.get().name.is_some() && w.timeline.get().looping,
                            move || {
                                apply(
                                    ui,
                                    loop_c.set_timeline_looping_3d(!loop_c.timeline_3d().looping),
                                )
                            },
                        )),
                ),
        )
        .child(
            card("双动作混合")
                .child(
                    text(move || {
                        let s = w.timeline.get();
                        SharedString::from(format!(
                            "{} · {}%",
                            s.blend_name.unwrap_or("无第二动作".into()),
                            s.blend_percent
                        ))
                    })
                    .text_xs()
                    .text_color(rgb(B3D_TEXT_SECONDARY)),
                )
                .child(
                    row()
                        .child(b3d_action("导入第二动作", move || {
                            import_vmd(blend.clone(), ui, true)
                        }))
                        .child(b3d_action("移除", move || {
                            apply(ui, unblend.clear_blend_3d())
                        })),
                )
                .child(
                    row()
                        .child(b3d_action("−10%", move || {
                            apply(
                                ui,
                                less.set_blend_3d(
                                    less.timeline_3d().blend_percent.saturating_sub(10),
                                ),
                            )
                        }))
                        .child(b3d_action("+10%", move || {
                            apply(
                                ui,
                                more.set_blend_3d((more.timeline_3d().blend_percent + 10).min(100)),
                            )
                        })),
                ),
        )
        .child(
            card("骨骼关键帧")
                .child(
                    text(move || {
                        let s = w.timeline.get();
                        SharedString::from(format!(
                            "{} · 第 {} 帧 {}",
                            s.selected_bone.unwrap_or("先在骨骼页选骨骼".into()),
                            s.frame,
                            if s.selected_key { "◆" } else { "◇" }
                        ))
                    })
                    .text_xs()
                    .text_color(rgb(B3D_TEXT_PRIMARY)),
                )
                .child(
                    row()
                        .child(b3d_action("插入/更新", move || {
                            apply(ui, add.edit_bone_key_3d(true))
                        }))
                        .child(b3d_action("删除", move || {
                            apply(ui, del.edit_bone_key_3d(false))
                        })),
                )
                .child(
                    row()
                        .child(b3d_action("长度 −30", move || {
                            apply(ui, shorter.resize_action_3d(-30))
                        }))
                        .child(b3d_action("长度 +30", move || {
                            apply(ui, longer.resize_action_3d(30))
                        })),
                )
                .child(
                    row()
                        .child(b3d_action("上一关键帧", move || {
                            if let Some(f) = prev.timeline_3d().previous_key {
                                apply(ui, prev.seek_timeline_3d(f));
                            }
                        }))
                        .child(b3d_action("下一关键帧", move || {
                            if let Some(f) = next.timeline_3d().next_key {
                                apply(ui, next.seek_timeline_3d(f));
                            }
                        })),
                ),
        )
        .child(dynamic(move || {
            let _ = ui.model_revision.get();
            let Some(i) = target(&expr, ui) else {
                return vec![];
            };
            let mut out = card("表情 / Morph");
            for m in expr.morphs_3d(i) {
                let dec = expr.clone();
                let inc = expr.clone();
                let auto = expr.clone();
                let insert = expr.clone();
                let delete = expr.clone();
                let idx = m.index;
                let weight = m.manual.unwrap_or(0.);
                out = out.child(
                    view()
                        .flex()
                        .flex_col()
                        .gap(px(2.))
                        .child(
                            text(format!(
                                "{} · {}",
                                m.name,
                                m.manual.map(|v| format!("{v:.1}")).unwrap_or("动画".into())
                            ))
                            .text_xs()
                            .text_color(rgb(B3D_TEXT_SECONDARY)),
                        )
                        .child(
                            row()
                                .child(b3d_action("−", move || {
                                    if let Err(e) =
                                        dec.set_morph_3d(i, idx, Some((weight - 0.1).max(0.)))
                                    {
                                        w.set_hint(e)
                                    }
                                }))
                                .child(b3d_action("+", move || {
                                    if let Err(e) =
                                        inc.set_morph_3d(i, idx, Some((weight + 0.1).min(1.)))
                                    {
                                        w.set_hint(e)
                                    }
                                }))
                                .child(b3d_action("自动", move || {
                                    let _ = auto.set_morph_3d(i, idx, None);
                                }))
                                .child(b3d_action("◆", move || {
                                    apply(ui, insert.edit_morph_key_3d(i, idx, true))
                                }))
                                .child(b3d_action("删帧", move || {
                                    apply(ui, delete.edit_morph_key_3d(i, idx, false))
                                })),
                        ),
                );
            }
            vec![out.into_element()]
        }))
}

fn save_motion(c: AppController, ui: WorkbenchSignals) {
    use nsh_core::file_dialog::{FileFilter, SaveDialog};
    let mut dialog = SaveDialog::new()
        .title("保存骨骼与表情动作")
        .file_name("action.vmd")
        .filter(FileFilter::new("VMD", ["vmd"]));
    if let Ok(dir) = std::path::Path::new("models/3D").canonicalize() {
        dialog = dialog.directory(dir);
    }
    let pick = pick_save_path(dialog);
    spawn(async move {
        match pick.await {
            Ok(Some(path)) => {
                let r = crate::background_task::BlockingTask::spawn(move || c.export_vmd_3d(&path))
                    .await;
                ui.w3d.set_hint(match r {
                    Ok(()) => "动作已保存".into(),
                    Err(e) => format!("保存失败：{e}"),
                });
            }
            Ok(None) => {}
            Err(e) => ui.w3d.set_hint(e),
        }
    });
}
