use super::AppController;
use crate::PipelineTopic;
use avatar_core::{
    Live2DInputOwner, Live2DTrackingMode, PetOutputSource, RenderDimension, input::SystemInput,
};
use std::collections::BTreeMap;

impl AppController {
    /// Runtime-only input/simulation ownership. Never part of a saved session.
    pub fn desktop_pet_active(&self) -> bool {
        self.scene
            .lock()
            .is_ok_and(|s| s.live2d.input_owner == Live2DInputOwner::DesktopPet)
    }

    /// Which scene source the universal transparent Desktop Pet renders.
    pub fn pet_output_source(&self) -> PetOutputSource {
        self.scene
            .lock()
            .map(|s| s.pet_output_source)
            .unwrap_or_default()
    }

    /// Selects the universal Desktop Pet output source (FollowWorkspace / Live2D / Scene3DAs2D).
    pub fn set_pet_output_source(&self, source: PetOutputSource) {
        let changed = self.scene.lock().is_ok_and(|mut scene| {
            if scene.pet_output_source == source {
                return false;
            }
            scene.pet_output_source = source;
            scene.live2d.pointer_active = false;
            true
        });
        if changed {
            self.publish_events(&[PipelineTopic::InputOwner, PipelineTopic::Scene]);
            self.wake_gpu();
        }
    }

    /// Resolved render dimension currently outputted by the Desktop Pet window.
    pub fn pet_effective_dimension(&self) -> RenderDimension {
        self.scene
            .lock()
            .map(|s| s.pet_output_source.resolved_dimension(s.dimension))
            .unwrap_or(RenderDimension::Mode2D)
    }

    /// Whether the currently targeted Desktop Pet source has a loaded character ready to render.
    /// Returns `(has_content, gpu_ready, dimension)`.
    pub fn pet_content_status(&self) -> (bool, bool, RenderDimension) {
        let (dim, has_3d) = self
            .scene
            .lock()
            .map(|s| {
                let d = s.pet_output_source.resolved_dimension(s.dimension);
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

    /// Hand off input and simulation in one scene transaction. Reset stale
    /// coordinates so a previously active surface cannot steer the new owner.
    pub fn set_desktop_pet_active(&self, active: bool) {
        let owner = if active {
            Live2DInputOwner::DesktopPet
        } else {
            Live2DInputOwner::Studio
        };
        let changed = self.scene.lock().is_ok_and(|mut scene| {
            if scene.live2d.input_owner == owner {
                return false;
            }
            scene.live2d.input_owner = owner;
            scene.live2d.pointer_active = false;
            scene.live2d.pointer_norm = [0.0; 2];
            scene.live2d.input.system = Default::default();
            true
        });
        if changed {
            self.gpu_metrics.set_fps(0);
            self.publish_events(&[PipelineTopic::InputOwner]);
            self.wake_gpu();
        }
    }

    fn wake_input_owner(&self, owner: Live2DInputOwner) {
        match owner {
            Live2DInputOwner::Studio => self.gpu_metrics.wake(),
            Live2DInputOwner::DesktopPet => self.pet_gpu_metrics.wake(),
        }
    }

    fn submit_pointer(&self, owner: Live2DInputOwner, nx: f32, ny: f32) {
        if !nx.is_finite() || !ny.is_finite() {
            return;
        }
        let next = [nx.clamp(-1.0, 1.0), ny.clamp(-1.0, 1.0)];
        let changed = self.scene.lock().is_ok_and(|mut scene| {
            let live = &mut scene.live2d;
            if live.input_owner != owner || live.tracking_mode != Live2DTrackingMode::Cursor {
                return false;
            }
            if live.pointer_active
                && live
                    .pointer_norm
                    .iter()
                    .zip(next)
                    .all(|(a, b)| (a - b).abs() <= 5e-4)
            {
                return false;
            }
            live.pointer_norm = next;
            live.pointer_active = true;
            true
        });
        if changed {
            self.wake_input_owner(owner);
        }
    }

    /// Studio-local pointer. Rejected while the desktop pet owns tracking.
    pub fn set_pointer_2d(&self, nx: f32, ny: f32) {
        self.submit_pointer(Live2DInputOwner::Studio, nx, ny);
    }

    /// Global mouse sampled by the attached pet, never by an inactive window.
    pub fn set_pet_pointer_2d(&self, nx: f32, ny: f32) {
        self.submit_pointer(Live2DInputOwner::DesktopPet, nx, ny);
    }

    pub fn clear_pointer_2d(&self) {
        let changed = self.scene.lock().is_ok_and(|mut scene| {
            if scene.live2d.input_owner != Live2DInputOwner::Studio || !scene.live2d.pointer_active
            {
                return false;
            }
            scene.live2d.pointer_active = false;
            true
        });
        if changed {
            self.wake_input_owner(Live2DInputOwner::Studio);
        }
    }

    pub fn tracking_mode(&self) -> Live2DTrackingMode {
        self.scene
            .lock()
            .map(|s| s.live2d.tracking_mode)
            .unwrap_or_default()
    }

    pub fn system_input_enabled(&self) -> bool {
        self.scene.lock().is_ok_and(|s| {
            s.dimension == RenderDimension::Mode2D
                && s.live2d.input_owner == Live2DInputOwner::Studio
                && s.live2d.tracking_mode == Live2DTrackingMode::SystemInput
        })
    }

    pub fn submit_system_input(&self, mut sample: SystemInput) {
        sample.pointer = sample
            .pointer
            .filter(|p| p.iter().all(|v| v.is_finite()))
            .map(|p| p.map(|v| v.clamp(-1.0, 1.0)));
        let changed = self.scene.lock().is_ok_and(|mut s| {
            if s.live2d.input_owner != Live2DInputOwner::Studio
                || s.live2d.tracking_mode != Live2DTrackingMode::SystemInput
            {
                return false;
            }
            let changed = s.live2d.input.system != sample;
            s.live2d.input.system = sample;
            changed
        });
        if changed {
            self.wake_input_owner(Live2DInputOwner::Studio);
        }
    }

    pub fn submit_pose(&self, params: BTreeMap<String, f32>) -> Result<(), String> {
        self.submit_pose_for_revision(None, params)
    }

    pub fn submit_pose_for_revision(
        &self,
        revision: Option<u64>,
        params: BTreeMap<String, f32>,
    ) -> Result<(), String> {
        let mut validated = BTreeMap::new();
        for (id, value) in params {
            let (id, value) = match avatar_core::live2d::map_vtube_hand(&id, value) {
                Some((canonical, value)) => (canonical.to_owned(), value),
                None => (id, value),
            };
            let def = avatar_core::live2d::param_def(&id)
                .ok_or_else(|| format!("Unknown parameter: {id}"))?;
            if !value.is_finite() || def.read_only_physics {
                return Err(format!("Invalid parameter: {id}"));
            }
            validated.insert(id, value.clamp(def.min, def.max));
        }
        let mut scene = self.scene.lock().map_err(|e| e.to_string())?;
        if revision.is_some_and(|r| r != scene.live2d.model_revision) {
            return Err("Stale model revision".into());
        }
        if scene.live2d.tracking_mode != Live2DTrackingMode::Pose {
            return Err("Select Pose tracking mode first".into());
        }
        let was_active = scene.live2d.input.pose().is_some();
        if validated.is_empty() {
            scene.live2d.input.clear_pose();
        } else {
            scene.live2d.input.set_pose(validated);
        }
        let active = scene.live2d.input.pose().is_some();
        let start_watch = active
            && !self
                .pose_watch_running
                .swap(true, std::sync::atomic::Ordering::AcqRel);
        drop(scene);
        if start_watch {
            self.start_pose_expiry_watch();
        }
        if was_active != active {
            self.publish_events(&[PipelineTopic::PoseActivity]);
        }
        self.wake_gpu();
        Ok(())
    }

    pub fn tracking_settings(&self) -> avatar_core::input::TrackingSettings {
        self.scene
            .lock()
            .map(|s| s.live2d.tracking_settings)
            .unwrap_or_default()
    }

    pub fn set_tracking_settings(&self, settings: avatar_core::input::TrackingSettings) {
        if let Ok(mut scene) = self.scene.lock() {
            scene.live2d.tracking_settings = settings.validated();
        }
        self.publish_events(&[PipelineTopic::Tracking]);
        self.wake_gpu();
    }

    pub fn calibrate_pose(&self) -> Result<(), String> {
        let mut scene = self.scene.lock().map_err(|e| e.to_string())?;
        let input = &mut scene.live2d.input;
        let pose = input
            .pose()
            .ok_or("No current tracking sample for calibration")?;
        let calibration: BTreeMap<_, _> = pose
            .iter()
            .filter(|(id, _)| avatar_tracking::is_calibration_channel(id))
            .map(|(id, v)| (id.clone(), *v))
            .collect();
        if calibration.is_empty() {
            return Err("No head, body or gaze channel available for calibration".into());
        }
        input.calibration = calibration;
        input.calibration_revision = input.calibration_revision.wrapping_add(1);
        drop(scene);
        self.publish_events(&[PipelineTopic::Tracking]);
        self.wake_gpu();
        Ok(())
    }

    pub fn reset_pose_calibration(&self) {
        if let Ok(mut scene) = self.scene.lock() {
            scene.live2d.input.calibration.clear();
            scene.live2d.input.calibration_revision =
                scene.live2d.input.calibration_revision.wrapping_add(1);
        }
        self.publish_events(&[PipelineTopic::Tracking]);
        self.wake_gpu();
    }

    pub fn evaluated_live2d_parameters(&self) -> avatar_core::Live2DParams {
        self.scene
            .lock()
            .map(|s| s.live2d.params.clone())
            .unwrap_or_default()
    }

    pub fn pose_active(&self) -> bool {
        self.scene
            .lock()
            .is_ok_and(|s| s.live2d.input.pose().is_some())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn pet_ownership_rejects_studio_mouse_and_returns_it_on_close() {
        let c = AppController::new();
        let other = c.clone();
        let mut events = c.subscribe_events(&[PipelineTopic::InputOwner]);
        c.set_pointer_2d(0.2, 0.3);
        other.set_pet_pointer_2d(-0.8, -0.9);
        assert_eq!(c.scene.lock().unwrap().live2d.pointer_norm, [0.2, 0.3]);

        other.set_desktop_pet_active(true);
        assert!(c.desktop_pet_active());
        assert!(events.try_take().contains(&PipelineTopic::InputOwner));
        assert!(!c.scene.lock().unwrap().live2d.pointer_active);
        other.set_pet_pointer_2d(0.6, -0.4);
        c.set_pointer_2d(-1.0, 1.0);
        c.clear_pointer_2d();
        c.submit_system_input(SystemInput {
            pointer: Some([1.0, 1.0]),
            ..Default::default()
        });
        {
            let mut scene = c.scene.lock().unwrap();
            assert_eq!(scene.live2d.pointer_norm, [0.6, -0.4]);
            assert!(scene.live2d.pointer_active);
            assert_eq!(scene.live2d.input.system, SystemInput::default());
            scene.live2d.manual_params.set("ParamAngleX", 3.0);
            scene.live2d.params.set("ParamAngleX", 20.0);
        }
        assert_eq!(c.get_studio_live2d_param("ParamAngleX"), 3.0);
        assert_eq!(c.get_live2d_param("ParamAngleX"), 20.0);
        assert!(events.try_take().is_empty());

        other.set_desktop_pet_active(false);
        assert!(events.try_take().contains(&PipelineTopic::InputOwner));
        other.set_pet_pointer_2d(1.0, 1.0);
        assert!(!c.scene.lock().unwrap().live2d.pointer_active);
        c.set_pointer_2d(-0.2, 0.1);
        assert_eq!(c.scene.lock().unwrap().live2d.pointer_norm, [-0.2, 0.1]);
    }

    #[test]
    fn hand_tracking_aliases_enter_the_shared_pose_as_canonical_channels() {
        let c = AppController::new();
        c.set_live2d_tracking_mode(Live2DTrackingMode::Pose);
        c.submit_pose([
            ("HandLeftFinger_2_Curl".into(), 0.7),
            ("HandRightOpen".into(), 0.25),
            ("HandRightAngleZ".into(), -45.0),
        ].into()).unwrap();
        let scene = c.scene.lock().unwrap();
        let pose = scene.live2d.input.pose().unwrap();
        assert_eq!(pose["ParamHandLFinger2Curl"], 0.7);
        assert_eq!(pose["ParamHandRSpread"], -0.5);
        assert_eq!(pose["ParamWristR"], -0.5);
        assert_eq!(pose.len(), 3);
    }

    #[test]
    fn calibration_is_session_local_and_switch_drops_raw_pose() {
        let c = AppController::new();
        c.set_live2d_tracking_mode(Live2DTrackingMode::Pose);
        assert!(c.calibrate_pose().is_err());
        c.submit_pose([("ParamAngleX".into(), 12.0), ("ParamEyeLOpen".into(), 0.8)].into())
            .unwrap();
        c.calibrate_pose().unwrap();
        {
            let s = c.scene.lock().unwrap();
            assert_eq!(s.live2d.input.calibration["ParamAngleX"], 12.0);
            assert!(!s.live2d.input.calibration.contains_key("ParamEyeLOpen"));
        }
        c.unload_live2d_rig();
        assert!(!c.pose_active());
        assert!(c.scene.lock().unwrap().live2d.input.calibration.is_empty());
        assert!(c.calibrate_pose().is_err());
    }

    #[test]
    fn pet_output_source_switches_between_workspace_2d_and_3d_as_2d() {
        let c = AppController::new();
        let mut events = c.subscribe_events(&[PipelineTopic::InputOwner]);
        assert_eq!(c.pet_output_source(), PetOutputSource::FollowWorkspace);
        assert_eq!(c.pet_effective_dimension(), RenderDimension::Mode2D);

        c.set_dimension(RenderDimension::Mode3D);
        assert_eq!(c.pet_effective_dimension(), RenderDimension::Mode3D);

        c.set_pet_output_source(PetOutputSource::Live2D);
        assert!(events.try_take().contains(&PipelineTopic::InputOwner));
        assert_eq!(c.pet_effective_dimension(), RenderDimension::Mode2D);

        c.set_pet_output_source(PetOutputSource::Scene3DAs2D);
        assert_eq!(c.pet_effective_dimension(), RenderDimension::Mode3D);
        c.set_dimension(RenderDimension::Mode2D);
        assert_eq!(c.pet_effective_dimension(), RenderDimension::Mode3D);
    }
}
