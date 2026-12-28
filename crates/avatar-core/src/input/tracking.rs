//! Serializable, device-independent pose tracking preferences.
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct TrackingSettings {
    pub hold_pose: bool,
    pub mirror: bool,
    pub eye_compensation: bool,
    pub smoothing: f32,
    pub pose_fps_limit: u32,
    pub head_sensitivity: f32,
    pub eye_sensitivity: f32,
    pub mouth_sensitivity: f32,
}

impl Default for TrackingSettings {
    fn default() -> Self {
        Self {
            hold_pose: true,
            mirror: false,
            eye_compensation: true,
            smoothing: 0.35,
            pose_fps_limit: 60,
            head_sensitivity: 1.0,
            eye_sensitivity: 1.0,
            mouth_sensitivity: 1.0,
        }
    }
}

impl TrackingSettings {
    pub fn validated(mut self) -> Self {
        fn bounded(value: f32, min: f32, max: f32, fallback: f32) -> f32 {
            if value.is_finite() {
                value.clamp(min, max)
            } else {
                fallback
            }
        }
        self.pose_fps_limit = self.pose_fps_limit.clamp(5, 120);
        self.smoothing = bounded(self.smoothing, 0.0, 0.85, 0.35);
        self.head_sensitivity = bounded(self.head_sensitivity, 0.5, 2.0, 1.0);
        self.eye_sensitivity = bounded(self.eye_sensitivity, 0.5, 2.0, 1.0);
        self.mouth_sensitivity = bounded(self.mouth_sensitivity, 0.5, 2.0, 1.0);
        self
    }
}
