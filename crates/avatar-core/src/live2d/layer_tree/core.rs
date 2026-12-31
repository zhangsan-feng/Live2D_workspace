//! Core B+-tree-inspired 2D layer hierarchy, capability slots, and leaf draw chain.
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};

use super::animation::NodeAnimation;
use crate::live2d::skeleton2d::LayerSkin;

/// Stable node index within [`LayerTree2D::nodes`].
pub type NodeId = usize;

/// How a group node composites its descendant leaves.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum GroupCompositeMode {
    /// Leaves render directly into the global draw chain (supports cross-group interleaving
    /// and Multiply blend modes against outside layers).
    #[default]
    PassThrough,
    /// Group is flagged for isolated opacity fading (descendant leaves stay contiguous).
    Isolated,
}

/// Mesh capability attached to a leaf (or default subdivision hint on a group).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MeshCapability {
    pub cols: usize,
    pub rows: usize,
    pub custom_mesh: bool,
    pub vertex_count: usize,
    /// Stable mesh-local vertex indices selected as authoring control points.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub marked_vertices: Vec<u32>,
    #[serde(default = "default_true")]
    pub enabled: bool,
}

impl Default for MeshCapability {
    fn default() -> Self {
        Self {
            cols: 4,
            rows: 4,
            custom_mesh: false,
            vertex_count: 0,
            marked_vertices: Vec::new(),
            enabled: true,
        }
    }
}

/// How a node's deformer slot combines with ancestor deformers.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum DeformerBindingMode {
    /// Compose atop ancestor deformers (default for 2D/2.5D warp stacking).
    #[default]
    Compose,
    /// Replace ancestor deformer list for this subtree.
    Override,
    /// Disable deformers for this subtree.
    Disabled,
}

/// 2D/2.5D deformer capability bound to a group or leaf node.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DeformerCapability {
    #[serde(default)]
    pub mode: DeformerBindingMode,
    #[serde(default)]
    pub deformer_ids: Vec<String>,
    #[serde(default = "default_true")]
    pub head25d_enabled: bool,
    #[serde(default = "default_one")]
    pub warp_strength: f32,
}

impl Default for DeformerCapability {
    fn default() -> Self {
        Self {
            mode: DeformerBindingMode::Compose,
            deformer_ids: Vec::new(),
            head25d_enabled: true,
            warp_strength: 1.0,
        }
    }
}

/// How a node's skeleton slot interacts with ancestor bindings.
/// Guarantees each leaf evaluates at most ONE effective skeleton skin (no double-skinning).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum SkeletonBindingMode {
    /// Inherit the nearest ancestor's effective skeleton binding.
    #[default]
    Inherit,
    /// Override ancestor binding with this node's bone list / weight paint.
    Override,
    /// Explicitly detach this subtree from skeleton skinning.
    None,
}

/// Controls whether secondary motion on this node/subtree is driven by 2D skeleton physics
/// or legacy deformer/Physics3 channels (purely data-driven, no hardcoded part names).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum PhysicsOwnership {
    /// Follow default rig/manifest ownership rules.
    #[default]
    Auto,
    /// Explicitly let 2D skeleton dynamic bones drive this node/subtree.
    Skeleton,
    /// Explicitly keep legacy deformer/Physics3 secondary sway.
    Deformer,
}

/// Skeleton capability bound to a group or leaf node.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SkeletonCapability {
    #[serde(default)]
    pub mode: SkeletonBindingMode,
    /// Primary bone indices bound to this node (1 bone = rigid, N bones = auto-weighted).
    #[serde(default)]
    pub bones: Vec<usize>,
    /// Optional explicit UV weight paint (leaf-level). When `None` in `Override` mode,
    /// weights are automatically derived from `bones` against the leaf's bounds.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub skin: Option<LayerSkin>,
    /// Explicit secondary-motion ownership for this node/subtree.
    #[serde(default)]
    pub physics_owner: PhysicsOwnership,
}

impl Default for SkeletonCapability {
    fn default() -> Self {
        Self {
            mode: SkeletonBindingMode::Inherit,
            bones: Vec::new(),
            skin: None,
            physics_owner: PhysicsOwnership::Auto,
        }
    }
}

/// Dynamic Z-order / layer-flip rule triggered by a Live2D parameter with hysteresis.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LayerFlipRule {
    pub param: String,
    pub direction: f32,
    pub threshold: f32,
    pub hysteresis: f32,
    pub z_shift: f32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub group_key: Option<String>,
}

/// Unified four-slot capability container attached to any node in [`LayerTree2D`].
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct NodeCapabilities {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mesh: Option<MeshCapability>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub deformer: Option<DeformerCapability>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub skeleton: Option<SkeletonCapability>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub animation: Option<NodeAnimation>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parameter_binding: Option<super::parameter_shapes::ParameterBinding>,
    #[serde(
        default,
        alias = "local_warp",
        skip_serializing_if = "super::local_warp::WarpStack::is_empty"
    )]
    pub local_warps: super::local_warp::WarpStack,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub topology: Option<super::topology::MeshTopology>,
}

/// Discriminates internal proxy folders (`Group`) from bottom renderable leaves (`ArtLayer`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum LayerNodeKind {
    Group {
        #[serde(default)]
        composite: GroupCompositeMode,
    },
    ArtLayer {
        part_id: String,
        bounds: [f32; 4],
        pivot: [f32; 2],
        role_tag: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        clip_by: Option<String>,
        #[serde(default)]
        clip_invert: bool,
        #[serde(default)]
        mask_only: bool,
    },
}

/// Single node inside [`LayerTree2D`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LayerNode {
    pub id: NodeId,
    pub key: String,
    pub name: String,
    pub parent: Option<NodeId>,
    #[serde(default)]
    pub children: Vec<NodeId>,
    #[serde(default = "default_true")]
    pub visible: bool,
    #[serde(default)]
    pub archived: bool,
    #[serde(default = "default_one")]
    pub opacity: f32,
    #[serde(default)]
    pub color: super::appearance::LayerColor,
    #[serde(default)]
    pub capabilities: NodeCapabilities,
    #[serde(default)]
    pub flip_rules: Vec<LayerFlipRule>,
    pub kind: LayerNodeKind,
}

impl LayerNode {
    pub fn is_group(&self) -> bool {
        matches!(self.kind, LayerNodeKind::Group { .. })
    }

    pub fn part_id(&self) -> Option<&str> {
        match &self.kind {
            LayerNodeKind::ArtLayer { part_id, .. } => Some(part_id.as_str()),
            LayerNodeKind::Group { .. } => None,
        }
    }
}

/// Entry in the bottom ordered leaf draw chain (`LeafDrawList`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LeafDrawEntry {
    pub node_id: NodeId,
    pub part_id: String,
    pub base_z: f32,
    #[serde(default)]
    pub manual_z_offset: f32,
}

/// Unified B+-tree-inspired 2D layer hierarchy + independent bottom leaf draw chain.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LayerTree2D {
    pub nodes: Vec<LayerNode>,
    pub root: NodeId,
    /// Bottom ordered leaf chain controlling actual draw order independent of logical groups.
    pub draw_order: Vec<LeafDrawEntry>,
    /// IDs of available authored Warp/BlendShape resources, independent of assignment.
    #[serde(default)]
    pub deformer_catalog: Vec<String>,
    #[serde(default)]
    pub warp_info: std::collections::BTreeMap<String, super::warp_info::WarpInfo>,
    #[serde(default)]
    pub warp_subdivision: std::collections::BTreeMap<String, super::warp_info::WarpSubdivision>,
    #[serde(default)]
    pub parameters: Vec<super::parameter_shapes::ParameterSpec>,
    #[serde(default)]
    pub deformer_parameters: std::collections::BTreeMap<String, Vec<String>>,
    #[serde(default)]
    pub deformer_parameter_keys:
        std::collections::BTreeMap<String, std::collections::BTreeMap<String, Vec<f32>>>,
}

impl Default for LayerTree2D {
    fn default() -> Self {
        Self {
            nodes: Vec::new(),
            root: 0,
            draw_order: Vec::new(),
            deformer_catalog: Vec::new(),
            warp_info: Default::default(),
            warp_subdivision: Default::default(),
            parameters: Vec::new(),
            deformer_parameters: Default::default(),
            deformer_parameter_keys: Default::default(),
        }
    }
}

impl LayerTree2D {
    pub fn new(root_name: impl Into<String>) -> Self {
        let root_node = LayerNode {
            id: 0,
            key: "root".to_owned(),
            name: root_name.into(),
            parent: None,
            children: Vec::new(),
            visible: true,
            archived: false,
            opacity: 1.0,
            color: Default::default(),
            capabilities: NodeCapabilities::default(),
            flip_rules: Vec::new(),
            kind: LayerNodeKind::Group {
                composite: GroupCompositeMode::PassThrough,
            },
        };
        Self {
            nodes: vec![root_node],
            root: 0,
            draw_order: Vec::new(),
            deformer_catalog: Vec::new(),
            warp_info: Default::default(),
            warp_subdivision: Default::default(),
            parameters: Vec::new(),
            deformer_parameters: Default::default(),
            deformer_parameter_keys: Default::default(),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.nodes.is_empty()
    }

    pub fn leaf_count(&self) -> usize {
        self.draw_order.len()
    }

    pub fn group_count(&self) -> usize {
        self.nodes.iter().filter(|n| n.is_group()).count()
    }

    pub fn add_group(&mut self, parent: NodeId, key: String, name: String) -> Option<NodeId> {
        if parent >= self.nodes.len() || !self.nodes[parent].is_group() {
            return None;
        }
        let id = self.nodes.len();
        self.nodes.push(LayerNode {
            id,
            key,
            name,
            parent: Some(parent),
            children: Vec::new(),
            visible: true,
            archived: false,
            opacity: 1.0,
            color: Default::default(),
            capabilities: NodeCapabilities::default(),
            flip_rules: Vec::new(),
            kind: LayerNodeKind::Group {
                composite: GroupCompositeMode::PassThrough,
            },
        });
        self.nodes[parent].children.push(id);
        Some(id)
    }

    #[allow(clippy::too_many_arguments)]
    pub fn add_leaf(
        &mut self,
        parent: NodeId,
        key: String,
        name: String,
        part_id: String,
        bounds: [f32; 4],
        pivot: [f32; 2],
        role_tag: String,
        clip_by: Option<String>,
        clip_invert: bool,
        mask_only: bool,
        visible: bool,
        opacity: f32,
        base_z: f32,
    ) -> Option<NodeId> {
        if parent >= self.nodes.len() || !self.nodes[parent].is_group() {
            return None;
        }
        let id = self.nodes.len();
        self.nodes.push(LayerNode {
            id,
            key,
            name,
            parent: Some(parent),
            children: Vec::new(),
            visible,
            archived: false,
            opacity: opacity.clamp(0.0, 1.0),
            color: Default::default(),
            capabilities: NodeCapabilities::default(),
            flip_rules: Vec::new(),
            kind: LayerNodeKind::ArtLayer {
                part_id: part_id.clone(),
                bounds,
                pivot,
                role_tag,
                clip_by,
                clip_invert,
                mask_only,
            },
        });
        self.nodes[parent].children.push(id);
        self.draw_order.push(LeafDrawEntry {
            node_id: id,
            part_id,
            base_z,
            manual_z_offset: 0.0,
        });
        Some(id)
    }

    pub fn node(&self, id: NodeId) -> Option<&LayerNode> {
        self.nodes.get(id)
    }

    pub fn node_mut(&mut self, id: NodeId) -> Option<&mut LayerNode> {
        self.nodes.get_mut(id)
    }

    pub fn find_by_part(&self, part_id: &str) -> Option<NodeId> {
        self.draw_order
            .iter()
            .find(|e| e.part_id == part_id)
            .map(|e| e.node_id)
    }

    pub fn part_to_node_map(&self) -> HashMap<&str, NodeId> {
        self.draw_order
            .iter()
            .map(|e| (e.part_id.as_str(), e.node_id))
            .collect()
    }

    /// Returns `true` when `ancestor` is an ancestor of (or equal to) `node`.
    pub fn is_ancestor(&self, ancestor: NodeId, mut node: NodeId) -> bool {
        for _ in 0..=self.nodes.len() {
            if node == ancestor {
                return true;
            }
            let Some(p) = self.nodes.get(node).and_then(|n| n.parent) else {
                return false;
            };
            node = p;
        }
        false
    }

    /// Collects ancestors from root down to `node` (inclusive).
    pub fn ancestor_chain(&self, mut node: NodeId) -> Vec<NodeId> {
        let mut chain = Vec::new();
        for _ in 0..=self.nodes.len() {
            if node >= self.nodes.len() {
                break;
            }
            chain.push(node);
            let Some(p) = self.nodes[node].parent else {
                break;
            };
            node = p;
        }
        chain.reverse();
        chain
    }

    /// Collects all leaf node IDs inside `root_node`'s subtree.
    pub fn subtree_leaves(&self, root_node: NodeId) -> Vec<NodeId> {
        let mut out = Vec::new();
        let mut stack = vec![root_node];
        while let Some(id) = stack.pop() {
            let Some(node) = self.nodes.get(id) else {
                continue;
            };
            if node.is_group() {
                for &child in node.children.iter().rev() {
                    stack.push(child);
                }
            } else {
                out.push(id);
            }
        }
        out
    }

    /// Validates tree acyclicity, group/leaf invariants, clip-mask acyclicity, and draw chain integrity.
    pub fn valid(&self) -> bool {
        if self.warp_subdivision.values().any(|v| !v.valid()) {
            return false;
        }
        if self.nodes.is_empty() {
            return self.draw_order.is_empty();
        }
        if self.root >= self.nodes.len() || !self.nodes[self.root].is_group() {
            return false;
        }
        for (idx, n) in self.nodes.iter().enumerate() {
            if n.id != idx
                || !n.opacity.is_finite()
                || !n.color.valid()
                || n.capabilities
                    .animation
                    .as_ref()
                    .is_some_and(|a| !a.valid())
                || !n.capabilities.local_warps.valid()
                || n.capabilities.topology.as_ref().is_some_and(|t| {
                    !t.valid()
                        || n.capabilities
                            .mesh
                            .as_ref()
                            .is_none_or(|m| m.vertex_count != t.source_count)
                })
            {
                return false;
            }
            if !n.is_group() && !n.children.is_empty() {
                return false;
            }
            if let Some(p) = n.parent {
                if p >= self.nodes.len() || p == idx || !self.nodes[p].is_group() {
                    return false;
                }
            }
            // Cycle check along parent pointers.
            let mut cur = n.parent;
            for _ in 0..=self.nodes.len() {
                match cur {
                    None => break,
                    Some(p) if p == idx => return false,
                    Some(p) => cur = self.nodes.get(p).and_then(|x| x.parent),
                }
            }
        }
        // Clip-mask cycle check across leaf nodes.
        let part_map = self.part_to_node_map();
        for entry in &self.draw_order {
            if entry.node_id >= self.nodes.len() || self.nodes[entry.node_id].is_group() {
                return false;
            }
            let mut visited = HashSet::new();
            let mut cur_id = Some(entry.node_id);
            while let Some(nid) = cur_id {
                if !visited.insert(nid) {
                    return false;
                }
                cur_id = match &self.nodes[nid].kind {
                    LayerNodeKind::ArtLayer {
                        clip_by: Some(mask_part),
                        ..
                    } => part_map.get(mask_part.as_str()).copied(),
                    _ => None,
                };
            }
        }
        true
    }
}

fn default_true() -> bool {
    true
}

fn default_one() -> f32 {
    1.0
}
