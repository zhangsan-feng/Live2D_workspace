use std::{
    collections::BTreeMap,
    time::{Duration, Instant},
};

const POSE_TIMEOUT: Duration = Duration::from_millis(750);

/// Aggregate system input. No key codes, typed text, or input history are retained.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct SystemInput {
    pub pointer: Option<[f32; 2]>,
    pub keyboard_active: bool,
    pub mouse_pressed: bool,
}

#[derive(Debug, Clone, Default)]
pub struct InputState {
    pub system: SystemInput,
    pose: Option<(Instant, BTreeMap<String, f32>)>,
    pub calibration: BTreeMap<String, f32>,
    pub calibration_revision: u64,
}

impl InputState {
    pub fn reset_tracking(&mut self) {
        let revision = self.calibration_revision.wrapping_add(1);
        *self = Self {
            calibration_revision: revision,
            ..Default::default()
        };
    }

    pub fn set_pose(&mut self, params: BTreeMap<String, f32>) {
        self.pose = Some((Instant::now(), params));
    }

    pub fn clear_pose(&mut self) {
        self.pose = None;
    }

    /// Deadline of the latest stored pose, including an expired pose not yet cleared.
    pub fn pose_deadline(&self) -> Option<Instant> {
        self.pose.as_ref().map(|(at, _)| *at + POSE_TIMEOUT)
    }

    pub fn pose(&self) -> Option<&BTreeMap<String, f32>> {
        self.pose
            .as_ref()
            .filter(|(at, _)| at.elapsed() < POSE_TIMEOUT)
            .map(|(_, p)| p)
    }
}
