//! Shared edit commands and independent, per-model skeleton configuration persistence.
use super::AppController;
use crate::PipelineTopic;
use avatar_core::live2d::bones::BoneRig;
use avatar_core::live2d::skeleton2d::SkeletonRig;
pub use avatar_editor::external::BoneEdit;
use avatar_editor::external::edit_binding;
use serde::{Deserialize, Serialize};
use std::{
    path::{Path, PathBuf},
    sync::Arc,
};

#[derive(Serialize, Deserialize)]
struct SavedBones {
    version: u32,
    source: PathBuf,
    bindings: BoneRig,
    #[serde(default)]
    skeleton: SkeletonRig,
}

fn file_path(source: &Path) -> PathBuf {
    let mut hash = 0xcbf29ce484222325u64;
    for byte in source.to_string_lossy().as_bytes() {
        hash = (hash ^ u64::from(*byte)).wrapping_mul(0x100000001b3);
    }
    avatar_core::data_path(format!("bones2d/{hash:016x}.json"))
}

fn bundled_skeleton_path(source: &Path) -> Option<PathBuf> {
    source.parent().map(|dir| dir.join("skeleton2d.json"))
}

fn load_bundled_skeleton(
    source: &Path,
    parts: &[avatar_core::live2d::PartMeta],
) -> Option<SkeletonRig> {
    let path = bundled_skeleton_path(source)?;
    let bytes = std::fs::read(&path).ok()?;
    let mut skeleton = serde_json::from_slice::<SkeletonRig>(&bytes)
        .or_else(|_| serde_json::from_slice::<SavedBones>(&bytes).map(|s| s.skeleton))
        .ok()?;
    skeleton
        .layers
        .retain(|id, _| parts.iter().any(|p| p.id == *id));
    if !skeleton.valid() {
        log::warn!("Invalid bundled skeleton2d.json at {}", path.display());
        return None;
    }
    Some(skeleton)
}

pub(super) fn load(
    source: &Path,
    parts: &[avatar_core::live2d::PartMeta],
) -> (BoneRig, SkeletonRig) {
    let (mut bindings, mut skeleton) = match std::fs::read(file_path(source)) {
        Ok(bytes) => match serde_json::from_slice::<SavedBones>(&bytes) {
            Ok(mut saved) if matches!(saved.version, 1 | 2) && saved.source == source => {
                saved
                    .bindings
                    .retain(|id, b| b.valid() && parts.iter().any(|p| p.id == *id));
                saved
                    .skeleton
                    .layers
                    .retain(|id, _| parts.iter().any(|p| p.id == *id));
                if !saved.skeleton.valid() {
                    log::warn!("Invalid shared 2D skeleton sidecar");
                    saved.skeleton = Default::default();
                }
                (saved.bindings, saved.skeleton)
            }
            Ok(_) => Default::default(),
            Err(_) => {
                log::warn!("Invalid 2D bone sidecar");
                Default::default()
            }
        },
        Err(_) => Default::default(),
    };

    // Fall back to a portable package-level `skeleton2d.json` next to `rig.json`
    // when the user sidecar does not yet define a shared skeleton.
    if skeleton.bones.is_empty()
        && let Some(bundled) = load_bundled_skeleton(source, parts)
    {
        skeleton = bundled;
    }
    bindings.retain(|id, b| b.valid() && parts.iter().any(|p| p.id == *id));
    avatar_core::live2d::skeleton2d::bind_hand_fingers(&mut skeleton, parts);
    avatar_core::live2d::skeleton2d::bind_torso_drivers(&mut skeleton);
    (bindings, skeleton)
}

impl AppController {
    pub fn bone_snapshot(&self) -> (u64, Arc<BoneRig>) {
        self.scene
            .lock()
            .map(|s| (s.live2d.model_revision, s.live2d.bones.clone()))
            .unwrap_or_default()
    }

    /// One consistent model-revision snapshot for the editor selection and bindings.
    pub fn bone_editor_snapshot(
        &self,
    ) -> (u64, Arc<BoneRig>, Vec<crate::live2d_data::Live2DLayerInfo>) {
        let Ok(scene) = self.scene.lock() else {
            return Default::default();
        };
        let Ok(meta) = self.live2d_meta.lock() else {
            return Default::default();
        };
        (
            scene.live2d.model_revision,
            scene.live2d.bones.clone(),
            meta.layers.clone(),
        )
    }

    pub fn edit_bone_binding(
        &self,
        revision: u64,
        layer: &str,
        edit: BoneEdit,
    ) -> Result<bool, String> {
        let mut scene = self.scene.lock().map_err(|e| e.to_string())?;
        if revision != scene.live2d.model_revision {
            return Err("Character changed".into());
        }
        if !self
            .live2d_meta
            .lock()
            .map_err(|e| e.to_string())?
            .layers
            .iter()
            .any(|p| p.id == layer)
        {
            return Err("Unknown layer".into());
        }
        let current = scene.live2d.bones.get(layer);
        let edited = edit_binding(current, edit)?;
        if current == edited.as_ref() {
            return Ok(false);
        }
        let binding = Arc::make_mut(&mut scene.live2d.bones);
        if let Some(b) = edited {
            binding.insert(layer.to_owned(), b);
        } else {
            binding.remove(layer);
        }
        scene.live2d.bone_pose.remove(layer);
        scene.live2d.legacy_bone_revision = scene.live2d.legacy_bone_revision.wrapping_add(1);
        drop(scene);
        self.publish_events(&[PipelineTopic::Bones2D]);
        self.wake_gpu();
        Ok(true)
    }

    /// Write an authored-only snapshot outside scene and rig locks. No source rig is modified.
    pub fn save_bone_bindings(&self, revision: u64) -> Result<PathBuf, String> {
        let _gate = self.skeleton_edit_gate.lock().map_err(|e| e.to_string())?;
        let scene = self.scene.lock().map_err(|e| e.to_string())?;
        if revision != scene.live2d.model_revision {
            return Err("Character changed".into());
        }
        let source = self
            .live2d_slot
            .lock()
            .map_err(|e| e.to_string())?
            .source_path
            .clone()
            .ok_or("No character loaded")?;
        let bindings = scene.live2d.bones.clone();
        let skeleton = scene.live2d.skeleton.clone();
        drop(scene);
        let path = file_path(&source);
        std::fs::create_dir_all(path.parent().ok_or("Invalid sidecar path")?)
            .map_err(|e| e.to_string())?;
        let bytes = serde_json::to_vec_pretty(&SavedBones {
            version: 2,
            source,
            bindings: (*bindings).clone(),
            skeleton: (*skeleton).clone(),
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

    /// Exports the shared 2D skeleton as a portable `skeleton2d.json` sibling of `rig.json`.
    /// Never modifies `rig.json`.
    pub fn export_skeleton_to_package(&self, revision: u64) -> Result<PathBuf, String> {
        let _gate = self.skeleton_edit_gate.lock().map_err(|e| e.to_string())?;
        let scene = self.scene.lock().map_err(|e| e.to_string())?;
        if revision != scene.live2d.model_revision {
            return Err("Character changed".into());
        }
        let source = self
            .live2d_slot
            .lock()
            .map_err(|e| e.to_string())?
            .source_path
            .clone()
            .ok_or("No character loaded")?;
        let skeleton = scene.live2d.skeleton.clone();
        drop(scene);
        if skeleton.bones.is_empty() {
            return Err("Skeleton is empty".into());
        }
        let path = bundled_skeleton_path(&source).ok_or("Invalid model package path")?;
        let bytes = serde_json::to_vec_pretty(&*skeleton).map_err(|e| e.to_string())?;
        let seq = self
            .edit_sequence
            .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let tmp = path.with_extension(format!("{}.{}.tmp", std::process::id(), seq));
        std::fs::write(&tmp, bytes).map_err(|e| e.to_string())?;
        std::fs::rename(&tmp, &path).map_err(|e| e.to_string())?;
        Ok(path)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn legacy_sidecar_is_compatible_and_shared_tree_roundtrips() {
        let legacy: SavedBones = serde_json::from_value(
            serde_json::json!({"version":1,"source":"rig.json","bindings":{}}),
        )
        .unwrap();
        assert!(legacy.skeleton.bones.is_empty());
        let mut skeleton = SkeletonRig::default();
        use avatar_core::live2d::skeleton2d::{CircleCollider, IkTarget, LayerSkin, TreeBone};
        skeleton
            .bones
            .push(TreeBone::new("root".into(), None, [0., 0.], [0., 20.]));
        skeleton.layers.insert("hair".into(), LayerSkin::rigid(0));
        skeleton.ik.push(IkTarget {
            effector: 0,
            target: [10., 10.],
            chain_len: 1,
        });
        skeleton.colliders.push(CircleCollider {
            bone: None,
            center: [20., 20.],
            radius: 4.,
        });
        let saved = SavedBones {
            version: 2,
            source: "rig.json".into(),
            bindings: Default::default(),
            skeleton: skeleton.clone(),
        };
        let bytes = serde_json::to_vec(&saved).unwrap();
        let loaded: SavedBones = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(loaded.skeleton, skeleton);
        assert!(loaded.skeleton.valid());
    }
    #[test]
    fn shared_binding_commands_validate_and_notify_only_bone_topic() {
        let c = AppController::new();
        c.live2d_meta
            .lock()
            .unwrap()
            .layers
            .push(crate::live2d_data::Live2DLayerInfo {
                id: "hair".into(),
                name_zh: "hair".into(),
                group: "hair".into(),
                is_clipped: false,
                bounds: [0., 0., 10., 10.],
            });
        let (rev, _) = c.bone_snapshot();
        let mut a = c.subscribe_events(&[PipelineTopic::Bones2D]);
        let mut b = c.subscribe_events(&[PipelineTopic::Bones2D]);
        let mut unrelated = c.subscribe_events(&[PipelineTopic::Physics]);
        assert!(
            c.clone()
                .edit_bone_binding(rev, "hair", BoneEdit::Create)
                .unwrap()
        );
        assert_eq!(a.try_take(), [PipelineTopic::Bones2D].into_iter().collect());
        assert_eq!(b.try_take(), [PipelineTopic::Bones2D].into_iter().collect());
        assert!(unrelated.try_take().is_empty());
        assert!(c.edit_bone_binding(rev, "bad", BoneEdit::Create).is_err());
        assert!(
            c.edit_bone_binding(rev + 1, "hair", BoneEdit::Remove)
                .is_err()
        );
        assert!(
            !c.edit_bone_binding(rev, "hair", BoneEdit::Enabled(true))
                .unwrap()
        );
        assert!(a.try_take().is_empty());
        assert!(c.bone_snapshot().1.contains_key("hair"));
        c.unload_live2d_rig();
        assert!(c.bone_snapshot().1.is_empty());
    }

    #[test]
    fn loads_portable_bundled_skeleton2d_json_and_prunes_unknown_layers() {
        let dir = std::env::temp_dir().join(format!(
            "live2d_bundled_skel_{}_{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let rig_path = dir.join("rig.json");
        let skel_path = dir.join("skeleton2d.json");
        let mut skel = SkeletonRig::default();
        skel.bones.push(avatar_core::live2d::skeleton2d::TreeBone::new(
            "root".into(),
            None,
            [10., 10.],
            [10., 50.],
        ));
        skel.layers.insert(
            "hair".into(),
            avatar_core::live2d::skeleton2d::LayerSkin::rigid(0),
        );
        skel.layers.insert(
            "removed_layer".into(),
            avatar_core::live2d::skeleton2d::LayerSkin::rigid(0),
        );
        std::fs::write(&skel_path, serde_json::to_vec(&skel).unwrap()).unwrap();

        let part = avatar_core::live2d::PartMeta {
            id: "hair".into(),
            name: "hair".into(),
            name_zh: "hair".into(),
            group: "hair".into(),
            z_index: 0.0,
            pivot: [0.0, 0.0],
            mesh_cols: 4,
            mesh_rows: 4,
            src: String::new(),
            bounds: avatar_core::live2d::PartBounds {
                x: 0.0,
                y: 0.0,
                w: 100.0,
                h: 100.0,
            },
            visible: true,
            opacity: 1.0,
            clip_by: None,
            clip_invert: false,
            mask_only: false,
            led_glow: None,
            blend: avatar_core::live2d::PartBlendMode::Normal,
            role: None,
            side: None,
            role_as: None,
            grip: None,
            angle_opacity: None,
            mesh: None,
            drape: None,
            follow_body: 0.0,
            hair_mode: None,
            turn: Default::default(),
            swing: None,
            arm_pose: None,
            wrist_anchor: None,
            wrist_dir: None,
        };
        let (_, loaded) = load(&rig_path, &[part]);
        assert_eq!(loaded.bones.len(), 1);
        assert!(loaded.layers.contains_key("hair"));
        assert!(!loaded.layers.contains_key("removed_layer"));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
