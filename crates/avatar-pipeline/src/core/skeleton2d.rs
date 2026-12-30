//! Shared, revision-checked skeleton edits. Brush/IK is prepared outside scene locks.
use super::AppController;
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
    pub canvas: [f32; 2],
    pub zoom: f32,
    pub pan: [f32; 2],
}

impl AppController {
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
        let before = {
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
            scene.live2d.skeleton.clone()
        };
        let mut next = (*before).clone();
        edit_skeleton(&mut next, edit)?;
        if *before == next {
            return Ok(false);
        }
        let pose = Arc::new(avatar_animation::skeleton2d::evaluate_ik(&next));
        let next = Arc::new(next);
        let mut scene = self.scene.lock().map_err(|e| e.to_string())?;
        if scene.live2d.model_revision != revision || !Arc::ptr_eq(&scene.live2d.skeleton, &before)
        {
            return Err("Character changed".into());
        }
        scene.live2d.skeleton = next;
        scene.live2d.skeleton_revision = scene.live2d.skeleton_revision.wrapping_add(1);
        scene.live2d.skeleton_authored = pose.clone();
        scene.live2d.skeleton_driven = pose.clone();
        scene.live2d.skeleton_pose = pose;
        drop(scene);
        drop(_gate);
        self.publish_events(&[PipelineTopic::Bones2D]);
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
        canvas: [meta.canvas_width as f32, meta.canvas_height as f32],
        zoom: scene.zoom,
        pan: scene.offset,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn presentation_never_waits_and_stale_concurrent_command_returns_error() {
        let c = AppController::new();
        let lock = c.scene.lock().unwrap();
        assert!(c.try_skeleton_editor_snapshot().is_none());
        drop(lock);
        c.live2d_meta.lock().unwrap().loaded = true;
        let s = c.skeleton_editor_snapshot();
        let mut events = c.subscribe_events(&[PipelineTopic::Bones2D]);
        let jobs: Vec<_> = (0..2)
            .map(|i| {
                let c = c.clone();
                let rev = s.revision;
                let tree = s.tree_revision;
                std::thread::spawn(move || {
                    c.edit_skeleton2d(
                        rev,
                        tree,
                        SkeletonEdit::AddBone {
                            parent: None,
                            head: [i as f32, 0.],
                            tail: [i as f32, 10.],
                        },
                    )
                })
            })
            .collect();
        let count = jobs
            .into_iter()
            .map(|j| j.join().unwrap())
            .filter(|r| matches!(r, Ok(true)))
            .count();
        assert_eq!(count, 1);
        assert_eq!(c.skeleton_editor_snapshot().rig.bones.len(), 1);
        assert_eq!(
            events.try_take(),
            [PipelineTopic::Bones2D].into_iter().collect()
        );
        assert!(events.try_take().is_empty());
    }
    #[test]
    fn command_is_revision_checked_and_only_notifies_bones() {
        let c = AppController::new();
        {
            let mut meta = c.live2d_meta.lock().unwrap();
            meta.loaded = true;
            for id in ["a", "b"] {
                meta.layers.push(Live2DLayerInfo {
                    id: id.into(),
                    name_zh: id.into(),
                    group: "hair".into(),
                    is_clipped: false,
                    bounds: [0., 0., 10., 10.],
                });
            }
        }
        let rev = c.skeleton_editor_snapshot().revision;
        let mut a = c.subscribe_events(&[PipelineTopic::Bones2D]);
        let mut b = c.subscribe_events(&[PipelineTopic::Bones2D]);
        let mut unrelated = c.subscribe_events(&[PipelineTopic::Physics]);
        c.edit_skeleton2d(
            rev,
            0,
            SkeletonEdit::AddBone {
                parent: None,
                head: [0., 0.],
                tail: [0., 10.],
            },
        )
        .unwrap();
        for layer in ["a", "b"] {
            let tree = c.skeleton_editor_snapshot().tree_revision;
            c.clone()
                .edit_skeleton2d(
                    rev,
                    tree,
                    SkeletonEdit::Bind {
                        layer: layer.into(),
                        bone: 0,
                    },
                )
                .unwrap();
        }
        assert_eq!(a.try_take(), [PipelineTopic::Bones2D].into_iter().collect());
        assert_eq!(b.try_take(), [PipelineTopic::Bones2D].into_iter().collect());
        assert!(unrelated.try_take().is_empty());
        assert_eq!(c.skeleton_editor_snapshot().rig.layers.len(), 2);
        assert!(
            c.edit_skeleton2d(rev + 1, 3, SkeletonEdit::RemoveLeaf(0))
                .is_err()
        );
        assert!(
            c.edit_skeleton2d(rev, 2, SkeletonEdit::RemoveLeaf(0))
                .is_err()
        );
        assert!(
            c.edit_skeleton2d(
                rev,
                3,
                SkeletonEdit::Bind {
                    layer: "unknown".into(),
                    bone: 0
                }
            )
            .is_err()
        );
        assert!(
            !c.edit_skeleton2d(
                rev,
                3,
                SkeletonEdit::Bind {
                    layer: "a".into(),
                    bone: 0
                }
            )
            .unwrap()
        );
        assert!(a.try_take().is_empty());
        drop(b);
        c.unload_live2d_rig();
        assert!(c.skeleton_editor_snapshot().rig.bones.is_empty());
    }

    #[test]
    fn template_generation_and_batch_bind_validate_layers_and_notify_once() {
        let c = AppController::new();
        let mut tmpl = SkeletonRig::default();
        tmpl.bones.push(avatar_core::live2d::skeleton2d::TreeBone::new(
            "root".into(),
            None,
            [50., 0.],
            [50., 100.],
        ));
        tmpl.layers.insert(
            "hair_1".into(),
            avatar_core::live2d::skeleton2d::LayerSkin::rigid(0),
        );
        {
            let mut meta = c.live2d_meta.lock().unwrap();
            meta.loaded = true;
            meta.default_skeleton = Arc::new(tmpl);
            for id in ["hair_1", "hair_2"] {
                meta.layers.push(Live2DLayerInfo {
                    id: id.into(),
                    name_zh: id.into(),
                    group: "hair".into(),
                    is_clipped: false,
                    bounds: [0., 0., 100., 100.],
                });
            }
        }
        let mut events = c.subscribe_events(&[PipelineTopic::Bones2D]);
        let snap = c.skeleton_editor_snapshot();
        assert!(
            c.generate_default_skeleton2d(snap.revision, snap.tree_revision)
                .unwrap()
        );
        assert_eq!(
            events.try_take(),
            [PipelineTopic::Bones2D].into_iter().collect()
        );
        let snap = c.skeleton_editor_snapshot();
        assert_eq!(snap.rig.bones.len(), 1);
        assert!(
            c.edit_skeleton2d(
                snap.revision,
                snap.tree_revision,
                SkeletonEdit::BatchBind {
                    layers: vec![("bad_layer".into(), [0., 0., 10., 10.])],
                    bone: 0,
                    auto_weight: true,
                    include_descendants: true,
                },
            )
            .is_err()
        );
        assert!(events.try_take().is_empty());
    }
}
