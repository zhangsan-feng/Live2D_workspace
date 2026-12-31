//! Dedicated inspector between the viewport and the 2D outliner.
use super::*;
use crate::main_window::live2d_parameters;

pub(in crate::main_window) fn editor_panel(
    controller: AppController,
    ui: WorkbenchSignals,
) -> impl IntoElement {
    let header_ctrl = controller.clone();
    let edit_ctrl = controller.clone();
    let param_ctrl = controller.clone();
    let undo_ctrl = controller.clone();
    let redo_ctrl = controller.clone();
    let sections_ctrl = controller.clone();
    let save_ctrl = controller;
    let bone_ui = super::skeleton_binding::BindingUi::new();
    let status = signal(SharedString::from(""));
    let animation_ui = animation::AnimationUi::new();

    view()
        .flex()
        .flex_col()
        .flex_none()
        .w(move || px(ui.l2d_dock.layer_editor_width()))
        .min_h(px(0.0))
        .rounded(px(8.0))
        .border(px(1.0))
        .border_color(rgb(L2D_BORDER))
        .bg(rgb(L2D_BG_CONTROL))
        .overflow_hidden()
        .child(
            view()
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .flex_none()
                .h(px(30.0))
                .px(px(8.0))
                .bg(rgb(L2D_BG_CARD))
                .border_b(px(1.0))
                .border_color(rgb(L2D_BORDER_SOFT))
                .child(
                    text("节点编辑")
                        .text_xs()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(rgb(L2D_TEXT_PRIMARY)),
                )
                .child(
                    view()
                        .flex()
                        .flex_row()
                        .gap(px(4.0))
                        .child(tree_view::mini_btn("撤销", move || {
                            super::move_history(&undo_ctrl, ui, false);
                        }))
                        .child(tree_view::mini_btn("重做", move || {
                            super::move_history(&redo_ctrl, ui, true);
                        }))
                        .child(tree_view::mini_btn("保存", move || {
                            let revision = save_ctrl.layer_tree_snapshot().model_revision;
                            status.set(match save_ctrl.save_node_animations(revision) {
                                Ok(_) => match save_ctrl.save_bone_bindings(revision) {
                                    Ok(_) => "已保存节点配置".into(),
                                    Err(e) => e.into(),
                                },
                                Err(e) => e.into(),
                            });
                        })),
                ),
        )
        .child(
            view()
                .flex()
                .flex_row()
                .items_center()
                .gap(px(5.0))
                .px(px(8.0))
                .py(px(5.0))
                .child(
                    text(move || {
                        let _ = ui.live2d_revision.get();
                        let _ = ui.layer_revision.get();
                        let snap = header_ctrl.layer_tree_snapshot();
                        SharedString::from(
                            snap.tree
                                .node(ui.layer_selected_node.get())
                                .map(|n| n.name.clone())
                                .unwrap_or_else(|| "未加载角色".to_owned()),
                        )
                    })
                    .flex_1()
                    .truncate()
                    .text_xs()
                    .font_weight(FontWeight::MEDIUM),
                ),
        )
        .child(
            scroll().flex_1().min_h(px(0.0)).w_full().child(
                view()
                    .flex()
                    .flex_col()
                    .w_full()
                    .p(px(6.0))
                    .gap(px(6.0))
                    .child(when(
                        move || !status.get().is_empty(),
                        move || text(move || status.get()).text_xs(),
                    ))
                    .child(dynamic(move || {
                        let _ = ui.live2d_revision.get();
                        let _ = ui.layer_revision.get();
                        let _ = ui.bone_revision.get();
                        let snap = edit_ctrl.layer_tree_snapshot();
                        let sel = ui.layer_selected_node.get();
                        let Some(node) = snap.tree.node(sel) else {
                            return Vec::new();
                        };
                        let open = ui.layer_open_features.get();
                        features::children(node)
                            .into_iter()
                            .map(|feature| {
                                let expanded = open.contains(&feature);
                                let mut section = view()
                                    .flex()
                                    .flex_col()
                                    .w_full()
                                    .border(px(1.0))
                                    .border_color(rgb(L2D_BORDER_SOFT))
                                    .rounded(px(5.0))
                                    .child(features::section_header(ui, node, feature, expanded));
                                if expanded {
                                    let panel = match feature {
                                        LayerFeature::Parameters => {
                                            live2d_parameters::params_tab(param_ctrl.clone(), ui)
                                                .into_element()
                                        }
                                        LayerFeature::Order => super::order_mask::order_panel(
                                            &edit_ctrl, ui, &snap, sel, status,
                                        )
                                        .into_element(),
                                        LayerFeature::Mask => super::order_mask::mask_panel(
                                            &edit_ctrl, ui, &snap, sel, status,
                                        )
                                        .into_element(),
                                        LayerFeature::Animation => animation::panel(
                                            &edit_ctrl,
                                            ui,
                                            animation_ui,
                                            &snap,
                                            sel,
                                        )
                                        .into_element(),
                                        LayerFeature::Mesh => mesh_points::panel(
                                            &edit_ctrl,
                                            ui,
                                            &snap,
                                            sel,
                                            animation_ui,
                                        )
                                        .into_element(),
                                        LayerFeature::Skeleton => super::skeleton_binding::panel(
                                            &edit_ctrl, ui, &snap, sel, bone_ui, status,
                                        )
                                        .into_element(),
                                        _ => inspector::node_inspector(
                                            &edit_ctrl,
                                            ui,
                                            &snap,
                                            sel,
                                            status,
                                            feature,
                                            ui.layer_expanded_nodes,
                                        )
                                        .into_element(),
                                    };
                                    section = section.child(
                                        view().flex().flex_col().w_full().p(px(6.0)).child(panel),
                                    );
                                }
                                section.into_element()
                            })
                            .collect::<Vec<_>>()
                    }))
                    .child(super::editor_sections::panel(sections_ctrl, ui)),
            ),
        )
}
