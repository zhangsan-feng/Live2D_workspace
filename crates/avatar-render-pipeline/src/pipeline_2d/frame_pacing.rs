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

#[cfg(test)]
mod tests {
    use super::*;

    fn cursor(x: f32) -> FrameActivity {
        FrameActivity {
            pointer: PointerInput::Cursor(Some([x, 0.0])),
            continuous: false,
            transitioning: false,
            meaningful_motion: false,
            idle_effects: false,
            manual_static: false,
        }
    }

    #[test]
    fn active_interval_targets_120_fps() {
        let fps = 1.0 / ACTIVE_FRAME_INTERVAL.as_secs_f64();
        assert!((fps - 120.0).abs() < 0.001);
    }

    #[test]
    fn stationary_cursor_drops_to_on_demand_and_movement_restores_rate() {
        let now = Instant::now();
        let mut pacing = FramePacing::new(now);
        assert_eq!(
            pacing.interval(now, cursor(0.5)),
            Some(ACTIVE_FRAME_INTERVAL)
        );
        let later = now + Duration::from_secs(2);
        assert_eq!(pacing.interval(later, cursor(0.5)), None);
        assert_eq!(
            pacing.interval(later, cursor(0.51)),
            Some(ACTIVE_FRAME_INTERVAL)
        );
    }

    #[test]
    fn idle_effects_keep_ticks_and_live_tracking_stays_responsive() {
        let now = Instant::now();
        let mut pacing = FramePacing::new(now);
        let mut a = cursor(0.5);
        a.idle_effects = true;
        pacing.interval(now, cursor(0.5));
        let later = now + Duration::from_secs(2);
        assert_eq!(pacing.interval(later, a), Some(Duration::from_millis(33)));
        let mut a = cursor(0.5);
        a.continuous = true;
        assert_eq!(pacing.interval(later, a), Some(ACTIVE_FRAME_INTERVAL));
    }
}
