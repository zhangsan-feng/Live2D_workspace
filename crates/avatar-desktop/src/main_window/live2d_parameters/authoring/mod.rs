//! Parameter authoring UI: model definitions and a selected node's keyform grid.
mod binding;
mod catalog;
mod imported;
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
        .gap(px(4.0))
        .child(dynamic(move || {
            let _ = ui.live2d_revision.get();
            let _ = ui.layer_revision.get();
            let snap = edit.layer_tree_snapshot();
            let node = ui.layer_selected_node.get();
            let Some(_) = snap.tree.node(node) else {
                return Vec::<AnyElement>::new();
            };
            let related = snap.tree.related_parameters(node);
            let mut controls = view().flex().flex_col().gap(px(3.0)).child(
                text("关联参数预览（模型共享值）")
                    .text_xs()
                    .font_weight(FontWeight::SEMIBOLD),
            );
            for id in &related {
                if let Some(mut spec) = snap.tree.parameter_spec(id) {
                    if spec.imported {
                        spec.name = spec.id.strip_prefix("Param").unwrap_or(&spec.id).to_owned();
                    }
                    controls = controls.child(super::slider::parameter_slider(
                        edit.clone(),
                        ui,
                        spec,
                        snap.tree.related_key_values(node, id),
                    ));
                }
            }
            controls = controls.child(imported::panel(&edit, ui, &snap, node));
            controls = controls.child(catalog::panel(
                edit.clone(),
                ui,
                status,
                node,
                snap.model_revision,
            ));
            controls = controls.child(binding::panel(&edit, ui, &snap, node, status));
            vec![controls.into_element()]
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
    view()
        .w_full()
        .px(px(4.0))
        .py(px(3.0))
        .bg(rgb(L2D_BG_TAB_TRACK))
        .child(text(label).text_xs().font_weight(FontWeight::SEMIBOLD))
}
