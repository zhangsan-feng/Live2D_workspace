//! Reconcile direct skeleton editor writes with the node tree so subsequent
//! group edits cannot restore stale weights or deleted bone indices.
use super::{LayerTree2D, SkeletonBindingMode, SkeletonCapability};
use crate::live2d::skeleton2d::{LayerSkin, SkeletonRig};
use std::collections::BTreeSet;

pub(super) fn binding_bones(skin: &LayerSkin) -> Vec<usize> {
    let mut bones = BTreeSet::new();
    bones.extend(
        skin.points
            .iter()
            .flatten()
            .filter(|i| i.weight > 0.0)
            .map(|i| i.bone),
    );
    if let Some(vertices) = &skin.vertices {
        bones.extend(
            vertices
                .bindings
                .iter()
                .flat_map(|v| &v.influences)
                .filter(|i| i.weight > 0.0)
                .map(|i| i.bone),
        );
    }
    bones.into_iter().collect()
}

impl LayerTree2D {
    pub fn sync_skeleton_edits(
        &mut self,
        before: &SkeletonRig,
        after: &SkeletonRig,
        reset_indices: bool,
    ) -> bool {
        let mut changed = false;
        for node in &mut self.nodes {
            if node.is_group() {
                if reset_indices && let Some(cap) = &mut node.capabilities.skeleton {
                    cap.mode = SkeletonBindingMode::Inherit;
                    cap.bones.clear();
                    cap.skin = None;
                    changed = true;
                }
                continue;
            }
            let Some(part) = node.part_id() else {
                continue;
            };
            let skin = after.layers.get(part);
            if !reset_indices && before.layers.get(part) == skin {
                continue;
            }
            let owner = node
                .capabilities
                .skeleton
                .as_ref()
                .map_or(Default::default(), |cap| cap.physics_owner);
            node.capabilities.skeleton = Some(match skin {
                Some(skin) => SkeletonCapability {
                    mode: SkeletonBindingMode::Override,
                    bones: binding_bones(skin),
                    skin: Some(skin.clone()),
                    physics_owner: owner,
                },
                None => SkeletonCapability {
                    mode: SkeletonBindingMode::None,
                    bones: Vec::new(),
                    skin: None,
                    physics_owner: owner,
                },
            });
            changed = true;
        }
        changed
    }
}
