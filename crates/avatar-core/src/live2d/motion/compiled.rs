//! Precompiled keyframe channels and cubic coefficients for the motion hot path.
use super::{MotionClip, MotionEase, MotionKeyframe, sample_track};
use crate::Live2DParams;

#[derive(Debug, Clone, Copy)]
struct Cubic {
    x: [f32; 3],
    y: [f32; 3],
}

impl Cubic {
    fn new([x1, y1, x2, y2]: [f32; 4]) -> Self {
        fn coefficients(a: f32, b: f32) -> [f32; 3] {
            let c = 3.0 * a;
            let b = 3.0 * (b - a) - c;
            [1.0 - c - b, b, c]
        }
        Self {
            x: coefficients(x1, x2),
            y: coefficients(y1, y2),
        }
    }

    fn evaluate(self, target: f32) -> f32 {
        let target = target.clamp(0.0, 1.0);
        if target <= 0.0 || target >= 1.0 {
            return target;
        }
        let [a, b, c] = self.x;
        let value = |t: f32| ((a * t + b) * t + c) * t;
        let mut t = target;
        for _ in 0..6 {
            let error = value(t) - target;
            if error.abs() < 1e-5 {
                break;
            }
            let derivative = (3.0 * a * t + 2.0 * b) * t + c;
            if derivative.abs() < 1e-5 {
                break;
            }
            t = (t - error / derivative).clamp(0.0, 1.0);
        }
        if (value(t) - target).abs() > 1e-4 {
            let (mut lo, mut hi) = (0.0, 1.0);
            t = target;
            for _ in 0..12 {
                if value(t) < target {
                    lo = t;
                } else {
                    hi = t;
                }
                t = (lo + hi) * 0.5;
            }
        }
        let [a, b, c] = self.y;
        ((a * t + b) * t + c) * t
    }
}

#[derive(Debug, Clone, Copy)]
enum Curve {
    Linear,
    Step,
    Smooth,
    Bezier(Cubic),
}

impl Curve {
    fn from_key(key: MotionKeyframe) -> Self {
        if let Some(c) = key.bezier {
            return Self::Bezier(Cubic::new(c));
        }
        let control = match key.ease {
            MotionEase::Linear => return Self::Linear,
            MotionEase::Step => return Self::Step,
            MotionEase::Smooth => return Self::Smooth,
            MotionEase::EaseIn => [0.42, 0.0, 0.85, 1.0],
            MotionEase::EaseOut => [0.16, 1.0, 0.30, 1.0],
            MotionEase::Overshoot => [0.28, 1.18, 0.42, 1.0],
            MotionEase::EaseInOut => [0.37, 0.0, 0.25, 1.0],
        };
        Self::Bezier(Cubic::new(control))
    }
    fn evaluate(self, t: f32) -> f32 {
        let t = t.clamp(0.0, 1.0);
        match self {
            Self::Linear => t,
            Self::Step => {
                if t >= 1.0 {
                    1.0
                } else {
                    0.0
                }
            }
            Self::Smooth => t * t * (3.0 - 2.0 * t),
            Self::Bezier(c) => c.evaluate(t),
        }
    }
}

#[derive(Debug, Clone, Copy)]
struct Segment {
    start: f32,
    end: f32,
    inv_span: f32,
    start_value: f32,
    end_value: f32,
    curve: Curve,
}
impl Segment {
    fn between(a: MotionKeyframe, b: MotionKeyframe) -> Self {
        let span = b.t - a.t;
        Self {
            start: a.t,
            end: b.t,
            inv_span: if span > 1e-6 { span.recip() } else { 0.0 },
            start_value: a.v,
            end_value: b.v,
            curve: Curve::from_key(a),
        }
    }
    fn evaluate(self, time: f32) -> f32 {
        if self.inv_span == 0.0 {
            return self.end_value;
        }
        self.start_value
            + (self.end_value - self.start_value)
                * self.curve.evaluate((time - self.start) * self.inv_span)
    }
}

#[derive(Debug, Clone)]
struct Channel {
    id: String,
    first: MotionKeyframe,
    last: MotionKeyframe,
    segments: Vec<Segment>,
    cursor: usize,
    // Preserve reference behavior for malformed/unsorted data rather than changing authored motion.
    fallback: Option<Vec<MotionKeyframe>>,
}
impl Channel {
    fn new(id: &str, keys: &[MotionKeyframe]) -> Option<Self> {
        let (&first, &last) = (keys.first()?, keys.last()?);
        let sorted = keys.iter().all(|k| k.t.is_finite() && k.v.is_finite())
            && keys.windows(2).all(|w| w[0].t <= w[1].t);
        Some(Self {
            id: id.to_owned(),
            first,
            last,
            segments: if sorted {
                keys.windows(2)
                    .map(|w| Segment::between(w[0], w[1]))
                    .collect()
            } else {
                vec![]
            },
            cursor: 0,
            fallback: (!sorted).then(|| keys.to_vec()),
        })
    }
    fn sample(&mut self, time: f32) -> f32 {
        if let Some(raw) = &self.fallback {
            return sample_track(raw, time);
        }
        if self.segments.is_empty() || time <= self.first.t {
            return self.first.v;
        }
        if time >= self.last.t {
            return self.last.v;
        }
        let current = self.segments[self.cursor];
        if !(time >= current.start && time < current.end) {
            // Normal playback usually enters the very next segment; seeking and loops binary search.
            let next = self.cursor + 1;
            if self
                .segments
                .get(next)
                .is_some_and(|s| time >= s.start && time < s.end)
            {
                self.cursor = next;
            } else {
                self.cursor = self
                    .segments
                    .partition_point(|s| s.start <= time)
                    .saturating_sub(1);
            }
        }
        self.segments[self.cursor].evaluate(time)
    }
}

#[derive(Debug, Clone, Default)]
pub(super) struct CompiledClip(Vec<Channel>);
impl CompiledClip {
    pub(super) fn new(clip: &MotionClip) -> Self {
        Self(
            clip.tracks
                .iter()
                .filter_map(|(id, keys)| Channel::new(id, keys))
                .collect(),
        )
    }
    pub(super) fn controls(&self, id: &str) -> bool {
        self.0.iter().any(|channel| channel.id == id)
    }
    pub(super) fn sample(&mut self, time: f32, params: &mut Live2DParams) {
        for channel in &mut self.0 {
            let value = channel.sample(time);
            params.set(&channel.id, value);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::live2d::motion::builtin_motion_clips;
    #[test]
    fn compiled_matches_reference_for_forward_reverse_and_looping_time() {
        for clip in builtin_motion_clips() {
            for (id, keys) in &clip.tracks {
                let Some(mut track) = Channel::new(id, keys) else {
                    continue;
                };
                for i in (0..1500).chain((0..1500).rev()) {
                    let time = i as f32 * 0.013;
                    assert!(
                        (track.sample(time) - sample_track(keys, time)).abs() < 0.0005,
                        "{id} @ {time}"
                    );
                }
            }
        }
    }
    #[test]
    fn duplicate_keys_and_custom_bezier_preserve_reference() {
        let key = |t, v| MotionKeyframe {
            t,
            v,
            ease: MotionEase::Step,
            bezier: Some([0.2, 1.1, 0.8, 0.9]),
        };
        let keys = [key(0.0, 0.0), key(0.5, 1.0), key(0.5, -1.0), key(1.0, 2.0)];
        let mut track = Channel::new("test", &keys).unwrap();
        for t in [0.0, 0.1, 0.49, 0.5, 0.51, 1.0, 0.0] {
            assert!((track.sample(t) - sample_track(&keys, t)).abs() < 0.0001);
        }
    }
}
