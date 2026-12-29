//! Serializable editor state, excluding animation frames, model geometry and GPU resources.

use std::path::PathBuf;

use avatar_core::{
    BackgroundMode, DisplayMode, LightRig, Live2DParams, Live2DPhysicsConfig, Live2DTrackingMode,
    RenderDimension, SceneState,
    scene3d::{Model3D, OrbitCamera},
};
use serde::{Deserialize, Serialize};

use super::AppController;
use crate::PipelineTopic;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ModelReference {
    pub path: PathBuf,
    pub visible: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Live2DPreferences {
    pub zoom: f32,
    pub offset: [f32; 2],
    pub tracking_mode: Live2DTrackingMode,
    pub tracking_settings: avatar_core::input::TrackingSettings,
    pub manual_params: Live2DParams,
    pub physics: Live2DPhysicsConfig,
    pub expression: String,
    pub vowel: Option<String>,
    pub motion_index: usize,
    pub motion_playing: bool,
    pub motion_speed: f32,
    pub wireframe: bool,
    pub head9axis: bool,
    pub hand_l: Option<usize>,
    pub hand_r: Option<usize>,
    pub effects: Vec<String>,
    pub hidden_layers: Vec<String>,
}

impl Default for Live2DPreferences {
    fn default() -> Self {
        Self::capture(&SceneState::default())
    }
}

impl Live2DPreferences {
    fn capture(scene: &SceneState) -> Self {
        let l = &scene.live2d;
        Self {
            zoom: scene.zoom,
            offset: scene.offset,
            tracking_mode: l.tracking_mode,
            tracking_settings: l.tracking_settings,
            manual_params: l.manual_params.clone(),
            physics: l.physics.clone(),
            expression: l.active_expression.clone(),
            vowel: l.active_vowel.clone(),
            motion_index: l.active_motion_index,
            motion_playing: l.motion_playing,
            motion_speed: l.motion_speed,
            wireframe: l.show_wireframe,
            head9axis: l.head9axis_enabled,
            hand_l: l.hand_gesture_l,
            hand_r: l.hand_gesture_r,
            effects: l.active_fx.clone(),
            hidden_layers: scene.hidden_layers.clone(),
        }
    }

    fn apply(&self, scene: &mut SceneState, motion_count: usize) {
        scene.zoom = finite(self.zoom, 1.0).clamp(0.4, 4.5);
        scene.offset = self.offset.map(|v| finite(v, 0.0).clamp(-2.5, 2.5));
        scene.hidden_layers = self.hidden_layers.clone();
        let l = &mut scene.live2d;
        l.tracking_mode = self.tracking_mode;
        l.tracking_settings = self.tracking_settings.validated();
        l.input.reset_tracking();
        l.manual_params = Live2DParams::default();
        for (id, value) in self.manual_params.iter() {
            l.manual_params.set(id, value);
        }
        l.params = l.manual_params.clone();
        l.physics = self.physics.clone();
        let defaults = Live2DPhysicsConfig::default();
        l.physics.head_rebound = finite(l.physics.head_rebound, defaults.head_rebound).clamp(0., 1.);
        l.physics.body_rebound = finite(l.physics.body_rebound, defaults.body_rebound).clamp(0., 1.);
        l.physics.limb_rebound = finite(l.physics.limb_rebound, defaults.limb_rebound).clamp(0., 1.);
        l.active_expression = self.expression.clone();
        l.active_vowel = self.vowel.clone();
        l.active_motion_index = self.motion_index.min(motion_count.saturating_sub(1));
        l.motion_playing = self.motion_playing;
        l.motion_speed = finite(self.motion_speed, 1.0).clamp(0.1, 4.0);
        l.show_wireframe = self.wireframe;
        l.head9axis_enabled = self.head9axis;
        l.hand_gesture_l = self.hand_l.map(|v| v.min(4));
        l.hand_gesture_r = self.hand_r.map(|v| v.min(4));
        l.active_fx = self.effects.clone();
        l.layer_revision = l.layer_revision.wrapping_add(1);
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ScenePreferences {
    pub dimension: RenderDimension,
    pub mode: DisplayMode,
    pub background: BackgroundMode,
    pub lights: LightRig,
    pub idle: bool,
    pub physics_enabled: bool,
    pub rig_path: Option<PathBuf>,
    pub live2d: Live2DPreferences,
    pub camera_3d: OrbitCamera,
    pub models_3d: Vec<ModelReference>,
}

impl Default for ScenePreferences {
    fn default() -> Self {
        Self::capture(&SceneState::default(), None)
    }
}

impl ScenePreferences {
    fn capture(scene: &SceneState, rig_path: Option<PathBuf>) -> Self {
        Self {
            dimension: scene.dimension,
            mode: scene.display_mode,
            background: scene.background,
            lights: scene.lights.clone(),
            idle: scene.auto_idle,
            physics_enabled: scene.enable_physics,
            rig_path,
            live2d: Live2DPreferences::capture(scene),
            camera_3d: scene.scene3d.camera,
            models_3d: scene
                .scene3d
                .objects
                .iter()
                .filter_map(|obj| {
                    Some(ModelReference {
                        path: obj.source_path.clone()?,
                        visible: obj.visible,
                    })
                })
                .collect(),
        }
    }
}

fn finite(value: f32, fallback: f32) -> f32 {
    if value.is_finite() { value } else { fallback }
}

impl AppController {
    pub fn operation_snapshot(&self) -> Option<(ScenePreferences, Live2DParams, u64, bool)> {
        let scene = self.scene.lock().ok()?;
        let path = self
            .live2d_slot
            .lock()
            .ok()?
            .source_path
            .clone()
            .map(|path| avatar_asset::live2d::portable_live2d_reference(&path));
        Some((
            ScenePreferences::capture(&scene, path),
            scene.live2d.params.clone(),
            scene.live2d.model_revision,
            scene.live2d.input.pose().is_some(),
        ))
    }

    /// Lightweight editor snapshot without model paths or evaluated frame data.
    pub fn live2d_preferences(&self) -> Live2DPreferences {
        self.scene
            .lock()
            .map(|scene| Live2DPreferences::capture(&scene))
            .unwrap_or_default()
    }

    pub fn session_scene(&self) -> ScenePreferences {
        let Ok(scene) = self.scene.lock() else {
            return ScenePreferences::default();
        };
        let path = self
            .live2d_slot
            .lock()
            .ok()
            .and_then(|slot| slot.source_path.clone())
            .map(|path| avatar_asset::live2d::portable_live2d_reference(&path));
        ScenePreferences::capture(&scene, path)
    }

    pub fn restore_scene_preferences(&self, saved: &ScenePreferences) {
        let motion_count = self.live2d_meta().motions.len();
        if let Ok(mut scene) = self.scene.lock() {
            scene.dimension = saved.dimension;
            scene.display_mode = saved.mode;
            scene.background = saved.background;
            scene.lights = saved.lights.clone();
            scene.auto_idle = saved.idle;
            scene.enable_physics = saved.physics_enabled;
            saved.live2d.apply(&mut scene, motion_count);
            self.clear_parameter_history();
            let c = saved.camera_3d;
            let mut camera = OrbitCamera::default();
            if c.target.iter().all(|v| v.is_finite()) {
                camera.target = c.target;
            }
            camera.yaw = finite(c.yaw, camera.yaw);
            camera.pitch = finite(c.pitch, camera.pitch).clamp(-1.569, 1.569);
            camera.distance = finite(c.distance, camera.distance).clamp(0.005, 1e8);
            camera.orthographic = c.orthographic;
            scene.scene3d.camera = camera;
        }
        self.publish_events(&[PipelineTopic::Scene]);
        self.publish_events(PipelineTopic::LIVE2D);
        self.wake_gpu();
    }

    pub fn restore_live2d_preferences(&self, saved: &Live2DPreferences) {
        let motion_count = self.live2d_meta().motions.len();
        if let Ok(mut scene) = self.scene.lock() {
            saved.apply(&mut scene, motion_count);
            self.clear_parameter_history();
        }
        self.publish_events(PipelineTopic::LIVE2D);
        self.wake_gpu();
    }

    /// Restore assets without automatically reframing the saved 3D viewport.
    pub fn install_restored_model(
        &self,
        reference: ModelReference,
        model: Model3D,
    ) -> Result<(), String> {
        let mut scene = self.scene.lock().map_err(|e| e.to_string())?;
        let camera = scene.scene3d.camera;
        scene.scene3d.insert(model)?;
        let object = scene.scene3d.objects.last_mut().expect("inserted model");
        object.source_path = Some(reference.path);
        object.visible = reference.visible;
        scene.scene3d.camera = camera;
        drop(scene);
        self.publish_events(&[PipelineTopic::Models3d]);
        self.wake_gpu();
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use avatar_core::scene3d::MeshVertex3D;

    #[test]
    fn restores_user_pose_and_independent_camera_and_model_visibility() {
        let controller = AppController::new();
        let mut saved = ScenePreferences::default();
        saved.dimension = RenderDimension::Mode3D;
        saved.live2d.zoom = 2.25;
        saved.live2d.offset = [0.2, -0.5];
        saved.live2d.tracking_mode = Live2DTrackingMode::Manual;
        saved.live2d.tracking_settings.mirror = true;
        saved.live2d.tracking_settings.pose_fps_limit = 30;
        saved.live2d.manual_params.set("ParamAngleX", 14.0);
        saved.live2d.physics.breath_enabled = false;
        saved.live2d.hidden_layers = vec!["hair".into()];
        saved.camera_3d.distance = 24.0;
        saved.camera_3d.orthographic = true;
        controller.restore_scene_preferences(&saved);

        let triangle = Model3D::new(
            "test".into(),
            [[0., 0., 0.], [1., 0., 0.], [0., 0., 1.]]
                .map(|position| MeshVertex3D {
                    position,
                    normal: [0., -1., 0.],
                    color: [1.; 3],
                    uv: [0.; 2],
                })
                .to_vec(),
        )
        .unwrap();
        let reference = ModelReference {
            path: "model.obj".into(),
            visible: false,
        };
        controller
            .install_restored_model(reference.clone(), triangle)
            .unwrap();
        saved.models_3d.push(reference);
        let restored = controller.session_scene();
        assert_eq!(restored, saved);
    }
}
