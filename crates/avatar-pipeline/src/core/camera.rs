//! Camera and viewport commands shared by 2D/3D clients.
use super::{AppController, Live2DCameraPreset};
use crate::PipelineTopic;
use avatar_core::RenderDimension;

impl AppController {
    pub fn live2d_zoom(&self) -> f32 {
        self.scene.lock().map(|scene| scene.zoom).unwrap_or(1.0)
    }

    pub fn set_live2d_camera_preset(&self, preset: Live2DCameraPreset) -> f32 {
        let zoom = if let Ok(mut guard) = self.scene.lock() {
            match preset {
                Live2DCameraPreset::FullBody => {
                    guard.zoom = 0.95;
                    guard.offset = [0.0, 0.0];
                }
                Live2DCameraPreset::UpperBody => {
                    guard.zoom = 1.85;
                    guard.offset = [0.0, -0.52];
                }
                Live2DCameraPreset::FaceCloseUp => {
                    guard.zoom = 3.1;
                    guard.offset = [0.0, -1.35];
                }
            }
            guard.zoom
        } else {
            1.0
        };
        self.publish_events(&[PipelineTopic::Camera]);
        self.wake_gpu();
        zoom
    }

    pub fn center_camera_2d(&self) -> f32 {
        let zoom = if let Ok(mut guard) = self.scene.lock() {
            guard.zoom = 0.95;
            guard.offset = [0.0, 0.0];
            guard.zoom
        } else {
            0.95
        };
        self.publish_events(&[PipelineTopic::Camera]);
        self.wake_gpu();
        zoom
    }

    pub fn pan_2d(&self, dx: f32, dy: f32) {
        if let Ok(mut guard) = self.scene.lock()
            && guard.dimension == RenderDimension::Mode2D
        {
            guard.offset[0] = (guard.offset[0] + dx).clamp(-2.5, 2.5);
            guard.offset[1] = (guard.offset[1] + dy).clamp(-2.5, 2.5);
        }
        self.publish_events(&[PipelineTopic::Camera]);
        self.wake_gpu();
    }

    pub fn nudge_zoom(&self, steps: f32) -> f32 {
        let res = if let Ok(mut guard) = self.scene.lock() {
            if guard.dimension == RenderDimension::Mode3D {
                let cam = guard.scene3d.active_camera_mut();
                cam.zoom_steps(steps);
                cam.distance
            } else {
                let next = (guard.zoom + steps * 0.1).clamp(0.4, 4.0);
                guard.zoom = next;
                next
            }
        } else {
            1.0
        };
        self.publish_events(&[PipelineTopic::Camera]);
        self.wake_gpu();
        res
    }

    pub fn reset_camera_and_pose(&self) {
        if let Ok(mut guard) = self.scene.lock() {
            if guard.dimension == RenderDimension::Mode3D {
                guard.scene3d.frame_all();
            } else {
                guard.zoom = 0.95;
                guard.offset = [0.0, 0.0];
                guard.params.head_angle_x = 0.0;
                guard.params.head_angle_y = 0.0;
                guard.params.head_angle_z = 0.0;
                guard.params.mouth_open_y = 0.12;
                let before = super::edit_history::AuthoringState::capture(&guard);
                guard.live2d.manual_params = avatar_core::Live2DParams::default();
                guard.live2d.active_expression = "default".to_owned();
                guard.live2d.active_vowel = None;
                guard.live2d.active_fx.clear();
                guard.live2d.hand_gesture_l = None;
                guard.live2d.hand_gesture_r = None;
                guard.hidden_layers.clear();
                let tree = guard.live2d.layer_tree.clone();
                tree.initialize_parameters(&mut guard.live2d.manual_params);
                self.record_authoring_edit(before, &guard, None);
            }
        }
        self.publish_events(&[
            PipelineTopic::Camera,
            PipelineTopic::Parameters,
            PipelineTopic::Layers,
        ]);
        self.wake_gpu();
    }
}
