//! Top-level render pipeline orchestrator implementing `avatar_render_engine::StageRenderer`.

use std::{
    path::PathBuf,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

use avatar_asset::live2d::{LoadedLive2DRig, load_live2d_rig_from_path};
use avatar_core::{
    Live2DDeformState, Live2DFrameOutput, Live2DInputOwner, Live2DParams, Live2DSceneState,
    Live2DTrackingMode, ObsBackdropMode, RenderDimension, SceneState,
    live2d::{HeadRangeConfig, MotionClip, PhysicsChainSpec, manifest::HairPhysicsTuning},
};
use avatar_render_engine::{
    ACTIVE_FRAME_INTERVAL, EngineContext, FrameSurface, StageRenderer, wgpu,
};

use crate::{
    lighting::pack_light_rig,
    pipeline_2d::{
        frame_pacing::{FrameActivity, FramePacing, PointerInput},
        live2d::Live2DRenderer,
        transition::CharacterTransition,
    },
    pipeline_3d::Pipeline3D,
    post::clear_color_for_scene,
};

/// Thread-safe handle shared between the GUI thread and NSH's dedicated GPU render thread.
pub type SharedSceneHandle = Arc<Mutex<SceneState>>;

/// Lightweight animation/physics metadata extracted from a loaded rig (no pixel buffers).
#[derive(Debug, Clone)]
pub struct Live2DRigRuntimeMeta {
    pub physics: Option<Vec<PhysicsChainSpec>>,
    pub physics_fps: Option<f32>,
    pub hair_physics: HairPhysicsTuning,
    pub head_range: Option<HeadRangeConfig>,
    pub yaw_limit: f32,
    pub motions: Vec<MotionClip>,
}

impl Live2DRigRuntimeMeta {
    pub fn from_rig(rig: &LoadedLive2DRig) -> Self {
        Self {
            physics: rig.manifest.physics.clone(),
            physics_fps: rig.manifest.physics_fps,
            hair_physics: rig.manifest.render.hair_physics,
            head_range: rig.manifest.head_range,
            yaw_limit: rig.manifest.yaw_limit,
            motions: rig.manifest.motions.clone(),
        }
    }
}

/// Hot-swappable CPU Live2D rig slot shared between GUI asset loading and the GPU render thread.
///
/// `pending_rig` is consumed (`take()`) on GPU upload so uncompressed RGBA8 pixel buffers
/// (hundreds of MB on 300+ layer characters) are immediately freed from CPU RAM.
#[derive(Default)]
pub struct Live2DRigSlot {
    pub revision: u64,
    /// Latest revision whose GPU resources have been installed.
    pub uploaded_revision: u64,
    pub runtime_meta: Option<Live2DRigRuntimeMeta>,
    pub source_path: Option<PathBuf>,
    pub pending_rig: Option<LoadedLive2DRig>,
}

pub type SharedLive2DRigHandle = Arc<Mutex<Live2DRigSlot>>;

/// Optional per-frame simulation callback injected by `avatar-pipeline` (e.g., `PhysicsWorld`).
pub type SimulationStepper = Box<dyn FnMut(f32, &mut SceneState) + Send>;

/// How an `AvatarRenderPipeline` instance presents the shared scene to its surface.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum RenderSurfaceMode {
    /// Full Studio editor viewport (2D/3D switching, procedural grid/checkerboard, wireframe, pan/zoom).
    #[default]
    Studio,
    /// Universal transparent desktop-pet output surface: renders either 2D Live2D or
    /// 3D-to-2D clean transparent output according to `pet_output_source` with true `alpha = 0` clear.
    TransparentPet,
    /// Embedded live 3D-to-2D Render Preview viewport inside the 3D Render Properties panel.
    Preview3D2D,
    /// Clean dedicated OBS broadcast output surface supporting both 2D Live2D and 3D-to-2D
    /// with transparent (`alpha = 0`) or chroma-green backdrop and zero editor chrome.
    ObsBroadcast,
}

impl RenderSurfaceMode {
    fn drives_live2d(
        self,
        owner: Live2DInputOwner,
        workspace_dim: RenderDimension,
        pet_dim: RenderDimension,
    ) -> bool {
        match (self, owner) {
            (Self::Studio, Live2DInputOwner::Studio) => workspace_dim == RenderDimension::Mode2D,
            // When the desktop pet outputs 3D-to-2D, Studio retains 2D Live2D ownership.
            (Self::Studio, Live2DInputOwner::DesktopPet) => {
                workspace_dim == RenderDimension::Mode2D && pet_dim != RenderDimension::Mode2D
            }
            (Self::TransparentPet, Live2DInputOwner::DesktopPet) => {
                pet_dim == RenderDimension::Mode2D
            }
            // OBS mirrors the live character without stealing ownership, and only steps 2D
            // simulation when neither Studio nor an active 2D pet is currently driving 2D.
            (Self::ObsBroadcast, owner) => {
                let studio_drives_2d = workspace_dim == RenderDimension::Mode2D
                    && (owner == Live2DInputOwner::Studio || pet_dim != RenderDimension::Mode2D);
                let pet_drives_2d =
                    owner == Live2DInputOwner::DesktopPet && pet_dim == RenderDimension::Mode2D;
                !studio_drives_2d && !pet_drives_2d
            }
            _ => false,
        }
    }

    /// The passive Studio viewport displays editable parameters while the 2D pet owns live motion.
    /// OBS always broadcasts the live evaluated parameters.
    fn live2d_preview(
        self,
        state: &Live2DSceneState,
        workspace_dim: RenderDimension,
        pet_dim: RenderDimension,
    ) -> (Live2DParams, f32, bool) {
        if self == Self::ObsBroadcast {
            return (state.params.clone(), state.elapsed_sec, false);
        }
        let drives = self.drives_live2d(state.input_owner, workspace_dim, pet_dim);
        if drives {
            (state.params.clone(), state.elapsed_sec, false)
        } else {
            (state.manual_params.clone(), 0.0, true)
        }
    }
}

/// Coordinates texture sync, 2D/3D render passes, smart frame pacing, and per-frame scene evaluation.
pub struct AvatarRenderPipeline {
    scene: SharedSceneHandle,
    live2d_slot: SharedLive2DRigHandle,
    surface_mode: RenderSurfaceMode,
    live2d_loaded_rev: u64,
    character_transition: CharacterTransition,
    live2d_source_path: Option<PathBuf>,
    live2d_deformer: Option<Live2DDeformState>,
    live2d_frame: Live2DFrameOutput,
    live2d_renderer: Option<Live2DRenderer>,
    last_eval_params: Option<Live2DParams>,
    last_passive_preview: bool,
    last_eval_layer_rev: u64,
    last_eval_head9axis: bool,
    last_eval_rig_rev: u64,
    last_bones: Arc<avatar_core::live2d::bones::BoneRig>,
    last_bone_pose: avatar_core::live2d::bones::BonePose,
    last_skeleton: Arc<avatar_core::live2d::skeleton2d::SkeletonRig>,
    last_skeleton_pose: Arc<avatar_core::live2d::skeleton2d::SkeletonPose>,
    frame_pacing: FramePacing,
    next_interval: Option<Duration>,
    pipeline_3d: Option<Pipeline3D>,
    frame_waker: Option<Arc<dyn Fn() + Send + Sync>>,
    stepper: Option<SimulationStepper>,
    timeline_finished: Option<Box<dyn Fn() + Send>>,
}

impl AvatarRenderPipeline {
    pub fn new_with_live2d(scene: SharedSceneHandle, live2d_slot: SharedLive2DRigHandle) -> Self {
        Self {
            scene,
            live2d_slot,
            surface_mode: RenderSurfaceMode::Studio,
            live2d_loaded_rev: 0,
            character_transition: CharacterTransition::default(),
            live2d_source_path: None,
            live2d_deformer: None,
            live2d_frame: Live2DFrameOutput::default(),
            live2d_renderer: None,
            last_eval_params: None,
            last_passive_preview: false,
            last_eval_layer_rev: u64::MAX,
            last_eval_head9axis: true,
            last_eval_rig_rev: 0,
            last_bones: Default::default(),
            last_bone_pose: Default::default(),
            last_skeleton: Default::default(),
            last_skeleton_pose: Default::default(),
            frame_pacing: FramePacing::new(Instant::now()),
            next_interval: Some(ACTIVE_FRAME_INTERVAL),
            pipeline_3d: None,
            frame_waker: None,
            stepper: None,
            timeline_finished: None,
        }
    }

    /// Attaches a per-frame simulation hook (such as `avatar-physics`) without violating DAG layering.
    pub fn with_stepper(mut self, stepper: SimulationStepper) -> Self {
        self.stepper = Some(stepper);
        self
    }

    pub fn with_timeline_finished(mut self, callback: Box<dyn Fn() + Send>) -> Self {
        self.timeline_finished = Some(callback);
        self
    }

    /// Configures whether this renderer drives the Studio viewport or a native transparent pet window.
    pub fn with_surface_mode(mut self, mode: RenderSurfaceMode) -> Self {
        self.surface_mode = mode;
        self
    }

    fn sync_live2d_rig(&mut self, ctx: &EngineContext<'_>, format: wgpu::TextureFormat) {
        let format_changed = self
            .live2d_renderer
            .as_ref()
            .is_some_and(|r| r.target_format() != format);

        let pending = {
            let Ok(mut guard) = self.live2d_slot.lock() else {
                return;
            };
            if guard.revision != self.live2d_loaded_rev {
                self.live2d_loaded_rev = guard.revision;
                self.live2d_source_path = guard.source_path.clone();
                Some(guard.pending_rig.take())
            } else {
                None
            }
        };

        if let Some(rig_opt) = pending {
            self.last_eval_params = None;
            // A native GPU surface can be recreated after a window/layout change.
            // The prior renderer consumed the decoded texture data, but the model
            // reference still exists. Restore it from disk rather than interpreting
            // the consumed slot as a user-requested unload.
            let rig_opt = rig_opt.or_else(|| {
                let path = self.live2d_source_path.as_ref()?;
                match load_live2d_rig_from_path(path) {
                    Ok(rig) => Some(rig),
                    Err(err) => {
                        log::error!(
                            "Failed to restore Live2D GPU resources from {}: {err}",
                            path.display()
                        );
                        None
                    }
                }
            });
            if let Some(mut rig) = rig_opt {
                let mut deformer = Live2DDeformState::new(rig.manifest);
                let mut renderer = if format_changed || self.live2d_renderer.is_none() {
                    Live2DRenderer::new(ctx, format)
                } else {
                    self.live2d_renderer.take().unwrap()
                };
                renderer.upload_rig_consuming(
                    ctx,
                    &mut rig.textures,
                    deformer.static_indices(),
                    deformer.static_wire_indices(),
                );
                // CPU index buffers are now on GPU; free CPU copies.
                deformer.release_cpu_indices();
                self.live2d_deformer = Some(deformer);
                self.live2d_renderer = Some(renderer);
            } else {
                self.live2d_deformer = None;
                self.live2d_renderer = None;
                self.live2d_frame = Live2DFrameOutput::default();
            }
            self.character_transition.start();
            if let Ok(mut slot) = self.live2d_slot.lock()
                && slot.revision == self.live2d_loaded_rev
                && (slot.source_path.is_none() || self.live2d_renderer.is_some())
            {
                slot.uploaded_revision = self.live2d_loaded_rev;
            }
        } else if format_changed
            && let Some(path) = self.live2d_source_path.as_ref()
            && let Ok(mut rig) = load_live2d_rig_from_path(path)
        {
            let mut deformer = Live2DDeformState::new(rig.manifest);
            let mut renderer = Live2DRenderer::new(ctx, format);
            renderer.upload_rig_consuming(
                ctx,
                &mut rig.textures,
                deformer.static_indices(),
                deformer.static_wire_indices(),
            );
            deformer.release_cpu_indices();
            self.live2d_deformer = Some(deformer);
            self.live2d_renderer = Some(renderer);
        }
    }
}

impl StageRenderer for AvatarRenderPipeline {
    fn set_frame_waker(&mut self, wake: Arc<dyn Fn() + Send + Sync>) {
        self.frame_waker = Some(wake);
        self.pipeline_3d = None;
    }

    fn prepare(&mut self, _ctx: &EngineContext<'_>) {}

    fn frame_interval(&self) -> Option<Duration> {
        self.next_interval
    }

    fn render(
        &mut self,
        ctx: &EngineContext<'_>,
        encoder: &mut wgpu::CommandEncoder,
        surface: &FrameSurface<'_>,
        dt_secs: f32,
    ) {
        let Ok(mut guard) = self.scene.lock() else {
            return;
        };

        let is_pet = self.surface_mode == RenderSurfaceMode::TransparentPet;
        let is_obs = self.surface_mode == RenderSurfaceMode::ObsBroadcast;
        let is_preview_3d = self.surface_mode == RenderSurfaceMode::Preview3D2D;
        let workspace_dim = guard.dimension;
        let pet_dim = guard.pet_output_source.resolved_dimension(workspace_dim);
        let obs_dim = guard.obs_channel.source.resolved_dimension(workspace_dim);
        let obs_backdrop = guard.obs_channel.backdrop;
        let pet_active = guard.live2d.input_owner == Live2DInputOwner::DesktopPet;
        let dimension = if is_pet {
            pet_dim
        } else if is_obs {
            obs_dim
        } else if is_preview_3d {
            RenderDimension::Mode3D
        } else {
            workspace_dim
        };
        if dimension == RenderDimension::Mode2D
            && self
                .surface_mode
                .drives_live2d(guard.live2d.input_owner, workspace_dim, pet_dim)
        {
            let enable_idle = guard.auto_idle;
            guard.params.step_idle(dt_secs, enable_idle);
            if let Some(stepper) = self.stepper.as_mut() {
                stepper(dt_secs, &mut guard);
            }
        }

        let mut timeline_finished = false;
        let drives_3d_timeline = dimension == RenderDimension::Mode3D
            && match self.surface_mode {
                RenderSurfaceMode::Studio => true,
                RenderSurfaceMode::TransparentPet => workspace_dim != RenderDimension::Mode3D,
                RenderSurfaceMode::ObsBroadcast => {
                    workspace_dim != RenderDimension::Mode3D
                        && !(pet_active && pet_dim == RenderDimension::Mode3D)
                }
                RenderSurfaceMode::Preview3D2D => false,
            };
        if drives_3d_timeline {
            let was_playing = guard
                .scene3d
                .motion
                .as_ref()
                .is_some_and(|m| m.playback.playing());
            if was_playing && let Some(stepper) = self.stepper.as_mut() {
                stepper(dt_secs, &mut guard);
            }
            timeline_finished = was_playing
                && !guard
                    .scene3d
                    .motion
                    .as_ref()
                    .is_some_and(|m| m.playback.playing());
        }
        let obs_clear = match obs_backdrop {
            ObsBackdropMode::Transparent => wgpu::Color::TRANSPARENT,
            ObsBackdropMode::ChromaGreen => wgpu::Color {
                r: 0.0,
                g: 0.69,
                b: 0.25,
                a: 1.0,
            },
        };
        let clear = if is_pet {
            wgpu::Color::TRANSPARENT
        } else if is_obs {
            obs_clear
        } else {
            clear_color_for_scene(&guard)
        };
        // Mode 4 disables procedural grid/checkerboard for transparent output; Mode 3 is clean chroma green.
        let bg_mode = if is_pet {
            4
        } else if is_obs {
            match obs_backdrop {
                ObsBackdropMode::Transparent => 4,
                ObsBackdropMode::ChromaGreen => 3,
            }
        } else {
            guard.background.as_index()
        };
        let lights = pack_light_rig(&guard.lights);

        match dimension {
            RenderDimension::Mode2D => {
                let (zoom, offset) = if is_pet || is_obs {
                    (0.96, [0.0, 0.0])
                } else {
                    (guard.zoom, guard.offset)
                };
                let (live2d_params, elapsed_sec, passive_preview) =
                    self.surface_mode
                        .live2d_preview(&guard.live2d, workspace_dim, pet_dim);
                let head9axis = guard.live2d.head9axis_enabled;
                let show_wireframe = !is_pet && !is_obs && guard.live2d.show_wireframe;
                let layer_rev = guard.live2d.layer_revision;
                let bones = guard.live2d.bones.clone();
                let skeleton = guard.live2d.skeleton.clone();
                let skeleton_authored = guard.live2d.skeleton_authored.clone();
                let skeleton_pose = if passive_preview {
                    skeleton_authored.clone()
                } else {
                    guard.live2d.skeleton_pose.clone()
                };
                let bone_pose = if passive_preview {
                    Default::default()
                } else {
                    guard.live2d.bone_pose.clone()
                };
                let ambient_tint = compute_live2d_ambient_tint(&guard);
                let hidden_layers = guard.hidden_layers.clone();

                let pointer = match guard.live2d.tracking_mode {
                    Live2DTrackingMode::Cursor => PointerInput::Cursor(
                        guard
                            .live2d
                            .pointer_active
                            .then_some(guard.live2d.pointer_norm),
                    ),
                    Live2DTrackingMode::SystemInput => {
                        PointerInput::System(guard.live2d.input.system)
                    }
                    _ => PointerInput::Inactive,
                };
                let continuous = (guard.live2d.tracking_mode == Live2DTrackingMode::Pose
                    && guard.live2d.input.pose().is_some())
                    || (guard.live2d.tracking_mode == Live2DTrackingMode::Demo
                        && guard.live2d.motion_playing);
                // Physics must keep ticking even with breathing and blinking disabled.
                let gentle_idle =
                    guard.auto_idle || (guard.enable_physics && guard.live2d.physics.enabled);
                let manual_static = passive_preview
                    || (guard.live2d.tracking_mode == Live2DTrackingMode::Manual
                        && !guard.enable_physics);

                drop(guard);

                self.sync_live2d_rig(ctx, surface.format);
                let (zoom, offset, transitioning) = if passive_preview {
                    (zoom, offset, false)
                } else {
                    self.character_transition.sample(zoom, offset)
                };
                if let (Some(deformer), Some(renderer)) =
                    (self.live2d_deformer.as_mut(), self.live2d_renderer.as_mut())
                {
                    let params_changed = self
                        .last_eval_params
                        .as_ref()
                        .is_none_or(|prev| params_differ(prev, &live2d_params, 1e-4));
                    let significant_motion = self
                        .last_eval_params
                        .as_ref()
                        .is_none_or(|prev| params_differ(prev, &live2d_params, 0.04));
                    let deform_dirty = passive_preview != self.last_passive_preview
                        || !Arc::ptr_eq(&bones, &self.last_bones)
                        || bone_pose != self.last_bone_pose
                        || !Arc::ptr_eq(&skeleton, &self.last_skeleton)
                        || !Arc::ptr_eq(&skeleton_pose, &self.last_skeleton_pose)
                        || params_changed
                        || (!manual_static && deformer.has_time_animated_geometry())
                        || self.last_eval_layer_rev != layer_rev
                        || self.last_eval_head9axis != head9axis
                        || self.last_eval_rig_rev != self.live2d_loaded_rev;

                    if deform_dirty {
                        deformer.sync_shared_skeleton(&skeleton);
                        deformer.evaluate(
                            &live2d_params,
                            elapsed_sec,
                            head9axis,
                            &hidden_layers,
                            &mut self.live2d_frame,
                        );
                        deformer.apply_bone_skin(
                            &bones,
                            &bone_pose,
                            &skeleton,
                            &mut self.live2d_frame,
                        );
                        deformer.apply_shared_skeleton_with_authored(
                            &skeleton,
                            &skeleton_pose,
                            &skeleton_authored,
                            &mut self.live2d_frame,
                        );
                        self.last_bones = bones;
                        self.last_bone_pose = bone_pose;
                        self.last_skeleton = skeleton;
                        self.last_skeleton_pose = skeleton_pose;
                        self.last_eval_params = Some(live2d_params);
                        self.last_passive_preview = passive_preview;
                        self.last_eval_layer_rev = layer_rev;
                        self.last_eval_head9axis = head9axis;
                        self.last_eval_rig_rev = self.live2d_loaded_rev;
                    }
                    self.next_interval = if passive_preview {
                        None
                    } else {
                        self.frame_pacing.interval(
                            Instant::now(),
                            FrameActivity {
                                pointer,
                                continuous,
                                transitioning,
                                meaningful_motion: significant_motion,
                                idle_effects: gentle_idle
                                    || deformer.has_time_animated_geometry()
                                    || self.live2d_frame.draw_items.iter().any(|item| {
                                        item.opacity > 0.001
                                            && (item.led_glow > 0.001 || item.sparkle_boost > 0.001)
                                    }),
                                manual_static,
                            },
                        )
                    };

                    renderer.render(
                        ctx,
                        encoder,
                        surface,
                        clear,
                        bg_mode,
                        zoom,
                        offset,
                        elapsed_sec,
                        ambient_tint,
                        show_wireframe,
                        deform_dirty,
                        &self.live2d_frame,
                    );
                    return;
                }

                // Empty 2D scene: draw the same grid/checkerboard as a loaded character.
                self.next_interval = None;
                if self
                    .live2d_renderer
                    .as_ref()
                    .is_none_or(|r| r.target_format() != surface.format)
                {
                    self.live2d_renderer = Some(Live2DRenderer::new(ctx, surface.format));
                }
                if let Some(renderer) = self.live2d_renderer.as_mut() {
                    renderer.render(
                        ctx,
                        encoder,
                        surface,
                        clear,
                        bg_mode,
                        zoom,
                        offset,
                        elapsed_sec,
                        ambient_tint,
                        false,
                        false,
                        &Live2DFrameOutput::default(),
                    );
                }
            }
            RenderDimension::Mode3D => {
                // Only the main Studio advances time; the preview reads the same latest pose.
                self.next_interval = guard
                    .scene3d
                    .motion
                    .as_ref()
                    .is_some_and(|m| m.playback.playing())
                    .then_some(Duration::from_millis(33));
                // Meshes and motion clips are Arc-backed. Release the scene before GPU work.
                let scene = guard.scene3d.clone();
                let display_mode = guard.display_mode;
                drop(guard);
                if self
                    .pipeline_3d
                    .as_ref()
                    .is_none_or(|p| p.format() != surface.format)
                {
                    let mut pipeline = Pipeline3D::new(ctx, surface.format);
                    if let Some(wake) = &self.frame_waker {
                        pipeline.stream_materials(ctx, Arc::clone(wake));
                    }
                    self.pipeline_3d = Some(pipeline);
                }
                if let Some(p) = self.pipeline_3d.as_mut() {
                    let preview_clear = match scene.render_options.preview_backdrop {
                        avatar_core::scene3d::PreviewBackdrop3D::PaperLight => wgpu::Color {
                            r: 0.94,
                            g: 0.95,
                            b: 0.98,
                            a: 1.0,
                        },
                        avatar_core::scene3d::PreviewBackdrop3D::StudioDark => wgpu::Color {
                            r: 0.16,
                            g: 0.17,
                            b: 0.19,
                            a: 1.0,
                        },
                        avatar_core::scene3d::PreviewBackdrop3D::ChromaGreen => wgpu::Color {
                            r: 0.0,
                            g: 0.69,
                            b: 0.25,
                            a: 1.0,
                        },
                        avatar_core::scene3d::PreviewBackdrop3D::Transparent => {
                            wgpu::Color::TRANSPARENT
                        }
                    };
                    if is_pet {
                        // Universal transparent pet output: clean 3D-to-2D render with true alpha = 0 clear.
                        p.render_preview_2d(
                            ctx,
                            encoder,
                            surface,
                            wgpu::Color::TRANSPARENT,
                            &lights,
                            &scene,
                        );
                    } else if is_obs {
                        // Clean OBS broadcast output: 3D-to-2D with transparent or chroma-green backdrop.
                        p.render_preview_2d(ctx, encoder, surface, obs_clear, &lights, &scene);
                    } else if is_preview_3d {
                        p.render_preview_2d(ctx, encoder, surface, preview_clear, &lights, &scene);
                    } else {
                        let effective_clear = if scene.render_options.preview_2d_mode {
                            preview_clear
                        } else {
                            clear
                        };
                        p.render(
                            ctx,
                            encoder,
                            surface,
                            effective_clear,
                            &lights,
                            &scene,
                            display_mode,
                        );
                    }
                }
                if timeline_finished && let Some(callback) = &self.timeline_finished {
                    callback();
                }
            }
        }
    }
}

fn params_differ(a: &Live2DParams, b: &Live2DParams, eps: f32) -> bool {
    for (k, va) in a.iter() {
        if (va - b.get(k)).abs() > eps {
            return true;
        }
    }
    for (k, vb) in b.iter() {
        if (vb - a.get(k)).abs() > eps {
            return true;
        }
    }
    false
}

/// Computes a gentle scene-lighting tint so Live2D colors stay faithful while reflecting LightRig mood.
fn compute_live2d_ambient_tint(scene: &SceneState) -> [f32; 4] {
    if !scene.lights.enabled {
        return [1.0, 1.0, 1.0, 1.0];
    }
    let key = &scene.lights.key_light;
    let amb = &scene.lights.ambient;
    let mix_amt = 0.16f32;
    let r = 1.0 - mix_amt
        + mix_amt * (amb.color[0] * 0.45 + key.color[0] * 0.55) * key.intensity.clamp(0.5, 1.3);
    let g = 1.0 - mix_amt
        + mix_amt * (amb.color[1] * 0.45 + key.color[1] * 0.55) * key.intensity.clamp(0.5, 1.3);
    let b = 1.0 - mix_amt
        + mix_amt * (amb.color[2] * 0.45 + key.color[2] * 0.55) * key.intensity.clamp(0.5, 1.3);
    [
        r.clamp(0.75, 1.18),
        g.clamp(0.75, 1.18),
        b.clamp(0.75, 1.18),
        1.0,
    ]
}

#[cfg(test)]
mod ownership_tests {
    use super::*;

    #[test]
    fn studio_preview_is_static_while_pet_owns_animation() {
        let mut state = Live2DSceneState::default();
        state.manual_params.set("ParamAngleX", 3.0);
        state.params.set("ParamAngleX", 22.0);
        state.elapsed_sec = 1.5;
        let (studio, time, passive) = RenderSurfaceMode::Studio.live2d_preview(
            &state,
            RenderDimension::Mode2D,
            RenderDimension::Mode2D,
        );
        assert_eq!(studio.get("ParamAngleX"), 22.0);
        assert_eq!(time, 1.5);
        assert!(!passive);

        state.input_owner = Live2DInputOwner::DesktopPet;
        let (studio, time, passive) = RenderSurfaceMode::Studio.live2d_preview(
            &state,
            RenderDimension::Mode2D,
            RenderDimension::Mode2D,
        );
        assert_eq!(studio.get("ParamAngleX"), 3.0);
        assert_eq!(time, 0.0);
        assert!(passive);
        let (pet, _, passive) = RenderSurfaceMode::TransparentPet.live2d_preview(
            &state,
            RenderDimension::Mode2D,
            RenderDimension::Mode2D,
        );
        assert_eq!(pet.get("ParamAngleX"), 22.0);
        assert!(!passive);
        let (obs, _, obs_passive) = RenderSurfaceMode::ObsBroadcast.live2d_preview(
            &state,
            RenderDimension::Mode2D,
            RenderDimension::Mode2D,
        );
        assert_eq!(obs.get("ParamAngleX"), 22.0);
        assert!(!obs_passive);

        state.params.set("ParamAngleX", -20.0);
        assert_eq!(
            RenderSurfaceMode::Studio
                .live2d_preview(&state, RenderDimension::Mode2D, RenderDimension::Mode2D)
                .0
                .get("ParamAngleX"),
            3.0
        );
        state.input_owner = Live2DInputOwner::Studio;
        assert_eq!(
            RenderSurfaceMode::Studio
                .live2d_preview(&state, RenderDimension::Mode2D, RenderDimension::Mode2D)
                .0
                .get("ParamAngleX"),
            -20.0
        );
    }
}
