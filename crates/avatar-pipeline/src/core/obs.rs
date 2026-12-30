//! Unified OBS broadcast output channel commands and snapshots supporting both 2D and 3D.
use super::AppController;
use crate::PipelineTopic;
use avatar_core::{ChannelOutputSource, ObsBackdropMode, ObsChannelState, RenderDimension};
use avatar_render_engine::NshGpuBridge;
use avatar_render_pipeline::{AvatarRenderPipeline, RenderSurfaceMode};
use std::sync::Arc;

impl AppController {
    /// Current runtime configuration of the OBS broadcast output channel.
    pub fn obs_channel(&self) -> ObsChannelState {
        self.scene
            .lock()
            .map(|s| s.obs_channel)
            .unwrap_or_default()
    }

    /// Resolved render dimension currently targeted by the OBS broadcast channel.
    pub fn obs_effective_dimension(&self) -> RenderDimension {
        self.scene
            .lock()
            .map(|s| s.obs_channel.source.resolved_dimension(s.dimension))
            .unwrap_or(RenderDimension::Mode2D)
    }

    /// Whether the currently targeted OBS channel source has loaded content ready to render.
    /// Returns `(has_content, gpu_ready, dimension)`.
    pub fn obs_content_status(&self) -> (bool, bool, RenderDimension) {
        let (dim, has_3d) = self
            .scene
            .lock()
            .map(|s| {
                let d = s.obs_channel.source.resolved_dimension(s.dimension);
                let visible_3d = s.scene3d.objects.iter().any(|o| o.visible);
                (d, visible_3d)
            })
            .unwrap_or((RenderDimension::Mode2D, false));
        match dim {
            RenderDimension::Mode2D => {
                let loaded = self.has_live2d_rig();
                let ready = loaded && self.live2d_gpu_ready();
                (loaded, ready, dim)
            }
            RenderDimension::Mode3D => (has_3d, has_3d, dim),
        }
    }

    /// Replaces the OBS channel state atomically; notifies `ObsOutput` only on actual change.
    pub fn update_obs_channel(&self, next: ObsChannelState) -> bool {
        let next = next.validated();
        let changed = self.scene.lock().is_ok_and(|mut scene| {
            if scene.obs_channel == next {
                return false;
            }
            scene.obs_channel = next;
            true
        });
        if changed {
            self.publish_events(&[PipelineTopic::ObsOutput]);
            self.wake_gpu();
        }
        changed
    }

    pub fn set_obs_active(&self, active: bool) -> bool {
        let mut next = self.obs_channel();
        next.active = active;
        self.update_obs_channel(next)
    }

    pub fn set_obs_output_source(&self, source: ChannelOutputSource) -> bool {
        let mut next = self.obs_channel();
        next.source = source;
        self.update_obs_channel(next)
    }

    pub fn set_obs_backdrop(&self, backdrop: ObsBackdropMode) -> bool {
        let mut next = self.obs_channel();
        next.backdrop = backdrop;
        self.update_obs_channel(next)
    }

    pub fn set_obs_resolution(&self, width: u32, height: u32) -> bool {
        let mut next = self.obs_channel();
        next.width = width;
        next.height = height;
        self.update_obs_channel(next)
    }

    /// Creates a dedicated clean OBS broadcast `nsh-gpu` renderer sharing the unified scene.
    pub fn build_obs_gpu_renderer(&self) -> NshGpuBridge<AvatarRenderPipeline> {
        let pipeline = AvatarRenderPipeline::new_with_live2d(
            Arc::clone(&self.scene),
            Arc::clone(&self.live2d_slot),
        )
        .with_surface_mode(RenderSurfaceMode::ObsBroadcast)
        .with_stepper(self.build_shared_stepper(RenderSurfaceMode::ObsBroadcast))
        .with_timeline_finished({
            let events = Arc::clone(&self.events);
            Box::new(move || events.publish(&[PipelineTopic::Timeline3D]))
        });

        NshGpuBridge::with_metrics(pipeline, Arc::clone(&self.obs_gpu_metrics))
    }
}
