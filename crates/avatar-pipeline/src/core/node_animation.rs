//! Shared model-clock controls and portable node-animation project persistence.
use super::AppController;
use crate::PipelineTopic;
use avatar_core::live2d::layer_tree::{LayerTree2D, NodeAnimationPlayback, NodeCapabilities};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeSet, HashMap, HashSet},
    path::{Path, PathBuf},
};

#[derive(Serialize, Deserialize)]
struct AnimationDocument {
    version: u32,
    tree: LayerTree2D,
    #[serde(default)]
    bone_names: Vec<String>,
    #[serde(default)]
    authored_skin_nodes: BTreeSet<String>,
}
fn project_path(source: &Path) -> Option<PathBuf> {
    source.parent().map(|p| p.join("node_animations.json"))
}

/// Restore animation and logical group structure against fresh manifest geometry.
/// Restore node properties and explicit binding modes; weights remain in the bone sidecar.
pub(super) fn load(
    source: &Path,
    fresh: LayerTree2D,
    rig: &avatar_core::live2d::skeleton2d::SkeletonRig,
) -> LayerTree2D {
    let Some(path) = project_path(source) else {
        return fresh;
    };
    let Ok(bytes) = std::fs::read(&path) else {
        return fresh;
    };
    let Ok(doc) = serde_json::from_slice::<AnimationDocument>(&bytes) else {
        log::warn!("Invalid node animation file {}", path.display());
        return fresh;
    };
    let mut tree = doc.tree;
    if !matches!(doc.version, 1 | 2 | 3 | 4) || !valid_layout(&tree, &fresh) || !tree.valid() {
        log::warn!("Incompatible node animation hierarchy {}", path.display());
        return fresh;
    }
    let nodes: HashMap<_, _> = fresh.nodes.iter().map(|n| (n.key.as_str(), n)).collect();
    let draw: HashMap<_, _> = fresh
        .draw_order
        .iter()
        .map(|e| (e.part_id.as_str(), e))
        .collect();
    tree.deformer_catalog = fresh.deformer_catalog.clone();
    tree.warp_info = fresh.warp_info.clone();
    tree.warp_subdivision
        .retain(|id, v| v.valid() && fresh.warp_info.get(id).is_some_and(|r| !r.rotation));
    tree.deformer_parameters = fresh.deformer_parameters.clone();
    tree.deformer_parameter_keys = fresh.deformer_parameter_keys.clone();
    let mut specs = fresh.parameters.clone();
    for p in std::mem::take(&mut tree.parameters) {
        if !p.imported
            && p.valid()
            && avatar_core::live2d::param_def(&p.id).is_none()
            && !specs.iter().any(|q| q.id == p.id)
        {
            specs.push(p);
        }
    }
    tree.parameters = specs;
    let same_bones =
        doc.version >= 3 && doc.bone_names.iter().eq(rig.bones.iter().map(|b| &b.name));
    for node in &mut tree.nodes {
        let saved_mesh = node.capabilities.mesh.take();
        let saved_vertex_count = saved_mesh.as_ref().map(|m| m.vertex_count);
        let animation = node.capabilities.animation.take();
        let binding = node.capabilities.parameter_binding.take();
        let deformer = node.capabilities.deformer.take();
        let saved_skeleton = node.capabilities.skeleton.take();
        let owner = saved_skeleton.as_ref().map(|s| s.physics_owner);
        let saved_kind = node.kind.clone();
        let saved_rules = node.flip_rules.clone();
        let local_warps = std::mem::take(&mut node.capabilities.local_warps);
        let topology = node.capabilities.topology.take();
        let visible = node.visible;
        let opacity = node.opacity;
        if let Some(original) = nodes.get(node.key.as_str()) {
            node.kind = original.kind.clone();
            node.capabilities = original.capabilities.clone();
            node.flip_rules = original.flip_rules.clone();
            node.visible = original.visible;
            node.opacity = original.opacity;
        } else {
            node.capabilities = NodeCapabilities::default();
        }
        if doc.version >= 2 {
            if let Some(saved) = saved_mesh {
                if let Some(mesh) = node.capabilities.mesh.as_mut() {
                    if saved.vertex_count == mesh.vertex_count {
                        mesh.marked_vertices = saved
                            .marked_vertices
                            .into_iter()
                            .filter(|&v| (v as usize) < mesh.vertex_count)
                            .collect();
                        mesh.marked_vertices.sort_unstable();
                        mesh.marked_vertices.dedup();
                    }
                } else if node.is_group() {
                    node.capabilities.mesh = Some(saved);
                }
            }
            if let (
                avatar_core::live2d::layer_tree::LayerNodeKind::Group { composite },
                avatar_core::live2d::layer_tree::LayerNodeKind::Group { composite: saved },
            ) = (&mut node.kind, saved_kind.clone())
            {
                *composite = saved;
            }
            if doc.version >= 3 {
                node.flip_rules = saved_rules;
                node.capabilities.local_warps = local_warps;
                if let (
                    avatar_core::live2d::layer_tree::LayerNodeKind::ArtLayer {
                        clip_by,
                        clip_invert,
                        mask_only,
                        ..
                    },
                    avatar_core::live2d::layer_tree::LayerNodeKind::ArtLayer {
                        clip_by: saved_clip,
                        clip_invert: saved_invert,
                        mask_only: saved_only,
                        ..
                    },
                ) = (&mut node.kind, saved_kind)
                {
                    *clip_by = saved_clip;
                    *clip_invert = saved_invert;
                    *mask_only = saved_only;
                }
            }
            node.visible = visible;
            node.opacity = opacity.clamp(0.0, 1.0);
            if let Some(mut cap) = deformer {
                let mut seen = std::collections::HashSet::new();
                cap.deformer_ids
                    .retain(|id| fresh.deformer_catalog.contains(id) && seen.insert(id.clone()));
                if cap.warp_strength.is_finite() {
                    cap.warp_strength = cap.warp_strength.clamp(0.0, 2.0);
                    node.capabilities.deformer = Some(cap);
                }
            }
            if same_bones && doc.version >= 4 {
                // An absent slot really means inherit, even if the sidecar contains generated skin.
                node.capabilities.skeleton = saved_skeleton.map(|mut saved| {
                    use avatar_core::live2d::layer_tree::SkeletonBindingMode;
                    saved.bones.retain(|&bone| bone < rig.bones.len());
                    if saved.mode == SkeletonBindingMode::Override
                        && doc.authored_skin_nodes.contains(&node.key)
                    {
                        saved.skin = node
                            .capabilities
                            .skeleton
                            .as_ref()
                            .filter(|fresh| {
                                let current: HashSet<_> = fresh.bones.iter().copied().collect();
                                current == saved.bones.iter().copied().collect()
                            })
                            .and_then(|fresh| fresh.skin.clone());
                    } else {
                        saved.skin = None;
                    }
                    saved
                });
            } else if same_bones && let Some(saved) = saved_skeleton {
                use avatar_core::live2d::layer_tree::SkeletonBindingMode;
                if node.is_group() || saved.mode != SkeletonBindingMode::Override {
                    node.capabilities.skeleton = Some(saved);
                }
            }
            if let Some(owner) = owner {
                node.capabilities
                    .skeleton
                    .get_or_insert_with(Default::default)
                    .physics_owner = owner;
            }
        }
        node.capabilities.parameter_binding = binding;
        let current_count = node.capabilities.mesh.as_ref().map(|m| m.vertex_count);
        if doc.version >= 3
            && topology
                .as_ref()
                .is_some_and(|t| Some(t.source_count) == current_count && t.valid())
        {
            node.capabilities.topology = topology;
        }
        if saved_vertex_count != current_count {
            if let Some(binding) = &mut node.capabilities.parameter_binding {
                use avatar_core::live2d::layer_tree::AnimationTarget::*;
                for form in &mut binding.forms {
                    form.values.retain(|v| {
                        !matches!(
                            v.target,
                            VertexX(_) | VertexY(_) | BindVertexX(_) | BindVertexY(_)
                        )
                    });
                }
            }
        }
        if let Some(a) = animation {
            if avatar_core::live2d::layer_tree::animation::edit_node_animation(
                node,
                avatar_core::live2d::layer_tree::animation::NodeAnimationEdit::Replace(Some(a)),
            )
            .is_err()
            {
                log::warn!("Skipped incompatible animation on node {}", node.key);
            }
        }
    }
    let invalid: Vec<_> = tree
        .nodes
        .iter()
        .filter(|n| {
            n.capabilities
                .parameter_binding
                .as_ref()
                .is_some_and(|b| !tree.valid_parameter_binding(n, b))
        })
        .map(|n| n.id)
        .collect();
    for id in invalid {
        tree.nodes[id].capabilities.parameter_binding = None;
    }
    let mut invalid_warps = Vec::new();
    for n in &tree.nodes {
        for g in &n.capabilities.local_warps.0 {
            if g.warp
                .keyforms
                .as_ref()
                .is_some_and(|k| !k.valid_for_tree(&tree))
            {
                invalid_warps.push((n.id, g.id));
            }
        }
    }
    for (id, grid) in invalid_warps {
        log::warn!(
            "Skipped incompatible Warp keyforms on node {} grid {}",
            tree.nodes[id].key,
            grid
        );
        if let Some(g) = tree.nodes[id]
            .capabilities
            .local_warps
            .0
            .iter_mut()
            .find(|g| g.id == grid)
        {
            g.warp.keyforms = None;
        }
    }
    for e in &mut tree.draw_order {
        if let Some(original) = draw.get(e.part_id.as_str()) {
            e.base_z = original.base_z;
            if doc.version == 1 || !e.manual_z_offset.is_finite() {
                e.manual_z_offset = 0.0;
            }
        }
    }
    tree
}

fn valid_layout(tree: &LayerTree2D, fresh: &LayerTree2D) -> bool {
    if tree
        .node(tree.root)
        .is_none_or(|n| !n.is_group() || n.parent.is_some())
    {
        return false;
    }
    let mut keys = HashSet::new();
    let mut seen = HashSet::new();
    let mut stack = vec![tree.root];
    while let Some(id) = stack.pop() {
        let Some(n) = tree.node(id) else {
            return false;
        };
        if !seen.insert(id) || !keys.insert(n.key.as_str()) {
            return false;
        }
        if fresh
            .nodes
            .iter()
            .find(|f| f.key == n.key)
            .is_some_and(|f| f.is_group() != n.is_group())
        {
            return false;
        }
        if n.part_id().is_some_and(|p| n.key != format!("leaf:{p}")) {
            return false;
        }
        for &child in &n.children {
            if tree.node(child).is_none_or(|c| c.parent != Some(id)) {
                return false;
            }
            stack.push(child);
        }
    }
    if seen.len() != tree.nodes.len() {
        return false;
    }
    let parts: HashSet<_> = tree.nodes.iter().filter_map(|n| n.part_id()).collect();
    let expected: HashSet<_> = fresh.nodes.iter().filter_map(|n| n.part_id()).collect();
    parts == expected
        && tree.draw_order.len() == expected.len()
        && tree
            .draw_order
            .iter()
            .all(|e| tree.node(e.node_id).and_then(|n| n.part_id()) == Some(e.part_id.as_str()))
        && tree
            .draw_order
            .iter()
            .map(|e| e.part_id.as_str())
            .collect::<HashSet<_>>()
            == expected
}

impl AppController {
    pub fn node_animation_timeline(&self) -> Option<(NodeAnimationPlayback, f32)> {
        let s = self.scene.try_lock().ok()?;
        Some((
            s.live2d.node_animation,
            s.live2d.layer_tree.animation_duration(),
        ))
    }
    pub fn node_animation_playback(&self) -> NodeAnimationPlayback {
        self.scene
            .lock()
            .map(|s| s.live2d.node_animation)
            .unwrap_or_default()
    }
    pub fn seek_node_animation(&self, time: f32) {
        if let Ok(mut s) = self.scene.lock() {
            let duration = s.live2d.layer_tree.animation_duration();
            s.live2d.node_animation.seek(time, duration);
        }
        self.publish_events(&[PipelineTopic::Layers]);
        self.wake_gpu();
    }
    pub fn set_node_animation_playing(&self, playing: bool) {
        let mut mode_changed = false;
        if let Ok(mut s) = self.scene.lock() {
            let duration = s.live2d.layer_tree.animation_duration();
            // An explicit playback request exits the static preview, but seeking
            // a keyframe remains available without leaving static mode.
            if playing
                && duration > 0.0
                && s.live2d.tracking_mode == avatar_core::Live2DTrackingMode::Still
            {
                self.invalidate_parameter_edit();
                s.live2d.tracking_mode = avatar_core::Live2DTrackingMode::Manual;
                s.live2d.input.reset_tracking();
                mode_changed = true;
            }
            let clock = &mut s.live2d.node_animation;
            if playing && clock.time >= duration {
                clock.time = 0.0;
            }
            clock.playing = playing && duration > 0.0;
        }
        if mode_changed {
            self.publish_events(&[
                PipelineTopic::Layers,
                PipelineTopic::Tracking,
                PipelineTopic::PoseActivity,
            ]);
        } else {
            self.publish_events(&[PipelineTopic::Layers]);
        }
        self.wake_gpu();
    }
    pub fn set_node_animation_looping(&self, looping: bool) {
        if let Ok(mut s) = self.scene.lock() {
            s.live2d.node_animation.looping = looping;
        }
        self.publish_events(&[PipelineTopic::Layers]);
        self.wake_gpu();
    }
    pub fn save_node_animations(&self, revision: u64) -> Result<PathBuf, String> {
        let _gate = self.skeleton_edit_gate.lock().map_err(|e| e.to_string())?;
        let scene = self.scene.lock().map_err(|e| e.to_string())?;
        if scene.live2d.model_revision != revision {
            return Err("Character changed".into());
        }
        let source = self
            .live2d_slot
            .lock()
            .map_err(|e| e.to_string())?
            .source_path
            .clone()
            .ok_or("No character loaded")?;
        let mut tree = (*scene.live2d.layer_tree).clone();
        let bone_names = scene
            .live2d
            .skeleton
            .bones
            .iter()
            .map(|b| b.name.clone())
            .collect();
        drop(scene);
        let authored_skin_nodes = tree
            .nodes
            .iter()
            .filter(|n| {
                n.capabilities
                    .skeleton
                    .as_ref()
                    .is_some_and(|cap| cap.skin.is_some())
            })
            .map(|n| n.key.clone())
            .collect();
        for node in &mut tree.nodes {
            let animation = node.capabilities.animation.take();
            let binding = node.capabilities.parameter_binding.take();
            let deformer = node.capabilities.deformer.take();
            let skeleton = node.capabilities.skeleton.take().map(|mut s| {
                s.skin = None; // authored UV weights live in the bone sidecar
                s
            });
            node.capabilities = NodeCapabilities {
                mesh: node.capabilities.mesh.take(),
                local_warps: std::mem::take(&mut node.capabilities.local_warps),
                topology: node.capabilities.topology.take(),
                animation,
                parameter_binding: binding,
                deformer,
                skeleton,
                ..Default::default()
            };
        }
        let path = project_path(&source).ok_or("Invalid model package path")?;
        let bytes = serde_json::to_vec_pretty(&AnimationDocument {
            version: 4,
            tree,
            bone_names,
            authored_skin_nodes,
        })
        .map_err(|e| e.to_string())?;
        let seq = self
            .edit_sequence
            .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let tmp = path.with_extension(format!("{}.{}.tmp", std::process::id(), seq));
        std::fs::write(&tmp, bytes).map_err(|e| e.to_string())?;
        std::fs::rename(&tmp, &path).map_err(|e| e.to_string())?;
        Ok(path)
    }
}
