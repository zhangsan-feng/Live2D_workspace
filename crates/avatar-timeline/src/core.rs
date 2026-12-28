//! Frame-based playback clock. No rendering or GUI dependencies.
use std::time::Instant;

#[derive(Debug, Clone)]
pub struct Playback {
    end: u32,
    frame: f64,
    playing: bool,
    looping: bool,
    last_tick: Option<Instant>,
}
impl Playback {
    pub fn new(end: u32) -> Self {
        Self {
            end,
            frame: 0.0,
            playing: false,
            looping: true,
            last_tick: None,
        }
    }
    pub fn set_end(&mut self, end: u32) {
        self.end = end;
        self.frame = self.frame.min(end as f64);
        if end == 0 {
            self.set_playing(false);
        }
    }
    pub fn end(&self) -> u32 {
        self.end
    }
    pub fn frame(&self) -> f64 {
        self.frame.min(self.end as f64)
    }
    pub fn playing(&self) -> bool {
        self.playing
    }
    pub fn looping(&self) -> bool {
        self.looping
    }
    pub fn set_looping(&mut self, on: bool) {
        self.looping = on;
    }
    pub fn seek(&mut self, frame: u32) {
        self.frame = frame.min(self.end) as f64;
        self.last_tick = None;
    }
    pub fn set_playing(&mut self, on: bool) {
        if self.playing == on {
            return;
        }
        if on && self.frame >= self.end as f64 {
            self.frame = 0.0;
        }
        self.playing = on && self.end > 0;
        self.last_tick = None;
    }
    /// Advance from the Studio clock only; return whether the pose time changed.
    pub fn tick(&mut self, now: Instant) -> bool {
        if !self.playing {
            return false;
        }
        let Some(last) = self.last_tick.replace(now) else {
            return false;
        };
        self.advance(now.saturating_duration_since(last).as_secs_f64() * 30.0)
    }
    fn advance(&mut self, frames: f64) -> bool {
        let old = self.frame;
        self.frame += frames;
        if self.frame >= self.end as f64 {
            if self.looping {
                self.frame %= self.end as f64 + 1.0;
            } else {
                self.frame = self.end as f64;
                self.set_playing(false);
            }
        }
        old != self.frame
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn seek_loop_end_and_pause() {
        let mut p = Playback::new(30);
        p.seek(99);
        assert_eq!(p.frame(), 30.0);
        p.set_playing(true);
        assert_eq!(p.frame(), 0.0);
        p.advance(32.0);
        assert_eq!(p.frame(), 1.0);
        p.set_looping(false);
        p.advance(100.0);
        assert_eq!(p.frame(), 30.0);
        assert!(!p.playing());
    }
}
