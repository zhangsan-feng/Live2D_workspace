//! Common scene settings for desktop and external clients.
use super::AppController;
use crate::PipelineTopic;
use avatar_core::{BackgroundMode, DisplayMode, LightRig, RenderDimension};

impl AppController {
    pub fn set_dimension(&self, dimension: RenderDimension) {
        let mut paused = false;
        if let Ok(mut guard) = self.scene.lock() {
            if dimension != RenderDimension::Mode3D
                && let Some(m) = &mut guard.scene3d.motion
                && m.playback.playing()
            {
                m.playback.set_playing(false);
                paused = true;
            }
            if guard.dimension != dimension {
                self.invalidate_parameter_edit();
                guard.live2d.input.reset_tracking();
            }
            guard.dimension = dimension;
            guard.live2d.pointer_active = false;
            if dimension == RenderDimension::Mode3D && guard.background == BackgroundMode::WhiteGrid
            {
                guard.background = BackgroundMode::StudioDark;
            }
        }
        self.publish_events(&[
            PipelineTopic::Scene,
            PipelineTopic::Tracking,
            PipelineTopic::PoseActivity,
            PipelineTopic::Parameters,
        ]);
        if paused {
            self.publish_events(&[PipelineTopic::Timeline3D]);
        }
        self.wake_gpu();
    }

    pub fn set_display_mode(&self, mode: DisplayMode) {
        if let Ok(mut guard) = self.scene.lock() {
            guard.set_display_mode(mode);
        }
        self.publish_events(&[PipelineTopic::Scene]);
        self.wake_gpu();
    }

    pub fn set_background_mode(&self, mode: BackgroundMode) {
        if let Ok(mut guard) = self.scene.lock() {
            guard.background = mode;
            guard.display_mode = match mode {
                BackgroundMode::ChromaGreen => DisplayMode::Broadcast,
                BackgroundMode::Transparent => DisplayMode::DesktopPet,
                BackgroundMode::WhiteGrid | BackgroundMode::StudioDark => DisplayMode::Studio,
            };
        }
        self.publish_events(&[PipelineTopic::Scene]);
        self.wake_gpu();
    }

    pub fn set_light_rig(&self, rig: LightRig) {
        if let Ok(mut guard) = self.scene.lock() {
            guard.lights = rig;
        }
        self.publish_events(&[PipelineTopic::Scene]);
        self.wake_gpu();
    }

    pub fn toggle_lighting(&self) -> bool {
        let res = if let Ok(mut guard) = self.scene.lock() {
            guard.lights.enabled = !guard.lights.enabled;
            guard.lights.enabled
        } else {
            true
        };
        self.publish_events(&[PipelineTopic::Scene]);
        self.wake_gpu();
        res
    }

    pub fn rotate_key_light(&self, azimuth_rad: f32) {
        if let Ok(mut guard) = self.scene.lock() {
            guard.lights.set_key_azimuth(azimuth_rad);
        }
        self.publish_events(&[PipelineTopic::Scene]);
        self.wake_gpu();
    }

    pub fn toggle_physics(&self) -> bool {
        let res = if let Ok(mut guard) = self.scene.lock() {
            guard.enable_physics = !guard.enable_physics;
            guard.live2d.physics.enabled = guard.enable_physics;
            guard.enable_physics
        } else {
            true
        };
        self.publish_events(&[PipelineTopic::Scene, PipelineTopic::Physics]);
        self.wake_gpu();
        res
    }

    pub fn toggle_idle(&self) -> bool {
        let res = if let Ok(mut guard) = self.scene.lock() {
            guard.auto_idle = !guard.auto_idle;
            guard.auto_idle
        } else {
            true
        };
        self.publish_events(&[PipelineTopic::Scene]);
        self.wake_gpu();
        res
    }

    pub fn toggle_layer(&self, layer_id: &str) -> bool {
        let res = if let Ok(mut guard) = self.scene.lock() {
            let before = super::edit_history::AuthoringState::capture(&guard);
            let visible = guard.toggle_layer_visibility(layer_id);
            if let Some(nid) = guard.live2d.layer_tree.find_by_part(layer_id) {
                let tree = std::sync::Arc::make_mut(&mut guard.live2d.layer_tree);
                if let Some(node) = tree.node_mut(nid) {
                    node.visible = visible;
                }
                guard.live2d.layer_tree_revision = guard.live2d.layer_tree_revision.wrapping_add(1);
            }
            guard.live2d.layer_revision = guard.live2d.layer_revision.wrapping_add(1);
            self.record_authoring_edit(before, &guard, None);
            visible
        } else {
            true
        };
        self.publish_events(&[PipelineTopic::Layers]);
        self.wake_gpu();
        res
    }

    pub fn is_layer_visible(&self, layer_id: &str) -> bool {
        self.scene
            .lock()
            .is_ok_and(|scene| scene.is_layer_visible(layer_id))
    }
}
