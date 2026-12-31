//! Workbench subscriptions: domain state is shared; signals only mirror UI data.
use super::WorkbenchSignals;
use avatar_core::RenderDimension;
use avatar_pipeline::{AppController, PipelineTopic, PipelineTopic::*};
use nsh_core::prelude::*;

/// Each listener is scoped to the current NSH owner. Its mailbox is dropped
/// automatically when the owner's task is cancelled (e.g. window closure).
fn listen(
    controller: &AppController,
    topic: PipelineTopic,
    mut refresh: impl FnMut(&AppController) + 'static,
) {
    let mut subscription = controller.subscribe_events(&[topic]);
    let controller = controller.clone();
    spawn(async move {
        while subscription.changed().await.is_some() {
            refresh(&controller);
        }
    });
}

pub(super) fn subscribe(controller: &AppController, ui: WorkbenchSignals) {
    // One independent, coalesced mailbox and at most one background snapshot read.
    // The shared-tree panel and viewport never access the scene lock while rendering UI.
    let mut skeleton_events = controller.subscribe_events(&[Bones2D, Rig, Camera]);
    let skeleton_controller = controller.clone();
    spawn(async move {
        loop {
            let snap = if let Some(snap) = skeleton_controller.try_skeleton_editor_snapshot() {
                snap
            } else {
                let c = skeleton_controller.clone();
                crate::background_task::BlockingTask::spawn(move || c.skeleton_editor_snapshot())
                    .await
            };
            ui.skeleton_ui.present(snap);
            if skeleton_events.changed().await.is_none() {
                break;
            }
        }
    });
    listen(controller, Scene, move |c| {
        let scene = c.session_scene();
        ui.workspace.set(scene.dimension);
        ui.mode.set(scene.mode);
        ui.lighting_on.set(scene.lights.enabled);
        ui.physics_on.set(scene.physics_enabled);
        ui.idle_on.set(scene.idle);
        if scene.dimension == RenderDimension::Mode2D {
            ui.live2d_bg_mode.set(scene.background);
        }
    });
    listen(controller, Camera, move |c| {
        let zoom = (c.live2d_zoom() * 100.0).round() as i32;
        if ui.live2d_zoom_pct.get() != zoom {
            ui.live2d_zoom_pct.set(zoom);
        }
        ui.w3d.camera_rev.update(|n| *n = n.wrapping_add(1));
    });
    listen(controller, InputOwner, move |c| {
        let want_pet = c.desktop_pet_active();
        if want_pet && !ui.pet_open.get() {
            ui.open_pet_window(c);
        } else if !want_pet && ui.pet_open.get() {
            ui.close_pet_window();
        }
        ui.pet_output_source.set(c.pet_output_source());
        ui.live2d_param_rev.update(|n| *n = n.wrapping_add(1));
    });
    listen(controller, ObsOutput, move |c| {
        let prev = ui.obs_channel.get();
        let next = c.obs_channel();
        ui.obs_channel.set(next);
        if next.active && !ui.obs_open.get() {
            ui.open_obs_window(c);
        } else if !next.active && ui.obs_open.get() {
            crate::external::close_obs();
            ui.obs_open.set(false);
        } else if next.active && (prev.width != next.width || prev.height != next.height) {
            crate::external::resize_obs(next.width, next.height);
        }
    });
    listen(controller, Tracking, move |c| {
        ui.live2d_mode.set(c.tracking_mode());
        ui.natural_stand_strength.set(c.natural_stand_strength());
        ui.tracking_settings.set(c.tracking_settings());
    });
    listen(controller, PoseActivity, move |c| {
        let active = c.pose_active();
        if ui.pose_active.get() != active {
            ui.pose_active.set(active);
        }
    });
    let mut previous_effects = controller.parameter_selection().effects;
    listen(controller, Parameters, move |c| {
        let state = c.parameter_selection();
        let expression = SharedString::from(state.expression);
        let vowel = SharedString::from(state.vowel.unwrap_or_else(|| "REST".to_owned()));
        if ui.live2d_expr.get() != expression {
            ui.live2d_expr.set(expression);
        }
        if ui.live2d_vowel.get() != vowel {
            ui.live2d_vowel.set(vowel);
        }
        let hand_l = state.hand_l.unwrap_or(0);
        let hand_r = state.hand_r.unwrap_or(0);
        if ui.live2d_hand_l.get() != hand_l {
            ui.live2d_hand_l.set(hand_l);
        }
        if ui.live2d_hand_r.get() != hand_r {
            ui.live2d_hand_r.set(hand_r);
        }
        ui.live2d_param_rev.update(|n| *n = n.wrapping_add(1));
        if previous_effects != state.effects {
            previous_effects = state.effects;
            ui.live2d_fx_rev.update(|n| *n = n.wrapping_add(1));
        }
    });
    ui.w3d.timeline.set(controller.timeline_3d());
    listen(controller, Timeline3D, move |c| {
        let state = c.timeline_3d();
        if ui.w3d.timeline.get() != state {
            ui.w3d.timeline.set(state);
        }
    });
    listen(controller, Motion, move |c| {
        let state = c.live2d_preferences();
        ui.live2d_motion_idx.set(state.motion_index);
        ui.live2d_motion_playing.set(state.motion_playing);
        ui.live2d_motion_speed.set(state.motion_speed);
    });
    listen(controller, Physics, move |c| {
        ui.physics_revision.update(|n| *n = n.wrapping_add(1));
        let config = c.physics_config();
        ui.live2d_bust.set(config.bust_enabled);
        ui.live2d_breath.set(config.breath_enabled);
        ui.live2d_autoblink.set(config.auto_blink);
    });
    listen(controller, RenderOptions, move |c| {
        let state = c.live2d_preferences();
        ui.live2d_wireframe.set(state.wireframe);
        ui.live2d_head9axis.set(state.head9axis);
        ui.w3d.render_opts.set(c.render_options_3d());
    });
    listen(controller, Layers, move |_| {
        ui.layer_revision.update(|n| *n = n.wrapping_add(1));
    });
    listen(controller, Bones2D, move |_| {
        ui.bone_revision.update(|n| *n = n.wrapping_add(1));
    });
    listen(controller, Models3d, move |_| {
        ui.model_revision.update(|n| *n = n.wrapping_add(1));
    });
    listen(controller, Rig, move |c| {
        let path = c
            .session_scene()
            .rig_path
            .map(|p| avatar_asset::live2d::resolve_live2d_reference(&p))
            .map(|p| p.canonicalize().unwrap_or(p));
        let active = SharedString::from(
            path.as_ref()
                .map(|p| p.to_string_lossy().into_owned())
                .unwrap_or_default(),
        );
        // The local asynchronous loader owns the loading/error/transition signals.
        // Refresh the selection and status for a load initiated by another module.
        if ui.live2d_active_path.get() != active {
            ui.skeleton_ui.selected.set(0);
            ui.skeleton_ui.layer.set(0);
            ui.skeleton_ui
                .layer_filter
                .set(super::live2d_bones::SkeletonLayerFilter::All);
            ui.skeleton_ui.collider.set(0);
            ui.skeleton_ui.viewport.set(false);
            ui.skeleton_ui
                .mode
                .set(super::live2d_bones::SkeletonEditMode::Select);
            ui.live2d_active_path.set(active);
            if !ui.live2d_loading.get() {
                ui.live2d_uploading
                    .set(path.is_some() && !c.live2d_gpu_ready());
                let name = if path.is_some() {
                    c.live2d_meta().display_name
                } else {
                    "未加载角色".to_owned()
                };
                ui.live2d_status.set(SharedString::from(name));
            }
        }
        ui.layer_selected_node.set(0);
        ui.layer_expanded_nodes
            .set(std::collections::BTreeSet::from([0]));
        ui.layer_multi_selected
            .set(std::collections::BTreeSet::new());
        ui.layer_multi_mode.set(false);
        ui.layer_drag_node.set(None);
        ui.layer_show_archive.set(false);
        ui.layer_open_features
            .set(std::collections::BTreeSet::from([
                super::live2d_layers_tab::LayerFeature::General,
            ]));
        ui.mesh_keyform_mode.set(false);
        ui.warp_selection.set(String::new());
        ui.warp_editor.reset();
        ui.live2d_revision.update(|n| *n = n.wrapping_add(1));
    });
}
