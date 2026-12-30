//! Per-frame smoothing and optional hold of stable pose channels.
use avatar_core::{
    Live2DParams,
    input::{InputState, TrackingSettings},
};
use std::collections::BTreeMap;

#[derive(Default)]
pub(crate) struct PoseRuntime {
    held: BTreeMap<String, f32>,
    filtered: BTreeMap<String, f32>,
    calibration_revision: u64,
    target: Option<BTreeMap<String, f32>>,
    sample_elapsed: f32,
    previous_settings: Option<TrackingSettings>,
}

fn holdable(id: &str) -> bool {
    avatar_tracking::is_calibration_channel(id)
        || id.starts_with("ParamBrow")
        || matches!(id, "ParamBodyPosX" | "ParamBodyPosY" | "ParamBodyPosZ")
}

impl PoseRuntime {
    pub fn step(
        &mut self,
        input: &InputState,
        settings: TrackingSettings,
        dt: f32,
        next: &mut Live2DParams,
    ) -> bool {
        if input.calibration_revision != self.calibration_revision {
            *self = Self {
                calibration_revision: input.calibration_revision,
                ..Default::default()
            };
        }
        let settings = settings.validated();
        if self
            .previous_settings
            .is_some_and(|old| old.mirror != settings.mirror)
        {
            self.held.clear();
            self.filtered.clear();
            self.target = None;
        }
        if let Some(raw) = input.pose() {
            self.sample_elapsed += dt;
            if self.target.is_none()
                || self.previous_settings != Some(settings)
                || self.sample_elapsed >= 1.0 / settings.pose_fps_limit as f32
            {
                self.target = Some(avatar_tracking::transform_pose(
                    raw,
                    &input.calibration,
                    settings,
                ));
                self.sample_elapsed %= 1.0 / settings.pose_fps_limit as f32;
                self.previous_settings = Some(settings);
            }
            let pose = self.target.as_ref().expect("pose target");
            self.filtered.retain(|id, _| pose.contains_key(id));
            let alpha = if settings.smoothing <= 0.0 {
                1.0
            } else {
                1.0 - (-dt * (1.0 - settings.smoothing) * 30.0).exp()
            };
            for (id, value) in pose {
                let filtered = self.filtered.entry(id.clone()).or_insert(*value);
                *filtered += (*value - *filtered) * alpha;
                next.set(id, *filtered);
                if holdable(id) {
                    self.held.insert(id.clone(), *filtered);
                }
            }
            !pose.contains_key("ParamEyeLOpen") && !pose.contains_key("ParamEyeROpen")
        } else {
            self.filtered.clear();
            self.target = None;
            if settings.hold_pose {
                for (id, value) in &self.held {
                    next.set(id, *value);
                }
            } else {
                self.held.clear();
            }
            true
        }
    }
}
