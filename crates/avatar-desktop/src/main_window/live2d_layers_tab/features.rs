//! Selected-node capability menu and hierarchy management actions.
use super::*;
use avatar_core::live2d::layer_tree::LayerNode;
use avatar_pipeline::{LayerTreeEdit, LayerTreeSnapshot};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum LayerFeature {
    #[default]
    General,
    Mesh,
    Skeleton,
    Deformer,
    SharedDeformer,
    Animation,
    Parameters,
    Order,
    Mask,
}
impl LayerFeature {
    pub fn label(self) -> &'static str {
        match self {
            Self::General => "图层属性",
            Self::Mesh => "网格 / 顶点",
            Self::Skeleton => "骨骼绑定",
            Self::Deformer => "网格变形",
            Self::SharedDeformer => "共享变形器",
            Self::Animation => "动作帧",
            Self::Parameters => "参数 / 关键形状",
            Self::Order => "图层顺序",
            Self::Mask => "裁剪遮罩",
        }
    }
}
pub(super) fn children(node: &LayerNode) -> Vec<LayerFeature> {
    use LayerFeature::*;
    let mut out = vec![
        General,
        Parameters,
        Order,
        Deformer,
        SharedDeformer,
        Skeleton,
        Animation,
    ];
    if !node.is_group() {
        out.extend([Mesh, Mask]);
    }
    out
}

pub(super) fn enabled(node: &LayerNode, feature: LayerFeature) -> bool {
    use LayerFeature::*;
    match feature {
        General | Order => true,
        Mask => matches!(
            &node.kind,
            avatar_core::live2d::layer_tree::LayerNodeKind::ArtLayer {
                clip_by: Some(_),
                ..
            } | avatar_core::live2d::layer_tree::LayerNodeKind::ArtLayer {
                mask_only: true,
                ..
            }
        ),
        Parameters => node.capabilities.parameter_binding.is_some(),
        Mesh => node.capabilities.mesh.as_ref().is_some_and(|m| m.enabled),
        Skeleton => node.capabilities.skeleton.is_some(),
        Deformer => node
            .capabilities
            .local_warps
            .0
            .iter()
            .any(|g| g.warp.enabled),
        SharedDeformer => node.capabilities.deformer.as_ref().is_some_and(|d| {
            !d.deformer_ids.is_empty()
                && d.mode != avatar_core::live2d::layer_tree::DeformerBindingMode::Disabled
        }),
        Animation => node.capabilities.animation.is_some(),
    }
}

/// A disclosure row for each supported capability; its state is independent of other rows.
pub(super) fn section_header(
    ui: WorkbenchSignals,
    node: &LayerNode,
    feature: LayerFeature,
    open: bool,
) -> View {
    let configured = enabled(node, feature);
    view()
        .flex()
        .flex_row()
        .items_center()
        .w_full()
        .gap(px(6.0))
        .px(px(7.0))
        .py(px(6.0))
        .rounded(px(4.0))
        .bg(rgb(if open { L2D_BG_HOVER } else { L2D_BG_CARD }))
        .cursor_pointer()
        .hover(|v| v.bg(rgb(L2D_BG_HOVER)))
        .on_press(move || {
            ui.layer_open_features.update(|features| {
                if !features.remove(&feature) {
                    features.insert(feature);
                }
            });
            if !open && feature == LayerFeature::Animation {
                ui.timeline_source
                    .set(crate::main_window::live2d_timeline::Source::Nodes);
            }
        })
        .child(
            text(if open { "▾" } else { "▸" })
                .text_xs()
                .text_color(rgb(L2D_TEXT_MUTED)),
        )
        .child(
            text(feature.label())
                .text_xs()
                .font_weight(FontWeight::MEDIUM)
                .flex_1(),
        )
        .child(
            text(if configured { "●" } else { "○" })
                .text_xs()
                .text_color(rgb(if configured {
                    L2D_ACCENT_TEXT
                } else {
                    L2D_TEXT_MUTED
                })),
        )
}

pub(super) fn management_controls(
    c: &AppController,
    ui: WorkbenchSignals,
    snap: &LayerTreeSnapshot,
    node: NodeId,
    expanded: Signal<BTreeSet<NodeId>>,
    status: Signal<SharedString>,
) -> View {
    let n = &snap.tree.nodes[node];
    let mut result = view().flex().flex_col().gap(px(3.0));
    if n.parent.is_some() {
        let ctrl = c.clone();
        let archived = n.archived;
        let parent = n.parent.unwrap();
        result = result.child(tree_view::mini_btn(
            if archived {
                "恢复节点"
            } else {
                "移除节点"
            },
            move || match ctrl.edit_layer_tree(LayerTreeEdit::SetArchived {
                node,
                archived: !archived,
            }) {
                Ok(_) => {
                    if !archived {
                        ui.layer_selected_node.set(parent);
                        ui.layer_open_features
                            .set(BTreeSet::from([LayerFeature::General]));
                    }
                    ui.layer_revision.update(|r| *r = r.wrapping_add(1));
                }
                Err(e) => status.set(e.into()),
            },
        ));
        if n.is_group() {
            let ctrl = c.clone();
            result = result.child(tree_view::mini_btn("复制组设置", move || {
                match ctrl.edit_layer_tree(LayerTreeEdit::DuplicateGroup { node }) {
                    Ok(_) => {
                        expanded.update(|set| {
                            set.insert(parent);
                        });
                        ui.layer_revision.update(|r| *r = r.wrapping_add(1));
                    }
                    Err(e) => status.set(e.into()),
                }
            }));
        }
    }
    if n.is_group()
        && n.children.is_empty()
        && let Some(parent) = n.parent
    {
        let ctrl = c.clone();
        result = result.child(tree_view::mini_btn("删除空分组", move || {
            match ctrl.edit_layer_tree(LayerTreeEdit::RemoveEmptyGroup { node }) {
                Ok(_) => {
                    ui.layer_selected_node
                        .set(if parent > node { parent - 1 } else { parent });
                    expanded.set(BTreeSet::from([0]));
                    ui.layer_multi_selected.set(BTreeSet::new());
                    ui.layer_open_features
                        .set(BTreeSet::from([LayerFeature::General]));
                    ui.layer_revision.update(|r| *r = r.wrapping_add(1));
                }
                Err(e) => status.set(e.into()),
            }
        }));
    }
    if n.is_group() {
        let ctrl = c.clone();
        result = result.child(tree_view::mini_btn("＋ 子组", move || {
            match ctrl.edit_layer_tree(LayerTreeEdit::CreateGroup {
                parent: node,
                name: "新建组".into(),
            }) {
                Ok(_) => {
                    expanded.update(|s| {
                        s.insert(node);
                    });
                    ui.layer_revision.update(|r| *r = r.wrapping_add(1));
                }
                Err(e) => status.set(e.into()),
            }
        }));
    }
    result
}
