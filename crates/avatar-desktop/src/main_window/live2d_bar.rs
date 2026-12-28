//! Non-blocking `rig.json` import and background loading helpers for the 2D Live2D workspace.

use std::path::PathBuf;

use avatar_asset::live2d::{
    application_models_dir, live2d_library_dir, load_live2d_rig_cancellable,
};
use nsh_core::{
    file_dialog::{FileFilter, OpenDialog},
    prelude::*,
};

use super::WorkbenchSignals;
use crate::{
    background_task::BlockingTask,
    core::{AppController, Live2DCameraPreset},
};

/// Loads a `rig.json` package on a background worker thread and updates UI signals on completion.
pub fn load_rig_async(controller: AppController, ui: WorkbenchSignals, path: PathBuf) {
    load_rig_with_preferences(controller, ui, path, None);
}

pub(super) fn load_rig_with_preferences(
    controller: AppController,
    ui: WorkbenchSignals,
    path: PathBuf,
    restore: Option<(crate::core::session::Live2DPreferences, Live2DCameraPreset)>,
) {
    let path = path.canonicalize().unwrap_or(path);
    let path_key = SharedString::from(path.to_string_lossy().into_owned());
    if ui.live2d_loading.get() && ui.live2d_pending_path.get() == path_key {
        return;
    }
    if ui.live2d_active_path.get() == path_key {
        if ui.live2d_loading.get() {
            super::live2d_switch::cancel(ui);
            controller.cancel_live2d_load();
            ui.live2d_status
                .set(SharedString::from(controller.live2d_meta().display_name));
        }
        return;
    }
    let request = super::live2d_switch::begin(ui, path_key.clone());
    let ticket = controller.begin_live2d_load();
    let worker_ticket = ticket.clone();
    log::info!("Live2D load request {request}: {}", path.display());
    let started = std::time::Instant::now();
    let file_hint = path
        .parent()
        .and_then(|p| p.parent())
        .and_then(|p| p.file_name())
        .or_else(|| path.file_name())
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| "Live2D".to_owned());
    ui.live2d_status
        .set(SharedString::from(format!("正在加载 {file_hint}…")));

    spawn(async move {
        let result = BlockingTask::spawn(move || {
            load_live2d_rig_cancellable(&path, || worker_ticket.cancelled())
        })
        .await;
        if !super::live2d_switch::is_current(ui, request) {
            log::debug!("Discarded obsolete Live2D load request {request}");
            return;
        }
        super::live2d_switch::finish(ui);
        let result = result
            .map_err(|e| e.to_string())
            .and_then(|rig| controller.complete_live2d_load(&ticket, rig));
        match result {
            Ok(summary) => {
                log::info!(
                    "Live2D loaded request {request}: {summary}; elapsed={:?}",
                    started.elapsed()
                );
                avatar_core::logging::log_memory("Live2D loaded");
                let active = controller
                    .session_scene()
                    .rig_path
                    .map(|p| avatar_asset::live2d::resolve_live2d_reference(&p))
                    .map(|p| p.canonicalize().unwrap_or(p))
                    .map(|p| SharedString::from(p.to_string_lossy().into_owned()))
                    .unwrap_or(path_key);
                ui.live2d_active_path.set(active);
                ui.live2d_uploading.set(true);
                ui.live2d_status.set(SharedString::from(summary));
                ui.live2d_camera_preset.set(Live2DCameraPreset::FullBody);
                ui.live2d_zoom_pct.set(95);
                ui.live2d_motion_idx.set(0);
                ui.live2d_hand_r.set(0);
                ui.live2d_hand_l.set(0);
                ui.live2d_expr.set(SharedString::from("default"));
                ui.live2d_vowel.set(SharedString::from("REST"));
                if let Some((saved, preset)) = restore {
                    controller.restore_live2d_preferences(&saved);
                    super::session::sync_live2d_ui(ui, &controller.session_scene().live2d);
                    ui.live2d_camera_preset.set(preset);
                }
                ui.live2d_fx_rev.update(|n| *n = n.wrapping_add(1));
                ui.live2d_revision.update(|n| *n = n.wrapping_add(1));
                ui.layer_revision.update(|n| *n = n.wrapping_add(1));
            }
            Err(err) => {
                log::error!("Live2D load request {request} failed: {path_key}: {err}");
                ui.live2d_status
                    .set(SharedString::from(format!("加载失败：{err}")));
            }
        }
    });
}

/// Opens a native file dialog to pick a `rig.json` file.
pub fn import_live2d_dialog(controller: AppController, ui: WorkbenchSignals) {
    let mut dialog = OpenDialog::files()
        .title("导入 Live2D 角色 (rig.json)")
        .multiple(false)
        .filter(FileFilter::new("Live2D Rig / Pack 清单", ["json"]));

    if let Ok(library) = live2d_library_dir().canonicalize() {
        dialog = dialog.directory(library);
    } else if let Ok(models) = application_models_dir().canonicalize() {
        dialog = dialog.directory(models);
    }

    let pick = pick_paths(dialog);
    spawn(async move {
        match pick.await {
            Ok(Some(paths)) => {
                if let Some(path) = paths.into_iter().next() {
                    load_rig_async(controller, ui, path);
                }
            }
            Ok(None) => {}
            Err(err) => {
                log::warn!("Live2D file dialog failed: {err}");
                ui.live2d_status
                    .set(SharedString::from(format!("文件选择失败：{err}")));
            }
        }
    });
}
