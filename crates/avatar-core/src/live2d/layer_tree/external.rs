//! External unified edit commands for [`LayerTree2D`] (UI, pipeline, and agent/MCP callers).
use serde::{Deserialize, Serialize};

use super::core::*;
use super::resolve::sync_tree_skeleton_bindings;
use crate::live2d::skeleton2d::SkeletonRig;

fn first_grid_id() -> u32 {
    1
}

/// Typed editing commands targeting any group or leaf node in [`LayerTree2D`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum LayerTreeEdit {
    Parameter(super::parameter_shapes::ParameterShapeEdit),
    SetTopology {
        node: NodeId,
        topology: Option<super::topology::MeshTopology>,
    },
    SetLocalWarp {
        node: NodeId,
        #[serde(default = "first_grid_id")]
        grid: u32,
        warp: Option<super::local_warp::LocalWarp>,
    },
    SetLocalWarpPose {
        node: NodeId,
        grid: u32,
        pose: super::local_warp::WarpEditPose,
    },
    RenameLocalWarp {
        node: NodeId,
        grid: u32,
        name: String,
    },
    SetFlipRules {
        node: NodeId,
        rules: Vec<LayerFlipRule>,
    },
    SetMask {
        node: NodeId,
        clip_by: Option<String>,
        invert: bool,
        mask_only: bool,
    },
    MoveRelative {
        node: NodeId,
        target: NodeId,
        after: bool,
    },
    SetArchived {
        node: NodeId,
        archived: bool,
    },
    DuplicateGroup {
        node: NodeId,
    },
    MoveSibling {
        node: NodeId,
        delta: i32,
    },
    RemoveEmptyGroup {
        node: NodeId,
    },
    ToggleMeshVertex {
        node: NodeId,
        vertex: u32,
    },
    Animate {
        node: NodeId,
        edit: super::animation::NodeAnimationEdit,
    },
    SetVisible {
        node: NodeId,
        visible: bool,
    },
    ToggleVisible {
        node: NodeId,
    },
    SetColor {
        node: NodeId,
        color: super::appearance::LayerColor,
    },
    SetOpacity {
        node: NodeId,
        opacity: f32,
    },
    SetCompositeMode {
        node: NodeId,
        composite: GroupCompositeMode,
    },
    CreateGroup {
        parent: NodeId,
        name: String,
    },
    RenameNode {
        node: NodeId,
        name: String,
    },
    ReparentNode {
        node: NodeId,
        new_parent: NodeId,
    },
    /// Shifts the leaf (or every leaf in a group subtree) forward/backward in the bottom
    /// ordered `LeafDrawList` without mutating logical group membership.
    ShiftDrawOrder {
        node: NodeId,
        delta: f32,
    },
    /// Resets manual draw-order offset on a node (or group subtree) back to authored Z.
    ResetDrawOrder {
        node: NodeId,
    },
    /// Updates mesh capability metadata/enabled state on a node.
    SetMeshCapability {
        node: NodeId,
        cols: usize,
        rows: usize,
        enabled: bool,
    },
    /// Updates 2D/2.5D deformer capability mode and strength on a node.
    SetDeformerCapability {
        node: NodeId,
        mode: DeformerBindingMode,
        head25d_enabled: bool,
        warp_strength: f32,
    },
    SetDeformerStack {
        node: NodeId,
        ids: Vec<String>,
    },
    SetWarpSubdivision {
        id: String,
        value: super::warp_info::WarpSubdivision,
    },
    /// Binds a group or leaf node to 0..N skeleton bones (`Inherit`, `Override`, or `None`).
    BindSkeleton {
        node: NodeId,
        mode: SkeletonBindingMode,
        bones: Vec<usize>,
    },
    /// Configures secondary-motion physics ownership (`Auto`, `Skeleton`, or `Deformer`)
    /// on a group or leaf node without modifying code.
    SetPhysicsOwnership {
        node: NodeId,
        ownership: PhysicsOwnership,
    },
}

/// Applies one [`LayerTreeEdit`] with invariant checks and optional live sync into [`SkeletonRig`].
/// Returns `Ok(true)` when the tree or skeleton changed.
pub fn apply_layer_tree_edit(
    tree: &mut LayerTree2D,
    mut rig: Option<&mut SkeletonRig>,
    edit: LayerTreeEdit,
) -> Result<bool, String> {
    if tree.is_empty() {
        return Err("LayerTree2D is empty".into());
    }
    match edit {
        LayerTreeEdit::SetTopology { node, topology } => {
            let n = tree.node_mut(node).ok_or("Unknown node")?;
            if n.is_group()
                || topology.as_ref().is_some_and(|t| {
                    !t.valid()
                        || n.capabilities
                            .mesh
                            .as_ref()
                            .is_none_or(|m| m.vertex_count != t.source_count)
                })
            {
                return Err("Invalid mesh topology".into());
            }
            if n.capabilities.topology == topology {
                return Ok(false);
            }
            n.capabilities.topology = topology;
            Ok(true)
        }
        LayerTreeEdit::SetLocalWarp { node, grid, warp } => {
            if warp.as_ref().is_some_and(|w| {
                !w.valid() || w.keyforms.as_ref().is_some_and(|k| !k.valid_for_tree(tree))
            }) {
                return Err("Invalid local lattice".into());
            }
            let n = tree.node_mut(node).ok_or("Unknown node")?;
            n.capabilities.local_warps.set(grid, warp)
        }
        LayerTreeEdit::SetLocalWarpPose { node, grid, pose } => {
            if pose.iter().any(|(id, v)| {
                tree.parameter_spec(id)
                    .is_none_or(|p| !(p.min..=p.max).contains(v))
            }) {
                return Err("Invalid grid edit pose".into());
            }
            tree.node_mut(node)
                .ok_or("Unknown node")?
                .capabilities
                .local_warps
                .set_edit_pose(grid, pose)
        }
        LayerTreeEdit::RenameLocalWarp { node, grid, name } => tree
            .node_mut(node)
            .ok_or("Unknown node")?
            .capabilities
            .local_warps
            .rename(grid, name),
        LayerTreeEdit::SetFlipRules { node, rules } => {
            super::structure::set_flip_rules(tree, node, rules)
        }
        LayerTreeEdit::SetMask {
            node,
            clip_by,
            invert,
            mask_only,
        } => super::structure::set_mask(tree, node, clip_by, invert, mask_only),
        LayerTreeEdit::SetArchived { node, archived } => {
            if node == tree.root {
                return Err("Cannot archive root".into());
            }
            let n = tree.node_mut(node).ok_or("Unknown node")?;
            if n.archived == archived {
                return Ok(false);
            }
            n.archived = archived;
            Ok(true)
        }
        LayerTreeEdit::MoveRelative {
            node,
            target,
            after,
        } => {
            let changed = super::structure::move_relative(tree, node, target, after)?;
            if changed && let Some(rig) = rig.as_deref_mut() {
                sync_tree_skeleton_bindings(tree, rig);
            }
            Ok(changed)
        }
        LayerTreeEdit::DuplicateGroup { node } => super::structure::duplicate_group(tree, node),
        LayerTreeEdit::MoveSibling { node, delta } => {
            super::structure::move_sibling(tree, node, delta)
        }
        LayerTreeEdit::RemoveEmptyGroup { node } => {
            super::structure::remove_empty_group(tree, node)
        }
        LayerTreeEdit::Parameter(edit) => super::parameter_shapes::edit(tree, edit),
        LayerTreeEdit::SetWarpSubdivision { id, value } => tree.set_warp_subdivision(id, value),
        LayerTreeEdit::ToggleMeshVertex { node, vertex } => {
            let n = tree.node_mut(node).ok_or("Unknown layer node")?;
            let mesh = n.capabilities.mesh.as_mut().ok_or("Node has no mesh")?;
            if vertex as usize >= mesh.vertex_count {
                return Err("Invalid mesh vertex".into());
            }
            if let Some(i) = mesh.marked_vertices.iter().position(|&v| v == vertex) {
                mesh.marked_vertices.remove(i);
            } else {
                mesh.marked_vertices.push(vertex);
                mesh.marked_vertices.sort_unstable();
            }
            Ok(true)
        }
        LayerTreeEdit::Animate { node, edit } => {
            let n = tree.node_mut(node).ok_or("Unknown layer node")?;
            super::animation::edit_node_animation(n, edit)
        }
        LayerTreeEdit::SetVisible { node, visible } => {
            let n = tree.node_mut(node).ok_or("Unknown layer node")?;
            if n.visible == visible {
                return Ok(false);
            }
            n.visible = visible;
            Ok(true)
        }
        LayerTreeEdit::ToggleVisible { node } => {
            let n = tree.node_mut(node).ok_or("Unknown layer node")?;
            n.visible = !n.visible;
            Ok(true)
        }
        LayerTreeEdit::SetColor { node, color } => {
            if !color.valid() {
                return Err("Invalid node color".into());
            }
            let n = tree.node_mut(node).ok_or("Unknown layer node")?;
            if n.color == color {
                return Ok(false);
            }
            n.color = color;
            Ok(true)
        }
        LayerTreeEdit::SetOpacity { node, opacity } => {
            if !opacity.is_finite() {
                return Err("Opacity must be finite".into());
            }
            let clamped = opacity.clamp(0.0, 1.0);
            let n = tree.node_mut(node).ok_or("Unknown layer node")?;
            if (n.opacity - clamped).abs() < 1e-4 {
                return Ok(false);
            }
            n.opacity = clamped;
            Ok(true)
        }
        LayerTreeEdit::SetCompositeMode { node, composite } => {
            let n = tree.node_mut(node).ok_or("Unknown layer node")?;
            match &mut n.kind {
                LayerNodeKind::Group { composite: cur } => {
                    if *cur == composite {
                        return Ok(false);
                    }
                    *cur = composite;
                    Ok(true)
                }
                LayerNodeKind::ArtLayer { .. } => {
                    Err("Composite mode only applies to Group nodes".into())
                }
            }
        }
        LayerTreeEdit::CreateGroup { parent, name } => {
            let trimmed = name.trim();
            if trimmed.is_empty() {
                return Err("Group name cannot be empty".into());
            }
            let mut serial = tree.nodes.len();
            while tree
                .nodes
                .iter()
                .any(|n| n.key == format!("group:custom_{serial}"))
            {
                serial += 1;
            }
            let key = format!("group:custom_{serial}");
            tree.add_group(parent, key, trimmed.to_owned())
                .ok_or_else(|| "Parent must be a valid Group node".to_owned())?;
            Ok(true)
        }
        LayerTreeEdit::RenameNode { node, name } => {
            let trimmed = name.trim();
            if trimmed.is_empty() {
                return Err("Node name cannot be empty".into());
            }
            let n = tree.node_mut(node).ok_or("Unknown layer node")?;
            if n.name == trimmed {
                return Ok(false);
            }
            n.name = trimmed.to_owned();
            Ok(true)
        }
        LayerTreeEdit::ReparentNode { node, new_parent } => {
            if node == tree.root || node >= tree.nodes.len() || new_parent >= tree.nodes.len() {
                return Err("Invalid reparent target".into());
            }
            if !tree.nodes[new_parent].is_group() {
                return Err("New parent must be a Group node".into());
            }
            if tree.is_ancestor(node, new_parent) {
                return Err("Cannot reparent a node into its own subtree".into());
            }
            if tree.nodes[node].parent == Some(new_parent) {
                return Ok(false);
            }
            if let Some(old_parent) = tree.nodes[node].parent {
                tree.nodes[old_parent].children.retain(|&c| c != node);
            }
            tree.nodes[node].parent = Some(new_parent);
            tree.nodes[new_parent].children.push(node);
            if let Some(rig_ref) = rig.as_deref_mut() {
                sync_tree_skeleton_bindings(tree, rig_ref);
            }
            Ok(true)
        }
        LayerTreeEdit::ShiftDrawOrder { node, delta } => {
            if !delta.is_finite() || delta.abs() < 1e-6 {
                return Ok(false);
            }
            let leaves = tree.subtree_leaves(node);
            if leaves.is_empty() {
                return Ok(false);
            }
            for entry in &mut tree.draw_order {
                if leaves.contains(&entry.node_id) {
                    entry.manual_z_offset = (entry.manual_z_offset + delta).clamp(-5000.0, 5000.0);
                }
            }
            Ok(true)
        }
        LayerTreeEdit::ResetDrawOrder { node } => {
            let leaves = tree.subtree_leaves(node);
            let mut changed = false;
            for entry in &mut tree.draw_order {
                if leaves.contains(&entry.node_id) && entry.manual_z_offset.abs() > 1e-6 {
                    entry.manual_z_offset = 0.0;
                    changed = true;
                }
            }
            Ok(changed)
        }
        LayerTreeEdit::SetMeshCapability {
            node,
            cols,
            rows,
            enabled,
        } => {
            let n = tree.node_mut(node).ok_or("Unknown layer node")?;
            let cols = cols.clamp(1, 32);
            let rows = rows.clamp(1, 32);
            let existed = n.capabilities.mesh.is_some();
            let cur = n
                .capabilities
                .mesh
                .get_or_insert_with(MeshCapability::default);
            if existed && cur.cols == cols && cur.rows == rows && cur.enabled == enabled {
                return Ok(false);
            }
            cur.cols = cols;
            cur.rows = rows;
            cur.enabled = enabled;
            Ok(true)
        }
        LayerTreeEdit::SetDeformerCapability {
            node,
            mode,
            head25d_enabled,
            warp_strength,
        } => {
            if !warp_strength.is_finite() {
                return Err("Warp strength must be finite".into());
            }
            let strength = warp_strength.clamp(0.0, 2.0);
            let n = tree.node_mut(node).ok_or("Unknown layer node")?;
            let existed = n.capabilities.deformer.is_some();
            let cur = n
                .capabilities
                .deformer
                .get_or_insert_with(DeformerCapability::default);
            if existed
                && cur.mode == mode
                && cur.head25d_enabled == head25d_enabled
                && (cur.warp_strength - strength).abs() < 1e-4
            {
                return Ok(false);
            }
            cur.mode = mode;
            cur.head25d_enabled = head25d_enabled;
            cur.warp_strength = strength;
            Ok(true)
        }
        LayerTreeEdit::SetDeformerStack { node, ids } => {
            let mut unique = std::collections::HashSet::new();
            if ids.len() > 128
                || ids
                    .iter()
                    .any(|id| !tree.deformer_catalog.contains(id) || !unique.insert(id))
            {
                return Err("Invalid or duplicate deformer resource".into());
            }
            let n = tree.node_mut(node).ok_or("Unknown layer node")?;
            let cap = n
                .capabilities
                .deformer
                .get_or_insert_with(DeformerCapability::default);
            if cap.deformer_ids == ids {
                return Ok(false);
            }
            cap.deformer_ids = ids;
            Ok(true)
        }
        LayerTreeEdit::BindSkeleton { node, mode, bones } => {
            super::skeleton_binding::bind(tree, rig.as_deref_mut(), node, mode, bones)
        }
        LayerTreeEdit::SetPhysicsOwnership { node, ownership } => {
            super::skeleton_binding::set_physics_owner(tree, rig.as_deref_mut(), node, ownership)
        }
    }
}
