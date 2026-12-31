/// Deterministic seconds-based playback clock; independent of a rendering surface.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SecondsPlayback {
    pub time: f32,
    pub playing: bool,
    pub looping: bool,
}
impl Default for SecondsPlayback {
    fn default() -> Self {
        Self {
            time: 0.0,
            playing: false,
            looping: true,
        }
    }
}
impl SecondsPlayback {
    pub fn seek(&mut self, time: f32, duration: f32) {
        if time.is_finite() {
            self.time = time.clamp(0.0, duration.max(0.0));
            self.playing = false;
        }
    }
    pub fn tick(&mut self, dt: f32, duration: f32) {
        if duration <= 0.0 {
            self.time = 0.0;
            self.playing = false;
            return;
        }
        if !self.playing {
            self.time = self.time.min(duration);
            return;
        }
        self.time += dt.max(0.0);
        if self.time >= duration {
            if self.looping {
                self.time = self.time.rem_euclid(duration);
            } else {
                self.time = duration;
                self.playing = false;
            }
        }
    }
}
