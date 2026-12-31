//! Active rig resource aggregation and scene metadata synchronization.
use super::AppController;
use crate::PipelineTopic;
use crate::live2d_data::Live2DUiMeta;
use avatar_asset::live2d::{LoadedLive2DRig, load_live2d_rig_cancellable};
use avatar_render_pipeline::Live2DRigRuntimeMeta;
use std::path::{Path, PathBuf};

impl AppController {
    /// Loads a `rig.json` package from disk synchronously and installs it as the active Live2D rig.
    #[allow(dead_code)]
    pub fn import_live2d_rig(&self, path: &Path) -> Result<String, String> {
        let ticket = self.begin_live2d_load();
        let rig =
            load_live2d_rig_cancellable(path, || ticket.cancelled()).map_err(|e| e.to_string())?;
        self.complete_live2d_load(&ticket, rig)
    }

    /// Installs an already-decoded `LoadedLive2DRig` into both GPU slot and UI metadata.
    pub(super) fn install_live2d_rig(&self, rig: LoadedLive2DRig) -> Result<String, String> {
        let summary = format!(
            "{} ({} 层 · {}×{})",
            rig.manifest.display_name,
            rig.manifest.parts.len(),
            rig.manifest.canvas_width.round() as u32,
            rig.manifest.canvas_height.round() as u32
        );
        let ui_meta = Live2DUiMeta::from_rig(&rig);
        let runtime_meta = Live2DRigRuntimeMeta::from_rig(&rig);
        let source_path = rig
            .source_path
            .canonicalize()
            .unwrap_or_else(|_| rig.source_path.clone());
        let model_name = rig.manifest.display_name.clone();
        let (bones, skeleton) = super::bones2d::load(&source_path, &rig.manifest.parts);
        let mut skeleton = if skeleton.bones.is_empty()
            && !skeleton.evaluation.generic()
            && bones.is_empty()
            && rig.manifest.parts.iter().any(|p| {
                matches!(p.id.as_str(), "arm_L" | "arm_R")
                    || avatar_core::live2d::motion::classify_hand_part(&p.id).is_some()
            }) {
            avatar_core::live2d::skeleton2d::generate_arm_skeleton(&rig.manifest)
        } else {
            skeleton
        };
        let layer_tree = std::sync::Arc::new(super::node_animation::load(
            &source_path,
            avatar_core::live2d::layer_tree::import_from_manifest(&rig.manifest, &skeleton),
            &skeleton,
        ));
        avatar_core::live2d::layer_tree::sync_tree_skeleton_bindings(&layer_tree, &mut skeleton);
        let skeleton_pose =
            std::sync::Arc::new(avatar_animation::skeleton2d::evaluate_ik(&skeleton));

        let mut scene = self.scene.lock().map_err(|e| e.to_string())?;
        let mut slot = self.live2d_slot.lock().map_err(|e| e.to_string())?;
        let mut meta = self.live2d_meta.lock().map_err(|e| e.to_string())?;
        {
            slot.revision = slot.revision.wrapping_add(1).max(1);
            slot.runtime_meta = Some(runtime_meta);
            slot.source_path = Some(source_path);
            slot.pending_rig = Some(rig);
        }
        *meta = ui_meta;
        drop(meta);
        drop(slot);
        {
            scene.hidden_layers.clear();
            scene.live2d.model_name = model_name;
            scene.live2d.layer_tree = layer_tree;
            scene.live2d.layer_tree_revision = 0;
            scene.live2d.node_animation = Default::default();
            scene.live2d.bones = std::sync::Arc::new(bones);
            scene.live2d.legacy_bone_revision = 0;
            scene.live2d.bone_pose.clear();
            scene.live2d.skeleton = std::sync::Arc::new(skeleton);
            scene.live2d.skeleton_revision = 0;
            scene.live2d.skeleton_authored = skeleton_pose.clone();
            scene.live2d.skeleton_driven = skeleton_pose.clone();
            scene.live2d.skeleton_pose = skeleton_pose;
            scene.live2d.model_revision = scene.live2d.model_revision.wrapping_add(1);
            scene.live2d.input.reset_tracking();
            scene.live2d.pointer_active = false;
            self.clear_edit_history();
            scene.live2d.active_motion_index = 0;
            scene.live2d.motion_clock = [0.; 2];
            scene.live2d.motion_seek = None;
            scene.live2d.motion_loop_override = None;
            scene.live2d.manual_params = Default::default();
            scene.live2d.params = Default::default();
            let tree = scene.live2d.layer_tree.clone();
            tree.initialize_parameters(&mut scene.live2d.manual_params);
            tree.initialize_parameters(&mut scene.live2d.params);
            scene.live2d.active_expression = "default".into();
            scene.live2d.active_vowel = None;
            scene.live2d.elapsed_sec = 0.0;
            scene.live2d.hand_gesture_l = None;
            scene.live2d.hand_gesture_r = None;
            scene.live2d.active_fx.clear();
            scene.zoom = 0.95;
            scene.offset = [0.0, 0.0];
        }
        drop(scene);
        self.wake_gpu();
        Ok(summary)
    }

    /// Unloads the active Live2D rig and returns to an empty stage.
    pub fn unload_live2d_rig(&self) {
        let _generation = self.invalidate_live2d_loads();
        let Ok(mut scene) = self.scene.lock() else {
            return;
        };
        if let Ok(mut slot) = self.live2d_slot.lock() {
            slot.revision = slot.revision.wrapping_add(1).max(1);
            slot.runtime_meta = None;
            slot.source_path = None;
            slot.pending_rig = None;
        }
        if let Ok(mut meta) = self.live2d_meta.lock() {
            *meta = Live2DUiMeta::default();
        }
        {
            scene.hidden_layers.clear();
            scene.live2d.model_name.clear();
            scene.live2d.layer_tree = Default::default();
            scene.live2d.layer_tree_revision = 0;
            scene.live2d.node_animation = Default::default();
            scene.live2d.bones = Default::default();
            scene.live2d.legacy_bone_revision = 0;
            scene.live2d.bone_pose.clear();
            scene.live2d.skeleton = Default::default();
            scene.live2d.skeleton_revision = 0;
            scene.live2d.skeleton_authored = Default::default();
            scene.live2d.skeleton_driven = Default::default();
            scene.live2d.skeleton_pose = Default::default();
            scene.live2d.model_revision = scene.live2d.model_revision.wrapping_add(1);
            scene.live2d.input.reset_tracking();
            scene.live2d.pointer_active = false;
            self.clear_edit_history();
            scene.live2d.active_fx.clear();
            scene.live2d.manual_params = Default::default();
            scene.live2d.params = Default::default();
            scene.live2d.active_expression = "default".into();
            scene.live2d.active_vowel = None;
            scene.live2d.hand_gesture_l = None;
            scene.live2d.hand_gesture_r = None;
            scene.live2d.active_motion_index = 0;
            scene.live2d.motion_clock = [0.; 2];
            scene.live2d.motion_seek = None;
            scene.live2d.motion_loop_override = None;
            scene.zoom = 1.0;
            scene.offset = [0.0, 0.0];
        }
        drop(scene);
        drop(_generation);
        self.publish_events(PipelineTopic::RIG_CHANGED);
        self.wake_gpu();
    }

    pub fn active_rig_dir(&self) -> Option<PathBuf> {
        if let Ok(slot) = self.live2d_slot.lock()
            && let Some(path) = &slot.source_path
            && let Some(parent) = path.parent()
        {
            return Some(parent.to_path_buf());
        }
        avatar_asset::live2d::live2d_library_dir()
            .canonicalize()
            .or_else(|_| avatar_asset::live2d::application_models_dir().canonicalize())
            .ok()
    }
}
