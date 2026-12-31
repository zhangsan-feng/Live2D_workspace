//! Create, edit and remove user-defined parameters. Imported and canonical IDs are immutable.
use super::*;
use avatar_core::live2d::layer_tree::AnimationTarget;

#[derive(Clone, Debug, PartialEq)]
struct Draft {
    id: String,
    name: String,
    min: String,
    max: String,
    default: String,
    existing: bool,
    targets: Vec<AnimationTarget>,
}
impl Default for Draft {
    fn default() -> Self {
        Self {
            id: "ParamNew".into(),
            name: "新参数".into(),
            min: "-1".into(),
            max: "1".into(),
            default: "0".into(),
            existing: false,
            targets: vec![],
        }
    }
}
impl From<ParameterSpec> for Draft {
    fn from(p: ParameterSpec) -> Self {
        Self {
            id: p.id,
            name: p.name,
            min: p.min.to_string(),
            max: p.max.to_string(),
            default: p.default.to_string(),
            existing: true,
            targets: vec![],
        }
    }
}
fn template(node: NodeId, kind: u8) -> Draft {
    use AnimationTarget::*;
    let (suffix, name, min, max, default, targets) = match kind {
        1 => ("Opacity", "大小变透明参数", "0", "1", "1", vec![Opacity]),
        2 => (
            "PositionX",
            "大小变位置 X",
            "-10",
            "10",
            "0",
            vec![TranslateX],
        ),
        3 => ("Scale", "缩放参数", "0.5", "1.5", "1", vec![ScaleX, ScaleY]),
        4 => ("PositionY", "位置 Y", "-10", "10", "0", vec![TranslateY]),
        5 => ("Rotation", "旋转角度", "-30", "30", "0", vec![Rotation]),
        6 => (
            "WarpStrength",
            "变形强度",
            "0",
            "2",
            "1",
            vec![WarpStrength],
        ),
        _ => ("Aux", "辅助参数", "-1", "1", "0", vec![]),
    };
    Draft {
        id: format!("ParamNode{node}{suffix}"),
        name: name.into(),
        min: min.into(),
        max: max.into(),
        default: default.into(),
        existing: false,
        targets,
    }
}
pub(super) fn panel(
    c: AppController,
    ui: WorkbenchSignals,
    status: Signal<SharedString>,
    node: NodeId,
    revision: u64,
) -> View {
    let draft = signal(Draft::default());
    let open = signal(false);
    let templates_open = signal(false);
    let selection = signal(0u64);
    let edit = c.clone();
    let listing = c;
    let defined = listing
        .layer_tree_snapshot()
        .tree
        .parameters
        .iter()
        .map(|p| p.id.clone())
        .collect::<Vec<_>>();
    let can_create = listing
        .layer_tree_snapshot()
        .tree
        .node(node)
        .is_some_and(|n| {
            n.capabilities.parameter_binding.as_ref().map_or(true, |b| {
                b.axes.len() < avatar_core::live2d::layer_tree::parameter_shapes::MAX_AXES
            })
        });
    view()
        .flex()
        .flex_col()
        .gap(px(3.0))
        .child(
            view()
                .flex()
                .flex_row()
                .gap(px(5.0))
                .items_center()
                .child(
                    primary("＋ 新建并绑定", move || {
                        if !can_create {
                            status.set("此节点已达到参数上限".into());
                            return;
                        }
                        draft.set(Draft {
                            id: format!("ParamNode{node}Custom"),
                            ..Draft::default()
                        });
                        selection.update(|v| *v = v.wrapping_add(1));
                        open.set(true);
                        templates_open.set(false);
                    })
                    .flex_1(),
                )
                .child(disclosure("常用模板", templates_open).flex_1()),
        )
        .child(when(
            move || can_create && templates_open.get(),
            move || {
                let mut panel = inset();
                let presets = [
                    (0, "辅助"),
                    (1, "透明度"),
                    (2, "位移 X"),
                    (4, "位移 Y"),
                    (3, "缩放"),
                    (5, "旋转"),
                    (6, "变形强度"),
                ]
                .into_iter()
                .filter(|(kind, _)| !defined.contains(&template(node, *kind).id))
                .collect::<Vec<_>>();
                for pair in presets.chunks(2) {
                    let mut row = view().flex().flex_row().gap(px(4.0));
                    for &(kind, label) in pair {
                        let d = template(node, kind);
                        row = row.child(
                            secondary(label, move || {
                                draft.set(d.clone());
                                selection.update(|v| *v = v.wrapping_add(1));
                                templates_open.set(false);
                                open.set(true);
                            })
                            .flex_1(),
                        );
                    }
                    if pair.len() == 1 {
                        row = row.child(view().flex_1());
                    }
                    panel = panel.child(row);
                }
                panel
            },
        ))
        .child(dynamic(move || {
            let _ = ui.layer_revision.get();
            let _ = ui.live2d_revision.get();
            let snap = listing.layer_tree_snapshot();
            let related = snap.tree.related_parameters(node);
            snap.tree
                .parameters
                .iter()
                .filter(|p| !p.imported && related.contains(&p.id))
                .map(|p| {
                    let spec = p.clone();

                    view()
                        .flex()
                        .flex_row()
                        .gap(px(4.0))
                        .items_center()
                        .child(text(p.name.clone()).flex_1().truncate().text_xs())
                        .child(secondary("编辑", move || {
                            draft.set(spec.clone().into());
                            selection.update(|v| *v = v.wrapping_add(1));
                            open.set(true);
                        }))
                        .into_element()
                })
                .collect::<Vec<_>>()
        }))
        .child(when(
            move || open.get(),
            move || {
                let ctrl = edit.clone();
                inset()
                    .child(
                        text(move || {
                            if draft.get().existing {
                                "编辑参数"
                            } else {
                                "新建参数"
                            }
                        })
                        .text_xs()
                        .font_weight(FontWeight::SEMIBOLD),
                    )
                    .child(dynamic(move || {
                        // Distinct keys for selection prevent stale input values, while typing is kept local.
                        let revision = selection.get();
                        let d = draft.get_untracked();
                        let id = d.id.clone();
                        let form = view()
                            .flex()
                            .flex_col()
                            .gap(px(3.0))
                            .key(format!("parameter-draft-{revision}"))
                            .child(if d.existing {
                                field("Runtime ID", text(id).text_xs())
                            } else {
                                field(
                                    "Runtime ID",
                                    text_field(id, move |s| draft.update(|d| d.id = s.to_owned())),
                                )
                            })
                            .child(field(
                                "名称",
                                text_field(d.name, move |s| {
                                    draft.update(|d| d.name = s.to_owned())
                                }),
                            ))
                            .child(field(
                                "最小值",
                                text_field(d.min, move |s| draft.update(|d| d.min = s.to_owned())),
                            ))
                            .child(field(
                                "最大值",
                                text_field(d.max, move |s| draft.update(|d| d.max = s.to_owned())),
                            ))
                            .child(field(
                                "默认值",
                                text_field(d.default, move |s| {
                                    draft.update(|d| d.default = s.to_owned())
                                }),
                            ));
                        vec![form.into_element()]
                    }))
                    .child(
                        view()
                            .flex()
                            .flex_row()
                            .gap(px(4.0))
                            .child(primary("应用", move || {
                                let d = draft.get();
                                let (Ok(min), Ok(max), Ok(default)) = (
                                    d.min.parse::<f32>(),
                                    d.max.parse::<f32>(),
                                    d.default.parse::<f32>(),
                                ) else {
                                    status.set("请输入有效的数值范围".into());
                                    return;
                                };
                                let p = ParameterSpec {
                                    id: d.id.trim().into(),
                                    name: d.name.trim().into(),
                                    min,
                                    max,
                                    default,
                                    imported: false,
                                };
                                if ctrl.model_revision() != revision
                                    || ui.layer_selected_node.get() != node
                                {
                                    status.set("节点已切换，请重新选择".into());
                                    return;
                                }
                                let cmd = if d.existing {
                                    ParameterShapeEdit::UpsertParameter(p)
                                } else {
                                    ParameterShapeEdit::CreateBoundParameter {
                                        node,
                                        parameter: p,
                                        initial_targets: d.targets,
                                    }
                                };
                                match ctrl.edit_layer_tree(LayerTreeEdit::Parameter(cmd)) {
                                    Ok(_) => {
                                        open.set(false);
                                        status.set("".into());
                                        ui.layer_revision.update(|v| *v = v.wrapping_add(1));
                                    }
                                    Err(e) => status.set(e.into()),
                                }
                            }))
                            .child(secondary("取消", move || open.set(false))),
                    )
            },
        ))
}
