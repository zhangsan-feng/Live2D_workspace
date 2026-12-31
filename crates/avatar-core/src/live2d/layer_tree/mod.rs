//! B+-tree-inspired 2D layer hierarchy (`LayerTree2D`):
//! - Internal `Group` nodes act as logical proxy folders that hold shared capabilities
//!   (mesh defaults, 2D/2.5D deformers, skeleton bindings, visibility/opacity).
//! - Bottom `ArtLayer` leaf nodes hold actual renderable parts/meshes and form an
//!   independent ordered `LeafDrawList` for Z-order and dynamic layer flipping.

pub mod animation;
pub mod appearance;
pub mod core;
pub mod external;
pub mod import;
pub mod local_warp;
pub mod warp_keyforms;
pub mod parameter_shapes;
pub mod resolve;
mod skeleton_binding;
mod skeleton_sync;
mod structure;
pub mod topology;
pub mod warp_info;

pub use animation::{AnimationTarget, AnimationTrack, NodeAnimation, NodeAnimationPlayback};
pub use core::{
    DeformerBindingMode, DeformerCapability, GroupCompositeMode, LayerFlipRule, LayerNode,
    LayerNodeKind, LayerTree2D, LeafDrawEntry, MeshCapability, NodeCapabilities, NodeId,
    PhysicsOwnership, SkeletonBindingMode, SkeletonCapability,
};
pub use external::{LayerTreeEdit, apply_layer_tree_edit};
pub use import::import_from_manifest;
pub use resolve::{
    LayerFlipState, ResolvedLayerTree, ResolvedLeaf, resolve_layer_tree, resolve_layer_tree_at,
    resolve_layer_tree_static, sync_tree_skeleton_bindings,
};
