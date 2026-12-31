//! Searchable engine and model control-axis picker. Selection always uses a registered ID.
use super::*;
use crate::main_window::live2d_inspector::l2d_pill_button;
use avatar_core::live2d::{
    layer_tree::parameter_shapes::{BindingParameterCatalog, MAX_AXES},
    params::param_def,
};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Source {
    Engine,
    Model,
}

pub(super) fn panel(
    c: &AppController,
    ui: WorkbenchSignals,
    snap: &LayerTreeSnapshot,
    node: NodeId,
    status: Signal<SharedString>,
    axes: &[String],
) -> View {
    let open = signal(false);
    let source = signal(Source::Engine);
    let search = signal(String::new());
    let catalog = snap.tree.binding_parameter_catalog();
    let base = axes.to_vec();
    let revision = snap.model_revision;
    let controller = c.clone();
    view()
        .flex()
        .flex_col()
        .gap(px(4.0))
        .child(disclosure("关联参数", open))
        .child(when(
            move || open.get(),
            move || {
                let catalog = catalog.clone();
                let base = base.clone();
                let controller = controller.clone();
                inset()
                    .child(
                        view().flex().flex_row().gap(px(4.0)).children(
                            [(Source::Engine, "引擎内置"), (Source::Model, "模型参数")]
                                .into_iter()
                                .map(move |(item, label)| {
                                    l2d_pill_button(
                                        move || label.into(),
                                        move || source.get() == item,
                                        move || source.set(item),
                                    )
                                    .flex_1()
                                    .min_w(px(0.0))
                                }),
                        ),
                    )
                    .child(
                        input()
                            .placeholder("搜索参数名称")
                            .h(px(26.0))
                            .px(px(6.0))
                            .rounded(px(4.0))
                            .bg(rgb(L2D_BG_CONTROL))
                            .border(px(1.0))
                            .border_color(rgb(L2D_BORDER))
                            .text_xs()
                            .on_change(move |s: &str| search.set(s.to_owned())),
                    )
                    .child(
                        scroll().h(px(188.0)).w_full().child(
                            view()
                                .flex()
                                .flex_col()
                                .gap(px(2.0))
                                .child(dynamic(move || {
                                    let groups = matching_groups(
                                        &catalog,
                                        source.get(),
                                        &base,
                                        &search.get(),
                                    );
                                    if groups.is_empty() {
                                        return vec![
                                            text("没有可关联的参数")
                                                .text_xs()
                                                .text_color(rgb(L2D_TEXT_MUTED))
                                                .into_element(),
                                        ];
                                    }
                                    let mut rows = Vec::new();
                                    for (group, specs) in groups {
                                        rows.push(header(group).into_element());
                                        for spec in specs {
                                            let ctrl = controller.clone();
                                            let id = spec.id.clone();
                                            let name = spec.name.clone();
                                            let short_id = id.strip_prefix("Param").unwrap_or(&id);
                                            let label = format!("{name} · {short_id}");
                                            rows.push(
                                                view()
                                                    .w_full()
                                                    .px(px(5.0))
                                                    .py(px(4.0))
                                                    .rounded(px(3.0))
                                                    .cursor_pointer()
                                                    .hover(|s| s.bg(rgb(L2D_BG_HOVER)))
                                                    .on_press(move || {
                                                        bind(
                                                            &ctrl, ui, status, revision, node, &id,
                                                        );
                                                    })
                                                    .child(text(label).text_xs().truncate())
                                                    .into_element(),
                                            );
                                        }
                                    }
                                    rows
                                })),
                        ),
                    )
            },
        ))
}

fn matching_groups<'a>(
    catalog: &'a BindingParameterCatalog,
    source: Source,
    bound: &[String],
    search: &str,
) -> Vec<(&'static str, Vec<&'a ParameterSpec>)> {
    let query = search.trim().to_lowercase();
    let specs = match source {
        Source::Engine => &catalog.engine,
        Source::Model => &catalog.model,
    };
    let mut groups: Vec<(&'static str, Vec<&ParameterSpec>)> = Vec::new();
    for spec in specs {
        if bound.contains(&spec.id) {
            continue;
        }
        let group = match source {
            Source::Engine => match param_def(&spec.id).map(|def| def.group) {
                Some("head") => "头部",
                Some("eye" | "eyes") => "眼睛",
                Some("brows") => "眉毛",
                Some("mouth") => "嘴部",
                Some("body") => "身体与手部",
                _ => "其他",
            },
            Source::Model if spec.imported => "模型导入参数",
            Source::Model => "模型自定义参数",
        };
        if !spec.name.to_lowercase().contains(&query)
            && !spec.id.to_lowercase().contains(&query)
            && !group.contains(&query)
        {
            continue;
        }
        if let Some((_, entries)) = groups.iter_mut().find(|(label, _)| *label == group) {
            entries.push(spec);
        } else {
            groups.push((group, vec![spec]));
        }
    }
    groups
}

fn bind(
    c: &AppController,
    ui: WorkbenchSignals,
    status: Signal<SharedString>,
    revision: u64,
    node: NodeId,
    id: &str,
) {
    let snap = c.layer_tree_snapshot();
    if snap.model_revision != revision || ui.layer_selected_node.get() != node {
        status.set("节点已切换，请重新选择".into());
        return;
    }
    let Some(n) = snap.tree.node(node) else {
        return;
    };
    let mut axes = n
        .capabilities
        .parameter_binding
        .as_ref()
        .map(|binding| binding.axes.clone())
        .unwrap_or_default();
    if axes.iter().any(|axis| axis == id) {
        return;
    }
    if axes.len() >= MAX_AXES || snap.tree.parameter_spec(id).is_none() {
        status.set("无法关联：已达到八轴上限或参数不可用".into());
        return;
    }
    axes.push(id.to_owned());
    submit(c, ui, status, ParameterShapeEdit::SetAxes { node, axes });
}
