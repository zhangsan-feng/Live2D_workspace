//! Shared, revision-checked skeleton edits. Brush/IK is prepared outside scene locks.
use super::{AppController, edit_history::AuthoringState};
use crate::{
    PipelineTopic,
    live2d_data::{Live2DLayerInfo, Live2DUiMeta},
};
use avatar_core::SceneState;
use avatar_core::live2d::skeleton2d::{SkeletonPose, SkeletonRig};
pub use avatar_editor::external::SkeletonEdit;
use avatar_editor::external::edit_skeleton;
use std::sync::Arc;

#[derive(Clone, Default)]
pub struct SkeletonEditorSnapshot {
    pub revision: u64,
    pub tree_revision: u64,
    pub legacy_revision: u64,
    pub legacy: Arc<avatar_core::live2d::bones::BoneRig>,
    pub rig: Arc<SkeletonRig>,
    pub pose: Arc<SkeletonPose>,
    pub layers: Vec<Live2DLayerInfo>,
    pub bind_preview: Option<Arc<avatar_asset::live2d::RigBindPreview>>,
    pub canvas: [f32; 2],
    pub zoom: f32,
    pub pan: [f32; 2],
}

impl AppController {
    /// Copy the current workspace's authored idle waveform configuration into
    /// the portable generic evaluator, without injecting any bone names.
    pub fn import_sp2d_idle(&self, revision: u64, tree_revision: u64) -> Result<bool, String> {
        let mut evaluation;
        let idle;
        {
            let scene = self.scene.lock().map_err(|e| e.to_string())?;
            if scene.live2d.model_revision != revision
                || scene.live2d.skeleton_revision != tree_revision
            {
                return Err("Skeleton changed".into());
            }
            evaluation = scene.live2d.skeleton.evaluation.clone();
            idle = scene.live2d.natural_stand.clone();
        }
        use avatar_core::live2d::skeleton2d::IdleChannel;
        evaluation.idle.clear();
        for channel in &idle.channels {
            if channel.offset != 0.0 {
                evaluation.idle.push(IdleChannel {
                    parameter: channel.parameter.clone(),
                    amplitude: 0.0,
                    frequency_hz: 0.0,
                    phase: 0.0,
                    bias: channel.offset,
                });
            }
            evaluation
                .idle
                .extend(channel.waves.iter().map(|wave| IdleChannel {
                    parameter: channel.parameter.clone(),
                    amplitude: wave.amplitude,
                    frequency_hz: wave.frequency / std::f32::consts::TAU,
                    phase: wave.phase,
                    bias: 0.0,
                }));
        }
        self.edit_skeleton2d(
            revision,
            tree_revision,
            SkeletonEdit::SetEvaluation(evaluation),
        )
    }
    pub fn skeleton_editor_snapshot(&self) -> SkeletonEditorSnapshot {
        let Ok(scene) = self.scene.lock() else {
            return Default::default();
        };
        let Ok(meta) = self.live2d_meta.lock() else {
            return Default::default();
        };
        snapshot(&scene, &meta)
    }

    /// Presentation refresh must never wait for the animation/render scene lock.
    pub fn try_skeleton_editor_snapshot(&self) -> Option<SkeletonEditorSnapshot> {
        let scene = self.scene.try_lock().ok()?;
        let meta = self.live2d_meta.try_lock().ok()?;
        Some(snapshot(&scene, &meta))
    }

    /// Synchronous typed command for workers and protocol callers. Desktop submits
    /// on its background task executor, one outstanding command per editor.
    pub fn edit_skeleton2d(
        &self,
        revision: u64,
        tree_revision: u64,
        edit: SkeletonEdit,
    ) -> Result<bool, String> {
        // Serialize edits per session, not per viewport. The scene lock is never held
        // while cloning fields, running a brush, or solving authored IK.
        let _gate = self.skeleton_edit_gate.lock().map_err(|e| e.to_string())?;
        let reset_indices = matches!(
            &edit,
            SkeletonEdit::RemoveLeaf(_) | SkeletonEdit::ReplaceRig(_)
        );
        let (before, before_tree) = {
            let scene = self.scene.lock().map_err(|e| e.to_string())?;
            if scene.live2d.model_revision != revision {
                return Err("Character changed".into());
            }
            if scene.live2d.skeleton_revision != tree_revision {
                return Err("Skeleton changed; refresh and retry".into());
            }
            let meta = self.live2d_meta.lock().map_err(|e| e.to_string())?;
            if !meta.loaded {
                return Err("No character loaded".into());
            }
            if edit
                .referenced_layers()
                .into_iter()
                .any(|id| !meta.layers.iter().any(|p| p.id == id))
            {
                return Err("Unknown layer".into());
            }
            if let SkeletonEdit::SetVertexSkin {
                layer,
                vertices: Some(vertices),
            } = &edit
            {
                let node = scene
                    .live2d
                    .layer_tree
                    .find_by_part(layer)
                    .and_then(|id| scene.live2d.layer_tree.node(id));
                if node
                    .and_then(|n| n.capabilities.mesh.as_ref())
                    .is_none_or(|m| m.vertex_count != vertices.vertex_count)
                {
                    return Err("Vertex binding count does not match the layer mesh".into());
                }
            }
            (
                scene.live2d.skeleton.clone(),
                scene.live2d.layer_tree.clone(),
            )
        };
        let mut next = (*before).clone();
        edit_skeleton(&mut next, edit)?;
        if *before == next {
            return Ok(false);
        }
        let pose = Arc::new(avatar_animation::skeleton2d::evaluate_ik(&next));
        let mut next_tree = (*before_tree).clone();
        let changed_tree = next_tree.sync_skeleton_edits(&before, &next, reset_indices);
        let next = Arc::new(next);
        let mut scene = self.scene.lock().map_err(|e| e.to_string())?;
        if scene.live2d.model_revision != revision
            || !Arc::ptr_eq(&scene.live2d.skeleton, &before)
            || !Arc::ptr_eq(&scene.live2d.layer_tree, &before_tree)
        {
            return Err("Character changed".into());
        }
        let before = AuthoringState::capture(&scene);
        scene.live2d.skeleton = next;
        if changed_tree {
            scene.live2d.layer_tree = Arc::new(next_tree);
            scene.live2d.layer_tree_revision = scene.live2d.layer_tree_revision.wrapping_add(1);
            scene.live2d.layer_revision = scene.live2d.layer_revision.wrapping_add(1);
        }
        scene.live2d.skeleton_revision = scene.live2d.skeleton_revision.wrapping_add(1);
        scene.live2d.skeleton_authored = pose.clone();
        scene.live2d.skeleton_driven = pose.clone();
        scene.live2d.skeleton_pose = pose;
        self.record_authoring_edit(before, &scene, None);
        drop(scene);
        drop(_gate);
        if changed_tree {
            self.publish_events(&[PipelineTopic::Bones2D, PipelineTopic::Layers]);
        } else {
            self.publish_events(&[PipelineTopic::Bones2D]);
        }
        self.wake_gpu();
        Ok(true)
    }

    /// Installs the character's anchor-derived default 2D shared skeleton template.
    pub fn generate_default_skeleton2d(
        &self,
        revision: u64,
        tree_revision: u64,
    ) -> Result<bool, String> {
        let template = {
            let meta = self.live2d_meta.lock().map_err(|e| e.to_string())?;
            if !meta.loaded {
                return Err("No character loaded".into());
            }
            if meta.default_skeleton.bones.is_empty() {
                return Err("No default skeleton template available".into());
            }
            (*meta.default_skeleton).clone()
        };
        self.edit_skeleton2d(revision, tree_revision, SkeletonEdit::ReplaceRig(template))
    }
}

fn snapshot(scene: &SceneState, meta: &Live2DUiMeta) -> SkeletonEditorSnapshot {
    SkeletonEditorSnapshot {
        revision: scene.live2d.model_revision,
        tree_revision: scene.live2d.skeleton_revision,
        legacy_revision: scene.live2d.legacy_bone_revision,
        legacy: scene.live2d.bones.clone(),
        rig: scene.live2d.skeleton.clone(),
        pose: scene.live2d.skeleton_authored.clone(),
        layers: meta.layers.clone(),
        bind_preview: meta.bind_preview.clone(),
        canvas: [meta.canvas_width as f32, meta.canvas_height as f32],
        zoom: scene.zoom,
        pan: scene.offset,
    }
}
