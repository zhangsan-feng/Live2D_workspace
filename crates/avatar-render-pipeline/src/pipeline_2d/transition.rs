//! Short camera-space reveal for newly installed characters. The background stays fixed.

use std::time::{Duration, Instant};

const DURATION: Duration = Duration::from_millis(300);

#[derive(Default)]
pub(crate) struct CharacterTransition {
    started: Option<Instant>,
}

impl CharacterTransition {
    pub(crate) fn start(&mut self) {
        self.started = Some(Instant::now());
    }

    pub(crate) fn sample(&mut self, zoom: f32, pan: [f32; 2]) -> (f32, [f32; 2], bool) {
        let Some(started) = self.started else {
            return (zoom, pan, false);
        };
        let progress = (started.elapsed().as_secs_f32() / DURATION.as_secs_f32()).min(1.0);
        if progress >= 1.0 {
            self.started = None;
            return (zoom, pan, false);
        }
        let (zoom, pan) = reveal_frame(progress, zoom, pan);
        (zoom, pan, true)
    }
}

fn reveal_frame(progress: f32, zoom: f32, pan: [f32; 2]) -> (f32, [f32; 2]) {
    // Cubic ease-out. Only the temporary rendered transform changes, not editor camera state.
    let remaining = (1.0 - progress.clamp(0.0, 1.0)).powi(3);
    (
        zoom * (1.0 - 0.12 * remaining),
        [pan[0], pan[1] - 0.09 * remaining],
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reveal_finishes_at_exact_camera_and_moves_monotonically() {
        let pan = [0.3, -0.2];
        let start = reveal_frame(0.0, 0.95, pan);
        let mid = reveal_frame(0.5, 0.95, pan);
        let end = reveal_frame(1.0, 0.95, pan);
        assert!(start.0 < mid.0 && mid.0 < end.0);
        assert!(start.1[1] < mid.1[1] && mid.1[1] < end.1[1]);
        assert_eq!(end, (0.95, pan));
    }
}
