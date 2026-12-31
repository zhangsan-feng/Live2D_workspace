//! Node-local binding commands and ancestor resolution, shared by all clients.
use super::{
    LayerTree2D, NodeId, PhysicsOwnership, SkeletonBindingMode, SkeletonCapability,
    sync_tree_skeleton_bindings,
};
use crate::live2d::skeleton2d::SkeletonRig;
use std::collections::BTreeSet;

impl LayerTree2D {
    /// Resolve any group or artwork node directly, without sampling its children.
    pub fn effective_skeleton_binding(
        &self,
        node: NodeId,
    ) -> Option<(NodeId, &SkeletonCapability)> {
        self.skeleton_binding_on_chain(&self.ancestor_chain(node))
    }

    pub(super) fn skeleton_binding_on_chain(
        &self,
        chain: &[NodeId],
    ) -> Option<(NodeId, &SkeletonCapability)> {
        chain.iter().rev().copied().find_map(|id| {
            let cap = self.node(id)?.capabilities.skeleton.as_ref()?;
            (cap.mode != SkeletonBindingMode::Inherit).then_some((id, cap))
        })
    }

    /// Number of leaves that follow this node instead of a nearer explicit override/detach.
    pub fn skeleton_inheriting_leaves(&self, node: NodeId) -> usize {
        self.subtree_leaves(node)
            .into_iter()
            .filter(|&leaf| {
                self.effective_skeleton_binding(leaf)
                    .is_none_or(|(source, _)| self.is_ancestor(source, node))
            })
            .count()
    }

    pub fn effective_physics_owner(&self, node: NodeId) -> Option<(NodeId, PhysicsOwnership)> {
        self.physics_owner_on_chain(&self.ancestor_chain(node))
    }

    pub(super) fn physics_owner_on_chain(
        &self,
        chain: &[NodeId],
    ) -> Option<(NodeId, PhysicsOwnership)> {
        chain.iter().rev().copied().find_map(|id| {
            let owner = self.node(id)?.capabilities.skeleton.as_ref()?.physics_owner;
            (owner != PhysicsOwnership::Auto).then_some((id, owner))
        })
    }
}

pub(super) fn bind(
    tree: &mut LayerTree2D,
    rig: Option<&mut SkeletonRig>,
    node: NodeId,
    mode: SkeletonBindingMode,
    bones: Vec<usize>,
) -> Result<bool, String> {
    let limit = rig.as_ref().map_or(usize::MAX, |r| r.bones.len());
    if mode == SkeletonBindingMode::Override && bones.iter().any(|&bone| bone >= limit) {
        return Err("Unknown bone".into());
    }
    let mut seen = BTreeSet::new();
    let bones: Vec<_> = if mode == SkeletonBindingMode::Override {
        bones
            .into_iter()
            .filter(|bone| seen.insert(*bone))
            .collect()
    } else {
        Vec::new()
    };
    let target = tree.node_mut(node).ok_or("Unknown layer node")?;
    let previous = target.capabilities.skeleton.clone().unwrap_or_default();
    // A no-op must not discard authored weights or generate an undo entry.
    if previous.mode == mode
        && previous.bones.iter().copied().collect::<BTreeSet<_>>()
            == bones.iter().copied().collect()
    {
        return Ok(false);
    }
    target.capabilities.skeleton = Some(SkeletonCapability {
        mode,
        bones,
        skin: None,
        physics_owner: previous.physics_owner,
    });
    // Independent child bindings and their weights remain intact. Only inheriting leaves resolve differently.
    if let Some(rig) = rig {
        sync_tree_skeleton_bindings(tree, rig);
    }
    Ok(true)
}

pub(super) fn set_physics_owner(
    tree: &mut LayerTree2D,
    rig: Option<&mut SkeletonRig>,
    node: NodeId,
    owner: PhysicsOwnership,
) -> Result<bool, String> {
    let target = tree.node_mut(node).ok_or("Unknown layer node")?;
    if target
        .capabilities
        .skeleton
        .as_ref()
        .map_or(PhysicsOwnership::Auto, |cap| cap.physics_owner)
        == owner
    {
        return Ok(false);
    }
    target
        .capabilities
        .skeleton
        .get_or_insert_with(Default::default)
        .physics_owner = owner;
    if let Some(rig) = rig {
        sync_tree_skeleton_bindings(tree, rig);
    }
    Ok(true)
}
