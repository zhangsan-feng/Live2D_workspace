//! Connect persistence to the live workbench, async asset loading and window lifecycle.

use nsh_core::{element::desktop, prelude::*};
use std::{cell::RefCell, rc::Rc, time::Duration};

use super::{
    super::{WorkbenchSignals, live2d_bar, workspace_3d::core::OutlinerItem},
    core::{self, DesktopSession, LayoutPreferences},
};
use crate::{
    background_task::BlockingTask,
    core::{
        AppController,
        session::{Live2DPreferences, ModelReference, ScenePreferences},
    },
};

pub(in crate::main_window) fn sync_live2d_ui(ui: WorkbenchSignals, saved: &Live2DPreferences) {
    ui.live2d_zoom_pct.set((saved.zoom * 100.0).round() as i32);
    ui.live2d_mode.set(saved.tracking_mode);
    ui.natural_stand_strength.set(avatar_core::live2d::params::NaturalStandMotion::validated_strength(saved.natural_stand.strength));
    ui.tracking_settings
        .set(saved.tracking_settings.validated());
    ui.live2d_wireframe.set(saved.wireframe);
    ui.live2d_head9axis.set(saved.head9axis);
    ui.live2d_bust.set(saved.physics.bust_enabled);
    ui.live2d_breath.set(saved.physics.breath_enabled);
    ui.live2d_autoblink.set(saved.physics.auto_blink);
    ui.live2d_motion_idx.set(saved.motion_index);
    ui.live2d_motion_playing.set(saved.motion_playing);
    ui.live2d_motion_speed.set(saved.motion_speed);
    ui.live2d_expr
        .set(SharedString::from(saved.expression.clone()));
    ui.live2d_vowel.set(SharedString::from(
        saved.vowel.as_deref().unwrap_or("REST").to_owned(),
    ));
    ui.live2d_hand_l.set(saved.hand_l.unwrap_or(0));
    ui.live2d_hand_r.set(saved.hand_r.unwrap_or(0));
    ui.live2d_param_rev.update(|n| *n = n.wrapping_add(1));
    ui.live2d_fx_rev.update(|n| *n = n.wrapping_add(1));
    ui.layer_revision.update(|n| *n = n.wrapping_add(1));
}

fn apply_ui(ui: WorkbenchSignals, layout: &LayoutPreferences, scene: &ScenePreferences) {
    ui.workspace.set(scene.dimension);
    ui.mode.set(layout.mode);
    ui.show_work_menu.set(layout.show_work_menu);
    ui.face_tracking.set(layout.face_tracking);
    ui.page_2d.set(layout.page_2d);
    ui.page_3d.set(layout.page_3d);
    ui.live2d_bg_mode.set(layout.background_2d);
    ui.live2d_library_open.set(layout.library_open);
    ui.live2d_inspector_tab.set(layout.inspector_tab.unified());
    ui.live2d_camera_preset.set(layout.camera_preset);
    ui.light_angle_deg.set(layout.light_angle_deg);
    ui.live2d_show_textures.set(layout.show_textures);
    ui.live2d_expanded_groups
        .set(layout.expanded_groups.clone());
    ui.lighting_on.set(scene.lights.enabled);
    ui.physics_on.set(scene.physics_enabled);
    ui.idle_on.set(scene.idle);
    ui.w3d.ortho_view.set(scene.camera_3d.orthographic);
    ui.w3d.view_label.set(SharedString::from(
        if scene.camera_3d.orthographic {
            "用户正交"
        } else {
            "用户透视"
        },
    ));
    sync_live2d_ui(ui, &scene.live2d);
}

fn capture_layout(ui: WorkbenchSignals) -> LayoutPreferences {
    LayoutPreferences {
        show_work_menu: ui.show_work_menu.get(),
        face_tracking: ui.face_tracking.get(),
        page_2d: ui.page_2d.get(),
        page_3d: ui.page_3d.get(),
        mode: ui.mode.get(),
        background_2d: ui.live2d_bg_mode.get(),
        library_open: ui.live2d_library_open.get(),
        inspector_tab: ui.live2d_inspector_tab.get(),
        camera_preset: ui.live2d_camera_preset.get(),
        light_angle_deg: ui.light_angle_deg.get(),
        show_textures: ui.live2d_show_textures.get(),
        expanded_groups: ui.live2d_expanded_groups.get(),
        settings_open: ui.settings_open.get(),
        settings_placement: ui.settings_placement.get(),
        settings_category: ui.settings_category.get(),
    }
}

fn restore_models(controller: AppController, ui: WorkbenchSignals, models: Vec<ModelReference>) {
    if models.is_empty() {
        return;
    }
    ui.restoring_models.set(true);
    ui.import_status
        .set(SharedString::from("正在恢复 3D 模型…"));
    spawn(async move {
        let mut count = 0;
        let mut errors = Vec::new();
        for reference in models {
            let path = reference.path.clone();
            let result =
                BlockingTask::spawn(move || avatar_asset::model3d::load_model(&path)).await;
            match result
                .and_then(|model| controller.install_restored_model(reference.clone(), model))
            {
                Ok(()) => {
                    count += 1;
                    if let Some(sel) = controller.selected_model_3d() {
                        ui.w3d.selected.set(OutlinerItem::Model(sel));
                    }
                    ui.model_revision.update(|n| *n = n.wrapping_add(1));
                }
                Err(error) => {
                    log::warn!(
                        "Failed to restore 3D model {}: {error}",
                        reference.path.display()
                    );
                    errors.push(format!("{}: {error}", reference.path.display()));
                }
            }
        }
        ui.import_status
            .set(SharedString::from(if errors.is_empty() {
                format!("已恢复 {count} 个模型")
            } else {
                format!("已恢复 {count} 个模型，失败：{}", errors.join("; "))
            }));
        ui.restoring_models.set(false);
    });
}

pub(in crate::main_window) fn restore_and_autosave(
    controller: AppController,
    ui: WorkbenchSignals,
) {
    let path = core::path();
    let mut can_save = true;
    let saved = match core::read(&path) {
        Ok(saved) => {
            log::info!("Desktop session read: {}", path.display());
            saved
        }
        Err(e) => {
            log::warn!("Could not read Desktop session {}: {e}", path.display());
            // Preserve malformed/unsupported files instead of silently overwriting them.
            let stamp = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_nanos();
            let backup = path.with_extension(format!("invalid-{stamp}.json"));
            if let Err(backup_error) = std::fs::copy(&path, &backup) {
                log::warn!("Could not preserve invalid Desktop session: {backup_error}");
                can_save = false;
            }
            None
        }
    };
    let window = desktop::current_window();
    if let Some(saved) = &saved {
        controller.restore_scene_preferences(&saved.scene);
        apply_ui(ui, &saved.layout, &controller.session_scene());
        if let Some(placement) = saved.window {
            let window = window.clone();
            set_timeout(Duration::from_millis(70), move || {
                window.set_placement(placement)
            });
        }
        if let Some(path) = &saved.scene.rig_path {
            live2d_bar::load_rig_with_preferences(
                controller.clone(),
                ui,
                avatar_asset::live2d::resolve_live2d_reference(path),
                Some((saved.scene.live2d.clone(), saved.layout.camera_preset)),
            );
        }
        restore_models(controller.clone(), ui, saved.scene.models_3d.clone());
        if saved.layout.settings_open {
            let settings_ctrl = controller.clone();
            set_timeout(Duration::from_millis(150), move || {
                crate::settings_window::open(settings_ctrl, ui);
            });
        }
    } else if let Some(first) = controller.discovered_live2d_rigs().first() {
        // First launch only: choose a discovered real character, not a synthetic fallback.
        live2d_bar::load_rig_async(controller.clone(), ui, first.rig_path.clone());
    }
    let last = Rc::new(RefCell::new(saved));
    let save_window = window.clone();
    let save = Rc::new(move || {
        if !can_save {
            return;
        }
        let mut snapshot = DesktopSession::default();
        snapshot.window = save_window
            .state()
            .map(|s| s.placement)
            .or_else(|| last.borrow().as_ref().and_then(|s| s.window));
        snapshot.layout = capture_layout(ui);
        snapshot.scene = controller.session_scene();
        // A window can be closed during restoration. Keep the outstanding asset
        // references and saved pose while still recording the latest window/layout.
        if let Some(previous) = last.borrow().as_ref() {
            if ui.restoring_models.get() {
                snapshot.scene.models_3d = previous.scene.models_3d.clone();
            }
            if ui.live2d_loading.get() && snapshot.scene.rig_path.is_none() {
                snapshot.scene.rig_path = previous.scene.rig_path.clone();
                snapshot.scene.live2d = previous.scene.live2d.clone();
            }
        }
        if ui.live2d_loading.get() && snapshot.scene.rig_path.is_none() {
            let pending = ui.live2d_pending_path.get();
            if !pending.is_empty() {
                snapshot.scene.rig_path = Some(avatar_asset::live2d::portable_live2d_reference(
                    std::path::Path::new(pending.as_ref()),
                ));
            }
        }
        if last.borrow().as_ref() == Some(&snapshot) {
            return;
        }
        match core::write(&path, &snapshot) {
            Ok(()) => {
                log::debug!("Desktop session saved: {}", path.display());
                *last.borrow_mut() = Some(snapshot);
            }
            Err(e) => log::warn!("Could not save Desktop session {}: {e}", path.display()),
        }
    });
    let periodic = save.clone();
    let _timer = set_interval(Duration::from_millis(750), move || periodic());
    let close_window = window.clone();
    window.on_close_press(move |_| {
        save();
        close_window.close();
    });
}
