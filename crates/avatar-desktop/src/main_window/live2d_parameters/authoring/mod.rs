//! Parameter authoring UI: model definitions and a selected node's keyform grid.
mod binding;
mod catalog;
mod imported;
mod layout;
use layout::{SectionTone, danger, disclosure, inset, primary, secondary, section, subsection};
mod picker;
use super::*;
use avatar_core::live2d::layer_tree::{
    NodeId,
    parameter_shapes::{ParameterShapeEdit, ParameterSpec},
};
use avatar_pipeline::{LayerTreeEdit, LayerTreeSnapshot};
use nsh_core::element::input;

pub(super) fn panel(c: AppController, ui: WorkbenchSignals) -> impl IntoElement {
    let status = signal(SharedString::from(""));
    let edit = c.clone();
    view()
        .flex()
        .flex_col()
        .gap(px(7.0))
        .child(dynamic(move || {
            let _ = ui.live2d_revision.get();
            let _ = ui.layer_revision.get();
            let snap = edit.layer_tree_snapshot();
            let node = ui.layer_selected_node.get();
            let Some(_) = snap.tree.node(node) else {
                return Vec::<AnyElement>::new();
            };
            let related = preview_parameters(&snap.tree, node);
            let mut controls = view().flex().flex_col().gap(px(4.0));
            for id in &related {
                if let Some(mut spec) = snap.tree.parameter_spec(id) {
                    if spec.imported {
                        spec.name = spec.id.strip_prefix("Param").unwrap_or(&spec.id).to_owned();
                    }
                    controls = controls.child(super::slider::parameter_slider(
                        edit.clone(),
                        ui,
                        spec,
                        snap.tree.related_key_markers(node, id),
                    ));
                }
            }
            if related.is_empty() {
                controls = controls.child(
                    text("当前节点暂无关联参数")
                        .text_xs()
                        .text_color(rgb(L2D_TEXT_MUTED)),
                );
            } else {
                let reset = edit.clone();
                controls = controls.child(secondary("重置关联参数", move || {
                    let snap = reset.layer_tree_snapshot();
                    let ids = preview_parameters(&snap.tree, ui.layer_selected_node.get());
                    if ids.is_empty() {
                        return;
                    }
                    super::enter_manual(&reset, ui);
                    let transaction = reset.begin_parameter_edit();
                    for id in ids {
                        if let Some(p) = snap.tree.parameter_spec(&id) {
                            reset.update_parameter_edit(transaction, &id, p.default);
                        }
                    }
                    ui.live2d_param_rev.update(|v| *v = v.wrapping_add(1));
                }));
            }
            controls = controls.child(imported::panel(&edit, ui, &snap, node));
            vec![
                section("关联参数预览 · 模型共享值", SectionTone::Preview, controls).into_element(),
                section(
                    "自定义参数 · 模型共享",
                    SectionTone::Custom,
                    catalog::panel(edit.clone(), ui, status, node, snap.model_revision),
                )
                .into_element(),
                section(
                    "参数关键形状",
                    SectionTone::Keyforms,
                    binding::panel(&edit, ui, &snap, node, status),
                )
                .into_element(),
            ]
        }))
        .child(when(
            move || !status.get().is_empty(),
            move || {
                text(move || status.get())
                    .text_xs()
                    .text_color(rgb(L2D_TEXT_SECONDARY))
            },
        ))
}
/// Angle controls are always visible in the shared model preview; this does
/// not create bindings or change the selected node's authored key shapes.
fn preview_parameters(
    tree: &avatar_core::live2d::layer_tree::LayerTree2D,
    node: NodeId,
) -> Vec<String> {
    let mut ids: Vec<String> = ["ParamAngleX", "ParamAngleY", "ParamAngleZ"]
        .into_iter()
        .filter(|id| tree.parameter_spec(id).is_some())
        .map(str::to_owned)
        .collect();
    for id in tree.related_parameters(node) {
        if !ids.contains(&id) {
            ids.push(id);
        }
    }
    ids
}
fn submit(
    c: &AppController,
    ui: WorkbenchSignals,
    status: Signal<SharedString>,
    cmd: ParameterShapeEdit,
) {
    match c.edit_layer_tree(LayerTreeEdit::Parameter(cmd)) {
        Ok(_) => {
            status.set("".into());
            ui.layer_revision.update(|r| *r = r.wrapping_add(1));
            ui.live2d_param_rev.update(|r| *r = r.wrapping_add(1));
        }
        Err(e) => status.set(e.into()),
    }
}
fn text_field(initial: String, change: impl Fn(&str) + 'static) -> impl IntoElement {
    input()
        .default_value(initial)
        .flex_1()
        .min_w(px(0.0))
        .h(px(23.0))
        .px(px(4.0))
        .text_xs()
        .bg(rgb(L2D_BG_CONTROL))
        .border(px(1.0))
        .border_color(rgb(L2D_BORDER_SOFT))
        .rounded(px(3.0))
        .on_change(change)
}
fn field(label: &'static str, content: impl IntoElement) -> View {
    view()
        .flex()
        .flex_row()
        .items_center()
        .gap(px(4.0))
        .w_full()
        .child(text(label).w(px(65.0)).text_xs())
        .child(content)
}
fn header(label: &'static str) -> View {
    subsection(label)
}
