//! Rendering cadence responds to actual input changes, not pointer presence.
use avatar_core::input::SystemInput;
use avatar_render_engine::ACTIVE_FRAME_INTERVAL;
use std::time::{Duration, Instant};

#[derive(Clone, Copy, PartialEq)]
pub(crate) enum PointerInput {
    Inactive,
    Cursor(Option<[f32; 2]>),
    System(SystemInput),
}

pub(crate) struct FramePacing {
    last_input: PointerInput,
    last_motion: Instant,
}

pub(crate) struct FrameActivity {
    pub pointer: PointerInput,
    pub continuous: bool,
    pub transitioning: bool,
    pub meaningful_motion: bool,
    pub idle_effects: bool,
    pub manual_static: bool,
}

impl FramePacing {
    pub fn new(now: Instant) -> Self {
        Self {
            last_input: PointerInput::Inactive,
            last_motion: now,
        }
    }

    pub fn interval(&mut self, now: Instant, activity: FrameActivity) -> Option<Duration> {
        let changed = self.last_input != activity.pointer;
        self.last_input = activity.pointer;
        if changed || activity.continuous || activity.meaningful_motion || activity.transitioning {
            self.last_motion = now;
        }
        if activity.continuous || activity.transitioning {
            Some(ACTIVE_FRAME_INTERVAL)
        } else if activity.manual_static {
            None
        } else if now.saturating_duration_since(self.last_motion) < Duration::from_millis(1200) {
            Some(ACTIVE_FRAME_INTERVAL)
        } else if activity.idle_effects {
            Some(Duration::from_millis(33))
        } else {
            None
        }
    }
}
