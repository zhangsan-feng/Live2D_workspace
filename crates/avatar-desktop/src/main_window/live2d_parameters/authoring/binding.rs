//! Edit a node's parameter axes, navigate real keyform points and author channel values.
use super::*;
use avatar_core::live2d::layer_tree::{
    AnimationTarget,
    parameter_shapes::{MAX_AXES, ParameterBinding, ParameterForm, same_location},
};

pub(super) fn panel(
    c: &AppController,
    ui: WorkbenchSignals,
    snap: &LayerTreeSnapshot,
    node: NodeId,
    status: Signal<SharedString>,
) -> View {
    let n = &snap.tree.nodes[node];
    let b = n.capabilities.parameter_binding.clone().unwrap_or_default();
    let open = signal(false);
    let search = signal(String::new());
    let ctrl = c.clone();
    let axes = b.axes.clone();
    let catalog = snap.tree.parameter_catalog();
    let mut card = view()
        .flex()
        .flex_col()
        .gap(px(4.0))
        .child(header("参数关键形状"));
    for id in &b.axes {
        let id = id.clone();
        let remove = c.clone();
        let mut next = b.axes.clone();
        next.retain(|a| a != &id);
        card = card.child(
            view()
                .flex()
                .flex_row()
                .items_center()
                .gap(px(4.0))
                .child(text(format!("轴：{id}")).flex_1().truncate().text_xs())
                .child(action_button("移除", move || {
                    if next.is_empty() {
                        status.set("请使用清空绑定移除最后一个轴及其关键点".into());
                    } else {
                        submit(
                            &remove,
                            ui,
                            status,
                            ParameterShapeEdit::SetAxes {
                                node,
                                axes: next.clone(),
                            },
                        );
                    }
                })),
        );
    }
    if axes.len() < MAX_AXES {
        card = card
            .child(action_button("＋ 关联参数", move || {
                open.update(|v| *v = !*v)
            }))
            .child(when(
                move || open.get(),
                move || {
                    let list = catalog.clone();
                    let base = axes.clone();
                    let c = ctrl.clone();
                    view()
                        .flex()
                        .flex_col()
                        .gap(px(3.0))
                        .child(
                            input()
                                .placeholder("搜索参数名称或 ID")
                                .h(px(24.0))
                                .text_xs()
                                .on_change(move |s: &str| search.set(s.to_owned())),
                        )
                        .child({
                            let c = c.clone();
                            let base = base.clone();
                            action_button("按 Runtime ID 绑定", move || {
                                let id = search.get().trim().to_owned();
                                if base.contains(&id)
                                    || c.layer_tree_snapshot().tree.parameter_spec(&id).is_none()
                                {
                                    status.set("请输入已定义的准确参数 ID".into());
                                    return;
                                }
                                let mut next = base.clone();
                                next.push(id);
                                submit(
                                    &c,
                                    ui,
                                    status,
                                    ParameterShapeEdit::SetAxes { node, axes: next },
                                );
                            })
                        })
                        .child(
                            scroll().h(px(125.0)).w_full().child(
                                view()
                                    .flex()
                                    .flex_col()
                                    .gap(px(2.0))
                                    .child(dynamic(move || {
                                        let query = search.get().to_lowercase();
                                        list.iter()
                                            .filter(|p| {
                                                !base.contains(&p.id)
                                                    && (p.id.to_lowercase().contains(&query)
                                                        || p.name.to_lowercase().contains(&query))
                                            })
                                            .map(|p| {
                                                let mut next = base.clone();
                                                next.push(p.id.clone());
                                                let c = c.clone();
                                                view()
                                                    .w_full()
                                                    .px(px(4.0))
                                                    .py(px(2.0))
                                                    .cursor_pointer()
                                                    .hover(|s| s.bg(rgb(L2D_BG_HOVER)))
                                                    .on_press(move || {
                                                        submit(
                                                            &c,
                                                            ui,
                                                            status,
                                                            ParameterShapeEdit::SetAxes {
                                                                node,
                                                                axes: next.clone(),
                                                            },
                                                        )
                                                    })
                                                    .child(
                                                        text(format!("{} · {}", p.name, p.id))
                                                            .text_xs()
                                                            .truncate(),
                                                    )
                                                    .into_element()
                                            })
                                            .collect::<Vec<_>>()
                                    })),
                            ),
                        )
                },
            ));
    }
    if b.axes.is_empty() {
        let existing = snap.tree.related_parameters(node);
        if !existing.is_empty() && existing.len() <= MAX_AXES {
            let ctrl = c.clone();
            card = card.child(action_button("使用模型已有控制轴", move || {
                submit(
                    &ctrl,
                    ui,
                    status,
                    ParameterShapeEdit::SetAxes {
                        node,
                        axes: existing.clone(),
                    },
                )
            }));
        }
        return card.child(
            text("选择参数后即可创建变形关键点。")
                .text_xs()
                .text_color(rgb(L2D_TEXT_MUTED)),
        );
    }
    let at_ctrl = c.clone();
    let at_binding = b.clone();
    card = card.child(
        text(move || {
            let _ = ui.live2d_param_rev.get();
            let _ = ui.live2d_mode.get();
            format!(
                "当前位置：{}",
                location_label(&coordinate(&at_ctrl, &at_binding))
            )
        })
        .text_xs()
        .text_color(rgb(L2D_TEXT_SECONDARY)),
    );
    let add = c.clone();
    let add_b = b.clone();
    let delete = c.clone();
    let delete_b = b.clone();
    let capture = c.clone();
    let capture_b = b.clone();
    let clear = c.clone();
    card = card
        .child(
            view()
                .flex()
                .flex_row()
                .flex_wrap()
                .gap(px(3.0))
                .child(action_button("＋ 关键点", move || {
                    let location = freeze_coordinate(&add, ui, &add_b);
                    let values = add_b.sample(&location);
                    submit(
                        &add,
                        ui,
                        status,
                        ParameterShapeEdit::SetForm {
                            node,
                            form: ParameterForm { location, values },
                        },
                    )
                }))
                .child(action_button("删除当前点", move || {
                    submit(
                        &delete,
                        ui,
                        status,
                        ParameterShapeEdit::RemoveForm {
                            node,
                            location: freeze_coordinate(&delete, ui, &delete_b),
                        },
                    )
                }))
                .child(action_button("清空绑定", move || {
                    submit(
                        &clear,
                        ui,
                        status,
                        ParameterShapeEdit::ClearBinding { node },
                    )
                })),
        )
        .child(action_button(
            "复制动作帧形状（保留原动作）",
            move || {
                submit(
                    &capture,
                    ui,
                    status,
                    ParameterShapeEdit::CaptureAnimation {
                        node,
                        location: freeze_coordinate(&capture, ui, &capture_b),
                        time: ui.node_animation_clock.get().time,
                    },
                )
            },
        ))
        .child(point_grid(c, ui, &b));
    let mut channels = vec![
        ("位移 X".into(), AnimationTarget::TranslateX),
        ("位移 Y".into(), AnimationTarget::TranslateY),
        ("旋转".into(), AnimationTarget::Rotation),
        ("缩放 X".into(), AnimationTarget::ScaleX),
        ("缩放 Y".into(), AnimationTarget::ScaleY),
        ("不透明度".into(), AnimationTarget::Opacity),
        ("层序".into(), AnimationTarget::DrawOrder),
        ("变形强度".into(), AnimationTarget::WarpStrength),
        ("网格弯曲 X".into(), AnimationTarget::MeshBendX),
        ("网格弯曲 Y".into(), AnimationTarget::MeshBendY),
    ];
    if !n.is_group() {
        if let Some(mesh) = &n.capabilities.mesh {
            for &i in &mesh.marked_vertices {
                channels.push((format!("顶点 {i} X"), AnimationTarget::BindVertexX(i)));
                channels.push((format!("顶点 {i} Y"), AnimationTarget::BindVertexY(i)));
            }
        }
    }
    let fields_open = signal(true);
    card.child(action_button("关键形状属性 ▾", move || {
        fields_open.update(|v| *v = !*v)
    }))
    .child(when(move || fields_open.get(), {
        let ctrl = c.clone();
        let b = b.clone();
        move || {
            view().flex().flex_col().gap(px(2.0)).children(
                channels
                    .clone()
                    .into_iter()
                    .map(|(label, target)| channel(&ctrl, ui, node, status, &b, label, target)),
            )
        }
    }))
}
fn coordinate(c: &AppController, b: &ParameterBinding) -> Vec<f32> {
    let snap = c.layer_tree_snapshot();
    b.axes
        .iter()
        .map(|id| {
            let v = c.get_studio_live2d_param(id);
            snap.tree
                .parameter_spec(id)
                .map_or(v, |p| v.clamp(p.min, p.max))
        })
        .collect()
}
fn freeze_coordinate(c: &AppController, ui: WorkbenchSignals, b: &ParameterBinding) -> Vec<f32> {
    let location = coordinate(c, b);
    if !ui.live2d_mode.get().is_manual_pose() {
        jump(c, ui, b, &location);
    }
    location
}
fn location_label(location: &[f32]) -> String {
    location
        .iter()
        .map(|v| format!("{v:.3}"))
        .collect::<Vec<_>>()
        .join(" / ")
}
fn jump(c: &AppController, ui: WorkbenchSignals, b: &ParameterBinding, location: &[f32]) {
    let edit = c.begin_parameter_edit();
    for (id, &v) in b.axes.iter().zip(location) {
        c.update_parameter_edit(edit, id, v);
    }
    if !ui.live2d_mode.get().is_manual_pose() {
        ui.live2d_mode.set(avatar_core::Live2DTrackingMode::Manual);
    }
    ui.live2d_param_rev.update(|v| *v = v.wrapping_add(1));
}
fn point_grid(c: &AppController, ui: WorkbenchSignals, b: &ParameterBinding) -> View {
    let mut grid = view()
        .flex()
        .flex_col()
        .gap(px(3.0))
        .child(text(format!("已保存关键点：{}", b.forms.len())).text_xs());
    if b.forms.is_empty() {
        return grid;
    }
    // Compact tensor grid for one/two axes; larger and three-axis bindings retain a scrollable key list.
    let stops: Vec<Vec<f32>> = (0..b.axes.len())
        .map(|i| {
            let mut keys: Vec<_> = b.forms.iter().map(|f| f.location[i]).collect();
            keys.sort_by(f32::total_cmp);
            keys.dedup();
            keys
        })
        .collect();
    if stops.len() <= 2
        && stops.iter().map(Vec::len).product::<usize>() <= 64
        && stops[0].len() <= 8
    {
        let y = if stops.len() == 2 {
            stops[1].clone()
        } else {
            vec![0.0]
        };
        for v in y {
            let mut row = view().flex().flex_row().gap(px(2.0));
            if stops.len() == 2 {
                row = row.child(text(format!("{v:.1}")).w(px(35.0)).text_xs());
            }
            for &x in &stops[0] {
                let location = if stops.len() == 2 {
                    vec![x, v]
                } else {
                    vec![x]
                };
                let exists = b
                    .forms
                    .iter()
                    .any(|f| same_location(&f.location, &location));
                let ctrl = c.clone();
                let bind = b.clone();
                let read = c.clone();
                let read_b = b.clone();
                let current = location.clone();
                row = row.child(
                    view()
                        .flex_1()
                        .h(px(22.0))
                        .rounded(px(3.0))
                        .items_center()
                        .justify_center()
                        .bg(move || {
                            let _ = ui.live2d_param_rev.get();
                            rgb(if same_location(&coordinate(&read, &read_b), &current) {
                                L2D_ACCENT_SOFT
                            } else {
                                L2D_BG_CONTROL
                            })
                        })
                        .border(px(1.0))
                        .border_color(rgb(if exists { L2D_ACCENT } else { L2D_BORDER_SOFT }))
                        .cursor_pointer()
                        .on_press(move || jump(&ctrl, ui, &bind, &location))
                        .child(
                            text(format!("{} {:.1}", if exists { "●" } else { "○" }, x)).text_xs(),
                        ),
                );
            }
            grid = grid.child(row);
        }
    }
    let ctrl = c.clone();
    let bind = b.clone();
    grid.child(
        scroll()
            .h(px((b.forms.len() as f32 * 23.0).min(116.0)))
            .w_full()
            .child(
                view()
                    .flex()
                    .flex_col()
                    .children(b.forms.clone().into_iter().map(move |f| {
                        let c = ctrl.clone();
                        let b = bind.clone();
                        view()
                            .w_full()
                            .px(px(4.0))
                            .h(px(23.0))
                            .cursor_pointer()
                            .hover(|s| s.bg(rgb(L2D_BG_HOVER)))
                            .child(
                                text(format!(
                                    "● {} · {} 通道",
                                    location_label(&f.location),
                                    f.values.len()
                                ))
                                .text_xs(),
                            )
                            .on_press(move || jump(&c, ui, &b, &f.location))
                    })),
            ),
    )
}
fn channel(
    c: &AppController,
    ui: WorkbenchSignals,
    node: NodeId,
    status: Signal<SharedString>,
    b: &ParameterBinding,
    label: String,
    target: AnimationTarget,
) -> View {
    let read = c.clone();
    let read_b = b.clone();
    let read_target = target.clone();
    let ctrl = c.clone();
    let bind = b.clone();
    let draft = signal(None::<String>);
    view()
        .flex()
        .flex_row()
        .items_center()
        .gap(px(4.0))
        .child(text(label).flex_1().truncate().text_xs())
        .child(
            input()
                .w(px(72.0))
                .h(px(23.0))
                .px(px(3.0))
                .text_xs()
                .bg(rgb(L2D_BG_CONTROL))
                .border(px(1.0))
                .border_color(rgb(L2D_BORDER_SOFT))
                .select_text_on_focus(true)
                .value(move || {
                    let _ = ui.live2d_param_rev.get();
                    let _ = ui.live2d_mode.get();
                    draft.get().unwrap_or_else(|| {
                        format!(
                            "{:.3}",
                            read_b.value_at(&coordinate(&read, &read_b), &read_target)
                        )
                    })
                })
                .on_change(move |s: &str| draft.set(Some(s.to_owned())))
                .on_blur(move || draft.set(None))
                .on_submit(move |s: &str| {
                    if let Ok(value) = s.trim().parse::<f32>() {
                        submit(
                            &ctrl,
                            ui,
                            status,
                            ParameterShapeEdit::SetValue {
                                node,
                                location: freeze_coordinate(&ctrl, ui, &bind),
                                target: target.clone(),
                                value,
                            },
                        );
                    } else {
                        status.set("请输入有效数值".into());
                    }
                    draft.set(None);
                }),
        )
}
