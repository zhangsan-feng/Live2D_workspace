//! Unified node capability inspector (`网格 / 变形 / 骨骼` + draw-order/visibility)
//! for any selected Group or ArtLayer inside `LayerTree2D`.
use avatar_core::live2d::layer_tree::NodeId;
use avatar_pipeline::LayerTreeSnapshot;
use nsh_core::prelude::*;

use super::super::WorkbenchSignals;
use crate::core::AppController;

pub(super) fn node_inspector(
    controller: &AppController,
    ui: WorkbenchSignals,
    snap: &LayerTreeSnapshot,
    nid: NodeId,
    sp2d_status: Signal<SharedString>,
    feature: super::LayerFeature,
    expanded: Signal<std::collections::BTreeSet<NodeId>>,
) -> View {
    let Some(_) = snap.tree.node(nid) else {
        return view();
    };
    if feature == super::LayerFeature::General {
        return view()
            .flex()
            .flex_col()
            .w_full()
            .gap(px(7.0))
            .child(super::properties::panel(
                controller,
                ui,
                snap,
                nid,
                sp2d_status,
            ))
            .child(super::features::management_controls(
                controller,
                ui,
                snap,
                nid,
                expanded,
                sp2d_status,
            ));
    }
    if feature == super::LayerFeature::Deformer {
        return super::deformer_stack::panel(controller, ui, snap, nid, sp2d_status);
    }
    if feature == super::LayerFeature::SharedDeformer {
        return super::deformer_stack::shared_panel(controller, ui, snap, nid, sp2d_status);
    }
    view()
}
