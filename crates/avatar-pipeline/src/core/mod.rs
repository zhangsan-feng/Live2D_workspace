//! Shared application pipeline kernel assembling `avatar-core`, `avatar-asset`, `avatar-physics`,
//! `avatar-render-engine`, and `avatar-render-pipeline` behind a thread-safe controller.

mod bones2d;
mod layer_tree;
mod local_warp;
mod local_warp_pose;
pub use local_warp::LocalWarpEdit;
pub use avatar_render_pipeline::warp_viewport::WarpViewportFrame;
mod node_animation;
pub use layer_tree::{LayerTreeEdit, LayerTreeSnapshot};
mod skeleton2d;
pub use skeleton2d::{SkeletonEdit, SkeletonEditorSnapshot};
mod camera;
pub use bones2d::BoneEdit;
mod edit_history;
mod input;
mod obs;
mod parameter_edits;
mod pose_activity;
pub use parameter_edits::ParameterEdit;
mod live2d_controls;
mod live2d_load;
pub mod motion_timeline;
pub use live2d_load::Live2DLoadTicket;
mod motion3d;
mod motion_edit3d;
pub use motion_edit3d::{BuiltinAction3D, IkInfo3D, MorphInfo3D};
mod rig_assets;
mod scene3d;
pub use motion3d::TimelineSnapshot3D;
pub use scene3d::{BoneInfo3D, MaterialInfo3D};
mod scene_settings;
pub mod session;

use crate::live2d_data::{Live2DLayerInfo, Live2DMotionInfo, Live2DTextureInfo, Live2DUiMeta};
use avatar_animation::AvatarAnimationRuntime;
use avatar_asset::live2d::{DiscoveredLive2DRig, discover_live2d_rigs};
use avatar_core::SceneState;
use avatar_render_engine::{GpuFrameMetrics, NshGpuBridge};
use avatar_render_pipeline::{
    AvatarRenderPipeline, Live2DRigSlot, RenderSurfaceMode, SharedLive2DRigHandle,
    SharedSceneHandle,
};
use std::{
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

struct SharedAnimationState {
    runtime: AvatarAnimationRuntime,
    last_step: Option<Instant>,
}

impl SharedAnimationState {
    fn new(live2d_slot: SharedLive2DRigHandle) -> Self {
        Self {
            runtime: AvatarAnimationRuntime::new(live2d_slot),
            last_step: None,
        }
    }

    fn step_once(&mut self, scene: &mut SceneState) {
        let now = Instant::now();
        if let Some(prev) = self.last_step {
            let elapsed = now.duration_since(prev);
            // Multiple viewports (e.g. Studio + Desktop Pet) share one simulation clock.
            if elapsed < Duration::from_millis(4) {
                return;
            }
            self.last_step = Some(now);
            let dt = elapsed.as_secs_f32().clamp(0.0, 0.1);
            self.runtime.step(dt, scene);
        } else {
            self.last_step = Some(now);
            self.runtime.step(1.0 / 60.0, scene);
        }
    }
}

/// Camera preset framing for 2D Live2D stage.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize, Default)]
pub enum Live2DCameraPreset {
    #[default]
    FullBody,
    UpperBody,
    FaceCloseUp,
}

/// Shared controller bridging operation sources and the dedicated `wgpu` render thread.
#[derive(Clone)]
pub struct AppController {
    scene: SharedSceneHandle,
    warp_viewport: avatar_render_pipeline::warp_viewport::SharedWarpViewport,
    animation: Arc<Mutex<SharedAnimationState>>,
    edit_history: Arc<Mutex<avatar_editor::external::EditHistory<edit_history::AuthoringState>>>,
    edit_sequence: Arc<std::sync::atomic::AtomicU64>,
    skeleton_edit_gate: Arc<Mutex<()>>,
    events: Arc<crate::event_bus::EventBus>,
    pose_watch_running: Arc<std::sync::atomic::AtomicBool>,
    live2d_slot: SharedLive2DRigHandle,
    live2d_loads: Arc<live2d_load::LoadGeneration>,
    live2d_meta: Arc<Mutex<Live2DUiMeta>>,
    gpu_metrics: Arc<GpuFrameMetrics>,
    pet_gpu_metrics: Arc<GpuFrameMetrics>,
    obs_gpu_metrics: Arc<GpuFrameMetrics>,
    discovered_rigs: Arc<Vec<DiscoveredLive2DRig>>,
}

impl Default for AppController {
    fn default() -> Self {
        Self::new()
    }
}

impl AppController {
    pub fn new() -> Self {
        let discovered_rigs = discover_live2d_rigs();
        log::info!("Discovered {} local Live2D rigs", discovered_rigs.len());
        avatar_core::logging::log_memory("model discovery");
        let live2d_slot = Arc::new(Mutex::new(Live2DRigSlot::default()));
        let animation = Arc::new(Mutex::new(SharedAnimationState::new(Arc::clone(
            &live2d_slot,
        ))));

        Self {
            scene: Arc::new(Mutex::new(SceneState::default())),
            warp_viewport: Default::default(),
            animation,
            edit_history: Default::default(),
            edit_sequence: Default::default(),
            skeleton_edit_gate: Default::default(),
            events: Default::default(),
            pose_watch_running: Default::default(),
            live2d_slot,
            live2d_loads: Arc::new(live2d_load::LoadGeneration::default()),
            live2d_meta: Arc::new(Mutex::new(Live2DUiMeta::default())),
            gpu_metrics: GpuFrameMetrics::new(),
            pet_gpu_metrics: GpuFrameMetrics::new(),
            obs_gpu_metrics: GpuFrameMetrics::new(),
            discovered_rigs: Arc::new(discovered_rigs),
        }
    }

    /// Subscribe to domain changes in this application's shared state.
    pub fn subscribe_events(&self, topics: &[crate::PipelineTopic]) -> crate::EventSubscription {
        self.events.subscribe(topics)
    }

    fn publish_events(&self, topics: &[crate::PipelineTopic]) {
        self.events.publish(topics);
    }

    pub fn wake_gpu(&self) {
        self.gpu_metrics.wake();
        self.pet_gpu_metrics.wake();
        self.obs_gpu_metrics.wake();
    }

    pub fn current_fps(&self) -> u32 {
        let paused_by_2d_pet = self.scene.lock().is_ok_and(|s| {
            s.dimension == avatar_core::RenderDimension::Mode2D
                && s.live2d.input_owner == avatar_core::Live2DInputOwner::DesktopPet
                && s.pet_output_source.resolved_dimension(s.dimension)
                    == avatar_core::RenderDimension::Mode2D
        });
        if paused_by_2d_pet {
            0
        } else {
            self.gpu_metrics.fps()
        }
    }

    pub fn has_live2d_rig(&self) -> bool {
        self.live2d_slot
            .lock()
            .is_ok_and(|slot| slot.source_path.is_some())
    }

    pub fn discovered_live2d_rigs(&self) -> &[DiscoveredLive2DRig] {
        &self.discovered_rigs
    }

    pub fn live2d_meta(&self) -> Live2DUiMeta {
        self.live2d_meta
            .lock()
            .map(|m| m.clone())
            .unwrap_or_default()
    }

    pub fn live2d_layers(&self) -> Vec<Live2DLayerInfo> {
        self.live2d_meta
            .lock()
            .map(|m| m.layers.clone())
            .unwrap_or_default()
    }

    pub fn live2d_textures(&self) -> Vec<Live2DTextureInfo> {
        self.live2d_meta
            .lock()
            .map(|m| m.textures.clone())
            .unwrap_or_default()
    }

    pub fn live2d_motions(&self) -> Vec<Live2DMotionInfo> {
        self.live2d_meta
            .lock()
            .map(|m| m.motions.clone())
            .unwrap_or_default()
    }

    fn build_shared_stepper(
        &self,
        surface_mode: RenderSurfaceMode,
    ) -> avatar_render_pipeline::orchestrator::SimulationStepper {
        let animation = Arc::clone(&self.animation);
        Box::new(move |_dt, scene| {
            let dim = match surface_mode {
                RenderSurfaceMode::Studio => scene.dimension,
                RenderSurfaceMode::TransparentPet => {
                    scene.pet_output_source.resolved_dimension(scene.dimension)
                }
                RenderSurfaceMode::ObsBroadcast => {
                    scene.obs_channel.source.resolved_dimension(scene.dimension)
                }
                RenderSurfaceMode::Preview3D2D => avatar_core::RenderDimension::Mode3D,
            };
            if dim == avatar_core::RenderDimension::Mode3D {
                avatar_animation::motion3d::step(&mut scene.scene3d);
                return;
            }
            if let Ok(mut guard) = animation.lock() {
                guard.step_once(scene);
            }
        })
    }

    /// Creates the `nsh-gpu` renderer bridged to `avatar-render-pipeline` and fixed-step `avatar-physics`.
    pub fn build_gpu_renderer(&self) -> NshGpuBridge<AvatarRenderPipeline> {
        let pipeline = AvatarRenderPipeline::new_with_live2d(
            Arc::clone(&self.scene),
            Arc::clone(&self.live2d_slot),
        )
        .with_surface_mode(RenderSurfaceMode::Studio)
        .with_warp_viewport(Arc::clone(&self.warp_viewport))
        .with_stepper(self.build_shared_stepper(RenderSurfaceMode::Studio))
        .with_timeline_finished({
            let events = Arc::clone(&self.events);
            Box::new(move || events.publish(&[crate::PipelineTopic::Timeline3D]))
        });

        NshGpuBridge::with_metrics(pipeline, Arc::clone(&self.gpu_metrics))
    }

    /// Creates a secondary `nsh-gpu` renderer for the embedded 3D-to-2D Render Preview panel.
    pub fn build_preview_3d_gpu_renderer(&self) -> NshGpuBridge<AvatarRenderPipeline> {
        let pipeline = AvatarRenderPipeline::new_with_live2d(
            Arc::clone(&self.scene),
            Arc::clone(&self.live2d_slot),
        )
        .with_surface_mode(RenderSurfaceMode::Preview3D2D);

        NshGpuBridge::with_shared_wake(pipeline, Arc::clone(&self.gpu_metrics))
    }

    /// Creates a transparent desktop-pet `nsh-gpu` renderer sharing the unified scene and animation state.
    pub fn build_pet_gpu_renderer(&self) -> NshGpuBridge<AvatarRenderPipeline> {
        let pipeline = AvatarRenderPipeline::new_with_live2d(
            Arc::clone(&self.scene),
            Arc::clone(&self.live2d_slot),
        )
        .with_surface_mode(RenderSurfaceMode::TransparentPet)
        .with_stepper(self.build_shared_stepper(RenderSurfaceMode::TransparentPet));

        NshGpuBridge::with_metrics(pipeline, Arc::clone(&self.pet_gpu_metrics))
    }
}
