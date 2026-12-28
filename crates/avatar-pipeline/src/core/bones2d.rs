//! Shared edit commands and independent, per-model skeleton configuration persistence.
use super::AppController;
use crate::PipelineTopic;
use avatar_core::live2d::bones::BoneRig;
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
}

fn file_path(source: &Path) -> PathBuf {
    let mut hash = 0xcbf29ce484222325u64;
    for byte in source.to_string_lossy().as_bytes() {
        hash = (hash ^ u64::from(*byte)).wrapping_mul(0x100000001b3);
    }
    avatar_core::data_path(format!("bones2d/{hash:016x}.json"))
}

pub(super) fn load(source: &Path, parts: &[avatar_core::live2d::PartMeta]) -> BoneRig {
    let Ok(bytes) = std::fs::read(file_path(source)) else {
        return BoneRig::new();
    };
    let Ok(mut saved) = serde_json::from_slice::<SavedBones>(&bytes) else {
        log::warn!("Invalid 2D bone sidecar");
        return BoneRig::new();
    };
    if saved.version != 1 || saved.source != source {
        return BoneRig::new();
    }
    saved
        .bindings
        .retain(|id, b| b.valid() && parts.iter().any(|p| p.id == *id));
    saved.bindings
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
        drop(scene);
        self.publish_events(&[PipelineTopic::Bones2D]);
        self.wake_gpu();
        Ok(true)
    }

    /// Write an authored-only snapshot outside scene and rig locks. No source rig is modified.
    pub fn save_bone_bindings(&self, revision: u64) -> Result<PathBuf, String> {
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
        drop(scene);
        let path = file_path(&source);
        std::fs::create_dir_all(path.parent().ok_or("Invalid sidecar path")?)
            .map_err(|e| e.to_string())?;
        let bytes = serde_json::to_vec_pretty(&SavedBones {
            version: 1,
            source,
            bindings: (*bindings).clone(),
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

#[cfg(test)]
mod tests {
    use super::*;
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
                is_clipped: false,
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
}
