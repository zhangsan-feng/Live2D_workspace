//! Shared edit commands and independent, per-model skeleton configuration persistence.
use super::{AppController, edit_history::AuthoringState};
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
    let mut skeleton = match serde_json::from_slice::<SkeletonRig>(&bytes)
        .or_else(|_| serde_json::from_slice::<SavedBones>(&bytes).map(|s| s.skeleton))
    {
        Ok(s) => s,
        Err(err) => {
            log::warn!(
                "Failed to parse bundled skeleton2d.json at {}: {err}",
                path.display()
            );
            return None;
        }
    };
    skeleton
        .layers
        .retain(|id, _| parts.iter().any(|p| p.id == *id));
    if !skeleton.valid() {
        log::warn!("Invalid bundled skeleton2d.json at {}", path.display());
        return None;
    }
    log::info!(
        "Loaded bundled skeleton2d.json: {} bones, {} constraints, mode={:?}, volumetric_25d={}",
        skeleton.bones.len(),
        skeleton.evaluation.constraints.len(),
        skeleton.evaluation.mode,
        skeleton.evaluation.volumetric_25d,
    );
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
        && !skeleton.evaluation.generic()
        && let Some(bundled) = load_bundled_skeleton(source, parts)
    {
        skeleton = bundled;
    }
    bindings.retain(|id, b| b.valid() && parts.iter().any(|p| p.id == *id));
    if !skeleton.evaluation.generic() {
        avatar_core::live2d::skeleton2d::bind_hand_fingers(&mut skeleton, parts);
        avatar_core::live2d::skeleton2d::ensure_leg_bones(&mut skeleton, parts);
        avatar_core::live2d::skeleton2d::enrich_humanoid_bones(&mut skeleton, parts);
        avatar_core::live2d::skeleton2d::bind_torso_drivers(&mut skeleton);
        avatar_core::live2d::skeleton2d::bind_humanoid_motion(&mut skeleton);
    }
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
        let before = AuthoringState::capture(&scene);
        let binding = Arc::make_mut(&mut scene.live2d.bones);
        if let Some(b) = edited {
            binding.insert(layer.to_owned(), b);
        } else {
            binding.remove(layer);
        }
        scene.live2d.bone_pose.remove(layer);
        scene.live2d.legacy_bone_revision = scene.live2d.legacy_bone_revision.wrapping_add(1);
        self.record_authoring_edit(before, &scene, None);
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
