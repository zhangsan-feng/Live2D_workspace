//! Top-down capability resolution for [`LayerTree2D`] into flat per-leaf runtime state
//! and deterministic bottom-leaf draw order (with hysteresis for dynamic layer flips).
use std::collections::HashMap;

use super::{animation::NodeAnimationSample, core::*};
use crate::live2d::{
    params::Live2DParams,
    skeleton2d::{LayerSkin, SkeletonRig, auto_skin_for_bones},
};

/// Hysteresis state for dynamic [`LayerFlipRule`] evaluations across frames.
#[derive(Debug, Default, Clone)]
pub struct LayerFlipState {
    active: HashMap<String, bool>,
}

impl LayerFlipState {
    pub fn reset(&mut self) {
        self.active.clear();
    }

    fn eval(&mut self, rule_key: &str, rule: &LayerFlipRule, params: &Live2DParams) -> bool {
        let val = params.get(&rule.param);
        let dist = val * rule.direction - rule.threshold;
        let next = match self.active.get(rule_key).copied() {
            Some(true) => dist >= -rule.hysteresis,
            Some(false) => dist > rule.hysteresis,
            None => dist >= 0.0,
        };
        self.active.insert(rule_key.to_owned(), next);
        next
    }
}

/// Final resolved capabilities for a single leaf `ArtLayer` after top-down inheritance.
#[derive(Debug, Clone)]
pub struct ResolvedLeaf {
    pub node_id: NodeId,
    pub part_id: String,
    pub visible: bool,
    pub opacity_scale: f32,
    pub color: super::appearance::LayerColor,
    pub deformer_ids: Vec<String>,
    pub head25d_enabled: bool,
    pub warp_strength: f32,
    pub skeleton_source: Option<NodeId>,
    pub skeleton_bones: Vec<usize>,
    pub skeleton_skin: Option<LayerSkin>,
    pub skeleton_detached: bool,
    pub physics_owner: PhysicsOwnership,
    pub clip_by: Option<String>,
    pub clip_invert: bool,
    pub mask_only: bool,
    pub isolated_groups: Vec<(NodeId, f32)>,
    pub effective_z: f32,
    pub animation: NodeAnimationSample,
    /// A leaf explicitly selected by a visibility/frame track may override authored hidden state.
    pub animation_show: bool,
    pub animation_visibility_controlled: bool,
    pub archived: bool,
}

/// Complete resolved snapshot for one frame or editor inspection.
#[derive(Debug, Clone, Default)]
pub struct ResolvedLayerTree {
    pub leaves: Vec<ResolvedLeaf>,
    pub by_part: HashMap<String, usize>,
    /// Indices into `leaves` sorted back-to-front by deterministic `effective_z`.
    pub draw_indices: Vec<usize>,
}

impl ResolvedLayerTree {
    pub fn for_part(&self, part_id: &str) -> Option<&ResolvedLeaf> {
        self.by_part.get(part_id).and_then(|&i| self.leaves.get(i))
    }
}

/// Resolves the tree statically (without dynamic parameter flip rules) for editor & sync passes.
pub fn resolve_layer_tree_static(tree: &LayerTree2D) -> ResolvedLayerTree {
    let mut state = LayerFlipState::default();
    resolve_layer_tree(tree, None, &mut state)
}

/// Resolves every leaf's effective visibility, opacity, deformer stack, single effective
/// skeleton binding, and deterministic bottom-leaf draw order.
pub fn resolve_layer_tree(
    tree: &LayerTree2D,
    params: Option<&Live2DParams>,
    flip_state: &mut LayerFlipState,
) -> ResolvedLayerTree {
    resolve_layer_tree_at(tree, params, flip_state, None)
}

pub fn resolve_layer_tree_at(
    tree: &LayerTree2D,
    params: Option<&Live2DParams>,
    flip_state: &mut LayerFlipState,
    time: Option<f32>,
) -> ResolvedLayerTree {
    let samples =
        (time.is_some() || params.is_some()).then(|| tree.sample_node_shapes(time, params));
    let mut leaves = Vec::with_capacity(tree.draw_order.len());
    let mut by_part = HashMap::with_capacity(tree.draw_order.len());

    let local_warps: HashMap<_, _> = tree
        .nodes
        .iter()
        .filter_map(|node| {
            if node.capabilities.local_warps.is_empty() {
                return None;
            }
            let bounds = tree.node_bounds(node.id)?;
            let grids: Vec<_> = node
                .capabilities
                .local_warps
                .0
                .iter()
                .filter(|g| g.warp.enabled)
                .map(|g| super::animation::LocalWarpSample {
                    node: node.id,
                    grid: g.id,
                    bounds,
                    warp: g.warp.evaluated(tree, params),
                    strength: 1.0,
                })
                .collect();
            Some((node.id, grids))
        })
        .collect();
    for entry in &tree.draw_order {
        let Some(leaf) = tree.node(entry.node_id) else {
            continue;
        };
        let chain = tree.ancestor_chain(entry.node_id);

        let mut visible = true;
        let mut opacity_scale = 1.0f32;
        let mut color = super::appearance::LayerColor::default();
        let mut deformer_ids: Vec<String> = Vec::new();
        let mut head25d_enabled = true;
        let mut warp_strength = 1.0f32;
        let binding = tree.skeleton_binding_on_chain(&chain);
        let skeleton_source = binding.map(|(id, _)| id);
        let skeleton_detached =
            binding.is_some_and(|(_, cap)| cap.mode == SkeletonBindingMode::None);
        let skeleton_bones = binding
            .filter(|(_, cap)| cap.mode == SkeletonBindingMode::Override)
            .map_or_else(Vec::new, |(_, cap)| cap.bones.clone());
        let skeleton_skin = binding
            .filter(|(_, cap)| cap.mode == SkeletonBindingMode::Override)
            .and_then(|(_, cap)| cap.skin.clone());
        let physics_owner = tree
            .physics_owner_on_chain(&chain)
            .map_or(PhysicsOwnership::Auto, |(_, owner)| owner);
        let mut flip_shift = 0.0f32;
        let mut animation = NodeAnimationSample::default();
        let mut animation_show = false;
        let mut archived = false;
        let mut isolated_groups = Vec::new();
        let mut animation_visibility_controlled = false;

        for (depth, &nid) in chain.iter().enumerate() {
            let Some(node) = tree.node(nid) else {
                continue;
            };
            color.compose(node.color);
            let sample = samples.as_ref().and_then(|s| s.get(nid));
            let isolated = matches!(
                node.kind,
                LayerNodeKind::Group {
                    composite: GroupCompositeMode::Isolated
                }
            );
            if isolated {
                isolated_groups.push((
                    nid,
                    (node.opacity * sample.map_or(1.0, |s| s.opacity)).clamp(0.0, 1.0),
                ));
            }
            let selected_frame = if depth > 0 {
                let parent = chain[depth - 1];
                samples
                    .as_ref()
                    .and_then(|s| s.get(parent))
                    .and_then(|p| p.frame)
                    .map(|i| {
                        tree.nodes[parent]
                            .children
                            .get(i.min(tree.nodes[parent].children.len().saturating_sub(1)))
                            .copied()
                            == Some(nid)
                    })
            } else {
                None
            };
            animation_visibility_controlled |=
                selected_frame.is_some() || sample.and_then(|s| s.visible).is_some();
            let node_visible = sample
                .and_then(|s| s.visible)
                .unwrap_or_else(|| selected_frame.unwrap_or(node.visible));
            archived |= node.archived;
            visible &= !node.archived && node_visible && selected_frame.unwrap_or(true);
            animation_visibility_controlled |= node.archived;
            if !node.is_group() {
                animation_show = node_visible
                    && (selected_frame == Some(true)
                        || sample.and_then(|s| s.visible) == Some(true));
            }
            if let Some(s) = sample {
                animation.affine = animation.affine.compose(s.affine);
                if !isolated {
                    animation.opacity *= s.opacity;
                }
                animation.z += s.z;
                animation.warp *= s.warp;
                for i in 0..2 {
                    animation.bend[i] += s.bend[i];
                }
                for (i, v) in &s.vertex_offsets {
                    let d = animation.vertex_offsets.entry(*i).or_default();
                    d[0] += v[0];
                    d[1] += v[1];
                }
                for (i, v) in &s.bind_offsets {
                    let d = animation.bind_offsets.entry(*i).or_default();
                    d[0] += v[0];
                    d[1] += v[1];
                }
            }
            // Leaf's authored opacity is already stored on manifest; only ancestor groups
            // and explicit user leaf opacity overrides scale runtime opacity cleanly.
            if !isolated {
                opacity_scale *= node.opacity.clamp(0.0, 1.0);
            }

            if let Some(def) = &node.capabilities.deformer {
                match def.mode {
                    DeformerBindingMode::Compose => {
                        for id in &def.deformer_ids {
                            if !deformer_ids.contains(id) {
                                deformer_ids.push(id.clone());
                            }
                        }
                        head25d_enabled &= def.head25d_enabled;
                        warp_strength *= def.warp_strength.clamp(0.0, 2.0);
                    }
                    DeformerBindingMode::Override => {
                        deformer_ids = def.deformer_ids.clone();
                        head25d_enabled = def.head25d_enabled;
                        warp_strength = def.warp_strength.clamp(0.0, 2.0);
                    }
                    DeformerBindingMode::Disabled => {
                        deformer_ids.clear();
                        head25d_enabled = false;
                        warp_strength = 0.0;
                    }
                }
            }

            if let Some(def) = &node.capabilities.deformer {
                if def.mode != DeformerBindingMode::Compose {
                    animation.local_warps.clear();
                }
            }
            if head25d_enabled && let Some(warp) = local_warps.get(&nid) {
                animation.local_warps.extend(warp.iter().cloned());
            }

            if let Some(p) = params {
                for (ri, rule) in node.flip_rules.iter().enumerate() {
                    let key = rule
                        .group_key
                        .clone()
                        .unwrap_or_else(|| format!("n{nid}_r{ri}"));
                    if flip_state.eval(&key, rule, p) {
                        flip_shift += rule.z_shift;
                    }
                }
            }
        }

        let (clip_by, clip_invert, mask_only) = match &leaf.kind {
            LayerNodeKind::ArtLayer {
                clip_by,
                clip_invert,
                mask_only,
                ..
            } => (clip_by.clone(), *clip_invert, *mask_only),
            LayerNodeKind::Group { .. } => (None, false, false),
        };

        for local in &mut animation.local_warps {
            local.strength = warp_strength;
            for point in &mut local.warp.offsets {
                for axis in point {
                    *axis *= warp_strength;
                }
            }
        }
        let idx = leaves.len();
        by_part.insert(entry.part_id.clone(), idx);
        leaves.push(ResolvedLeaf {
            node_id: entry.node_id,
            part_id: entry.part_id.clone(),
            visible,
            opacity_scale: opacity_scale * animation.opacity,
            color,
            deformer_ids,
            head25d_enabled,
            warp_strength: (warp_strength * animation.warp).clamp(0.0, 2.0),
            skeleton_source,
            skeleton_bones,
            skeleton_skin,
            skeleton_detached,
            physics_owner,
            clip_by,
            clip_invert,
            mask_only,
            isolated_groups,
            effective_z: entry.base_z + entry.manual_z_offset + flip_shift + animation.z,
            animation,
            animation_show,
            animation_visibility_controlled,
            archived,
        });
    }

    let mut draw_indices: Vec<usize> = (0..leaves.len()).collect();
    draw_indices.sort_by(|&a, &b| {
        leaves[a]
            .effective_z
            .total_cmp(&leaves[b].effective_z)
            .then_with(|| leaves[a].node_id.cmp(&leaves[b].node_id))
    });

    ResolvedLayerTree {
        leaves,
        by_part,
        draw_indices,
    }
}

/// Synchronizes effective skeleton bindings resolved from [`LayerTree2D`] back into
/// [`SkeletonRig::layers`] so the 2D LBS skinning pipeline automatically honors group-level
/// skeleton assignments and explicit detachments with zero double-skinning.
pub fn sync_tree_skeleton_bindings(tree: &LayerTree2D, rig: &mut SkeletonRig) {
    if tree.is_empty() || rig.bones.is_empty() {
        return;
    }
    let resolved = resolve_layer_tree_static(tree);
    let bone_count = rig.bones.len();

    let mut skel_phys_layers: Vec<String> = Vec::new();
    for leaf in &resolved.leaves {
        if leaf.physics_owner == PhysicsOwnership::Skeleton {
            skel_phys_layers.push(leaf.part_id.clone());
        }
        if leaf.skeleton_detached {
            rig.layers.remove(&leaf.part_id);
            continue;
        }
        let Some(node) = tree.node(leaf.node_id) else {
            continue;
        };
        let bounds = match &node.kind {
            LayerNodeKind::ArtLayer { bounds, .. } => *bounds,
            LayerNodeKind::Group { .. } => continue,
        };
        if let Some(skin) = &leaf.skeleton_skin {
            if skin.valid(bone_count) {
                rig.layers.insert(leaf.part_id.clone(), skin.clone());
            }
            continue;
        }
        let valid_bones: Vec<usize> = leaf
            .skeleton_bones
            .iter()
            .copied()
            .filter(|&b| b < bone_count)
            .collect();
        if valid_bones.is_empty() {
            rig.layers.remove(&leaf.part_id);
            continue;
        }
        let skin = if valid_bones.len() == 1 {
            LayerSkin::rigid(valid_bones[0])
        } else {
            auto_skin_for_bones(rig, bounds, &valid_bones)
        };
        rig.layers.insert(leaf.part_id.clone(), skin);
    }
    rig.skeleton_physics_layers = skel_phys_layers;
}
