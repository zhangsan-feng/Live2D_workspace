//! Keyframe motion clip player with cubic Bezier easing and crossfades (ported from `motion.mjs`).

use std::collections::HashMap;

use super::params::Live2DParams;
mod compiled;
mod head_expression;
mod studio;
pub use studio::studio_motion_clips;
use compiled::CompiledClip;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MotionEase {
    Linear,
    Step,
    Smooth,
    EaseIn,
    EaseOut,
    #[default]
    EaseInOut,
    Overshoot,
}

impl MotionEase {
    pub fn from_str(name: &str) -> Self {
        match name {
            "linear" => Self::Linear,
            "step" => Self::Step,
            "smooth" => Self::Smooth,
            "easeIn" => Self::EaseIn,
            "easeOut" => Self::EaseOut,
            "overshoot" => Self::Overshoot,
            _ => Self::EaseInOut,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct MotionKeyframe {
    pub t: f32,
    pub v: f32,
    #[serde(default)]
    pub ease: MotionEase,
    #[serde(default)]
    pub bezier: Option<[f32; 4]>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct MotionBeat {
    pub t: f32,
    pub label: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct MotionClip {
    pub id: String,
    pub name: String,
    pub name_zh: String,
    pub description: String,
    pub duration: f32,
    pub looping: bool,
    pub beats: Vec<MotionBeat>,
    pub tracks: HashMap<String, Vec<MotionKeyframe>>,
}

fn solve_cubic_bezier_y(t: f32, x1: f32, y1: f32, x2: f32, y2: f32) -> f32 {
    let x_target = t.clamp(0.0, 1.0);
    if x_target <= 0.0 {
        return 0.0;
    }
    if x_target >= 1.0 {
        return 1.0;
    }
    let cx = 3.0 * x1;
    let bx = 3.0 * (x2 - x1) - cx;
    let ax = 1.0 - cx - bx;
    let sample_x = |s: f32| ((ax * s + bx) * s + cx) * s;
    let sample_dx = |s: f32| (3.0 * ax * s + 2.0 * bx) * s + cx;

    let mut u = x_target;
    for _ in 0..6 {
        let err = sample_x(u) - x_target;
        if err.abs() < 1e-5 {
            break;
        }
        let dx = sample_dx(u);
        if dx.abs() < 1e-5 {
            break;
        }
        u = (u - err / dx).clamp(0.0, 1.0);
    }
    if (sample_x(u) - x_target).abs() > 1e-4 {
        let mut lo = 0.0f32;
        let mut hi = 1.0f32;
        u = x_target;
        for _ in 0..12 {
            if sample_x(u) < x_target {
                lo = u;
            } else {
                hi = u;
            }
            u = 0.5 * (lo + hi);
        }
    }
    let cy = 3.0 * y1;
    let by = 3.0 * (y2 - y1) - cy;
    let ay = 1.0 - cy - by;
    ((ay * u + by) * u + cy) * u
}

pub fn eval_easing(u_raw: f32, ease: MotionEase, bezier: Option<[f32; 4]>) -> f32 {
    let u = u_raw.clamp(0.0, 1.0);
    if let Some([x1, y1, x2, y2]) = bezier {
        return solve_cubic_bezier_y(u, x1, y1, x2, y2);
    }
    match ease {
        MotionEase::Linear => u,
        MotionEase::Step => {
            if u >= 1.0 {
                1.0
            } else {
                0.0
            }
        }
        MotionEase::Smooth => u * u * (3.0 - 2.0 * u),
        MotionEase::EaseIn => solve_cubic_bezier_y(u, 0.42, 0.0, 0.85, 1.0),
        MotionEase::EaseOut => solve_cubic_bezier_y(u, 0.16, 1.0, 0.30, 1.0),
        MotionEase::Overshoot => solve_cubic_bezier_y(u, 0.28, 1.18, 0.42, 1.0),
        MotionEase::EaseInOut => solve_cubic_bezier_y(u, 0.37, 0.0, 0.25, 1.0),
    }
}

pub fn sample_track(keys: &[MotionKeyframe], time: f32) -> f32 {
    if keys.is_empty() {
        return 0.0;
    }
    if keys.len() == 1 || time <= keys[0].t {
        return keys[0].v;
    }
    let last = keys[keys.len() - 1];
    if time >= last.t {
        return last.v;
    }
    let mut lo = 0usize;
    let mut hi = keys.len() - 1;
    while lo + 1 < hi {
        let mid = (lo + hi) >> 1;
        if keys[mid].t <= time {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    let k0 = keys[lo];
    let k1 = keys[lo + 1];
    let span = k1.t - k0.t;
    if span <= 1e-6 {
        return k1.v;
    }
    let u = (time - k0.t) / span;
    let w = eval_easing(u, k0.ease, k0.bezier);
    k0.v + (k1.v - k0.v) * w
}

/// Stateful keyframe motion player supporting smooth clip crossfades and speed scaling.
#[derive(Debug, Clone)]
pub struct Live2DMotionPlayer {
    clips: Vec<MotionClip>,
    compiled: CompiledClip,
    active_index: usize,
    time_sec: f32,
    playing: bool,
    speed: f32,
    loop_override: Option<bool>,
    fading_eyes: [bool; 2],
    blend_from: Option<Live2DParams>,
    blend_elapsed: f32,
    blend_duration: f32,
}

impl Default for Live2DMotionPlayer {
    fn default() -> Self {
        Self::new(builtin_motion_clips())
    }
}

impl Live2DMotionPlayer {
    pub fn new(clips: Vec<MotionClip>) -> Self {
        let clips = if clips.is_empty() {
            builtin_motion_clips()
        } else {
            clips
        };
        let compiled = CompiledClip::new(&clips[0]);
        Self {
            clips,
            compiled,
            active_index: 0,
            time_sec: 0.0,
            playing: true,
            speed: 0.5, // Matches Studio default 0.50x comfortable speed
            loop_override: None,
            fading_eyes: [false; 2],
            blend_from: None,
            blend_elapsed: 0.0,
            blend_duration: 0.30,
        }
    }

    pub fn set_clips_with_rig(&mut self, rig_clips: &[MotionClip]) {
        self.clips = Self::merge_rig_clips(builtin_motion_clips(), rig_clips);
        self.active_index = rig_clips.first()
            .and_then(|first| self.clips.iter().position(|c| c.id == first.id))
            .unwrap_or(0);
        self.compiled = CompiledClip::new(&self.clips[self.active_index]);
        self.time_sec = 0.0;
        self.blend_from = None;
    }

    pub fn studio_with_rig(rig_clips: &[MotionClip]) -> Self {
        Self::new(Self::merge_rig_clips(studio_motion_clips(), rig_clips))
    }

    fn merge_rig_clips(mut combined: Vec<MotionClip>, rig_clips: &[MotionClip]) -> Vec<MotionClip> {
        for clip in rig_clips {
            if let Some(existing) = combined.iter_mut().find(|c| c.id == clip.id) {
                *existing = clip.clone();
            } else {
                combined.push(clip.clone());
            }
        }
        // Append after authored clips to keep saved motion indices stable.
        for gesture in head_expression::clips() {
            if !combined.iter().any(|clip| clip.id == gesture.id) {
                combined.push(gesture);
            }
        }
        combined
    }

    pub fn clips(&self) -> &[MotionClip] {
        &self.clips
    }

    pub fn active_clip(&self) -> &MotionClip {
        &self.clips[self.active_index.min(self.clips.len() - 1)]
    }

    pub fn active_index(&self) -> usize {
        self.active_index
    }

    pub fn elapsed_seconds(&self) -> f32 {
        self.time_sec
    }

    pub fn is_playing(&self) -> bool {
        self.playing
    }

    pub fn set_playing(&mut self, playing: bool) {
        if playing && !self.playing && self.time_sec >= self.active_clip().duration {
            self.time_sec = 0.0;
        }
        self.playing = playing;
    }

    /// Explicit editing seek: clear crossfade, sample authored pose at the requested time.
    pub fn seek(&mut self, time: f32) {
        if time.is_finite() {
            self.time_sec = time.clamp(0.0, self.active_clip().duration.max(0.0));
            self.blend_from = None;
            self.blend_elapsed = 0.0;
            self.fading_eyes = [false; 2];
        }
    }
    pub fn set_loop_override(&mut self, looping: Option<bool>) {
        self.loop_override = looping;
    }

    pub fn speed(&self) -> f32 {
        self.speed
    }

    pub fn set_speed(&mut self, speed: f32) {
        self.speed = speed.clamp(0.25, 2.5);
    }

    pub fn controlled_eyes(&self) -> [bool; 2] {
        let ids = ["ParamEyeLOpen", "ParamEyeROpen"];
        let incoming = self.blend_from.is_none() || self.blend_elapsed > 0.;
        std::array::from_fn(|i| {
            // Paused and finished clips still sample their authored tracks.
            (incoming && self.compiled.controls(ids[i]))
                || (self.blend_from.is_some() && self.fading_eyes[i])
        })
    }

    pub fn select_clip(&mut self, index: usize, current_pose: Option<&Live2DParams>) {
        if index >= self.clips.len() {
            return;
        }
        if let Some(pose) = current_pose {
            self.fading_eyes = self.controlled_eyes();
            self.blend_from = Some(pose.clone());
            self.blend_elapsed = 0.0;
            self.blend_duration = 0.32;
        } else {
            self.blend_from = None;
        }
        if self.active_index != index {
            self.compiled = CompiledClip::new(&self.clips[index]);
        }
        self.active_index = index;
        self.time_sec = 0.0;
        self.playing = true;
    }

    pub fn begin_crossfade(&mut self, from_pose: &Live2DParams, duration_sec: f32) {
        self.fading_eyes = self.controlled_eyes();
        self.blend_from = Some(from_pose.clone());
        self.blend_elapsed = 0.0;
        self.blend_duration = duration_sec.max(0.05);
    }

    pub fn current_beat(&self) -> String {
        let clip = self.active_clip();
        if clip.beats.is_empty() {
            return clip.name_zh.clone();
        }
        let dur = clip.duration.max(0.05);
        let t = if self.loop_override.unwrap_or(clip.looping) {
            self.time_sec.rem_euclid(dur)
        } else {
            self.time_sec.clamp(0.0, dur)
        };
        let mut label = clip.beats[0].label.as_str();
        for beat in &clip.beats {
            if t >= beat.t {
                label = beat.label.as_str();
            } else {
                break;
            }
        }
        label.to_owned()
    }

    pub fn step(&mut self, dt_raw: f32, base: &Live2DParams) -> Live2DParams {
        let dt = dt_raw.clamp(0.0, 0.05);
        let clip = self.active_clip();
        let duration = clip.duration.max(0.05);
        let looping = self.loop_override.unwrap_or(clip.looping);

        if self.playing {
            self.time_sec += dt * self.speed;
            if looping {
                self.time_sec = self.time_sec.rem_euclid(duration);
            } else if self.time_sec >= duration {
                self.time_sec = duration;
                self.playing = false;
            }
        }

        let t = if looping && self.playing {
            self.time_sec.rem_euclid(duration)
        } else {
            self.time_sec.clamp(0.0, duration)
        };

        let mut sampled = base.clone();
        self.compiled.sample(t, &mut sampled);

        if let Some(from) = &self.blend_from {
            self.blend_elapsed += dt;
            let w = eval_easing(
                self.blend_elapsed / self.blend_duration,
                MotionEase::Smooth,
                None,
            );
            if w >= 0.999 {
                self.blend_from = None;
                return sampled;
            }
            let mut blended = sampled.clone();
            for (k, b_val) in sampled.iter() {
                let a_val = from.get(k);
                let value = if matches!(k, "ParamHandRGesture" | "ParamHandLGesture") {
                    // Gesture values are artwork IDs. Only the hand deformer blends them.
                    if w < 0.5 { a_val } else { b_val }
                } else {
                    a_val + (b_val - a_val) * w
                };
                blended.set_unclamped(k, value);
            }
            return blended;
        }

        sampled
    }
}

/// Classifies hand gesture alternate layers (`hand_R_open`, `hand_L_peace`, etc.).
pub fn classify_hand_part(part_id: &str) -> Option<(bool, u8)> {
    let rest = if let Some(r) = part_id.strip_prefix("hand_L") {
        (true, r)
    } else if let Some(r) = part_id.strip_prefix("hand_R") {
        (false, r)
    } else {
        return None;
    };
    let (is_left, suffix) = rest;
    if suffix.is_empty()
        || suffix
            .strip_prefix('_')
            .is_some_and(|s| s.chars().all(|c| c.is_ascii_digit()))
    {
        return Some((is_left, 0));
    }
    let Some(s) = suffix.strip_prefix('_') else {
        return None;
    };
    let head = s.split('_').next().unwrap_or("");
    let idx = match head {
        "open" => 1,
        "point" => 2,
        "fist" => 3,
        "peace" => 4,
        "heart" => 5,
        _ => 0,
    };
    Some((is_left, idx))
}

fn kf(t: f32, v: f32, ease: MotionEase) -> MotionKeyframe {
    MotionKeyframe {
        t,
        v,
        ease,
        bezier: None,
    }
}

/// Built-in 10-second showcase motion clip used whenever a rig has no custom clips.
pub fn builtin_motion_clips() -> Vec<MotionClip> {
    let mut tracks = HashMap::new();
    tracks.insert(
        "ParamAngleX".to_owned(),
        vec![
            kf(0.0, -20.0, MotionEase::EaseInOut),
            kf(1.15, -22.0, MotionEase::EaseInOut),
            kf(2.1, -8.0, MotionEase::EaseInOut),
            kf(3.05, 22.0, MotionEase::Overshoot),
            kf(3.95, 5.0, MotionEase::EaseInOut),
            kf(4.95, -9.0, MotionEase::Overshoot),
            kf(5.95, 9.0, MotionEase::EaseInOut),
            kf(6.95, 20.0, MotionEase::Overshoot),
            kf(8.05, -9.0, MotionEase::EaseInOut),
            kf(9.95, 18.0, MotionEase::Overshoot),
            kf(10.8, -20.0, MotionEase::EaseInOut),
        ],
    );
    tracks.insert(
        "ParamAngleY".to_owned(),
        vec![
            kf(0.0, 6.0, MotionEase::EaseInOut),
            kf(1.15, 10.0, MotionEase::EaseInOut),
            kf(3.05, -7.0, MotionEase::EaseInOut),
            kf(4.0, -16.0, MotionEase::EaseOut),
            kf(5.05, 10.0, MotionEase::Overshoot),
            kf(6.05, -12.0, MotionEase::EaseInOut),
            kf(7.0, 9.0, MotionEase::EaseOut),
            kf(8.05, -10.0, MotionEase::EaseInOut),
            kf(10.8, 6.0, MotionEase::EaseInOut),
        ],
    );
    tracks.insert(
        "ParamAngleZ".to_owned(),
        vec![
            kf(0.0, 9.0, MotionEase::EaseInOut),
            kf(1.15, 14.0, MotionEase::Overshoot),
            kf(3.05, -12.0, MotionEase::Overshoot),
            kf(5.05, 12.0, MotionEase::Overshoot),
            kf(7.0, -12.0, MotionEase::Overshoot),
            kf(8.05, 10.0, MotionEase::EaseInOut),
            kf(10.8, 9.0, MotionEase::EaseInOut),
        ],
    );
    tracks.insert(
        "ParamBodyAngleX".to_owned(),
        vec![
            kf(0.0, -7.5, MotionEase::EaseInOut),
            kf(3.15, 9.5, MotionEase::Overshoot),
            kf(5.15, -5.5, MotionEase::EaseInOut),
            kf(7.1, 8.5, MotionEase::Overshoot),
            kf(10.8, -7.5, MotionEase::EaseInOut),
        ],
    );
    tracks.insert(
        "ParamEyeLOpen".to_owned(),
        vec![
            kf(0.0, 0.78, MotionEase::EaseInOut),
            kf(2.35, 0.0, MotionEase::EaseOut),
            kf(2.55, 1.02, MotionEase::EaseOut),
            kf(4.52, 0.0, MotionEase::Linear),
            kf(6.18, 0.0, MotionEase::EaseOut),
            kf(6.55, 1.06, MotionEase::EaseInOut),
            kf(7.82, 0.0, MotionEase::Linear),
            kf(8.5, 0.0, MotionEase::EaseOut),
            kf(8.95, 0.9, MotionEase::EaseInOut),
            kf(10.8, 0.78, MotionEase::EaseInOut),
        ],
    );
    tracks.insert("ParamEyeROpen".to_owned(), tracks["ParamEyeLOpen"].clone());
    tracks.insert(
        "ParamEyeLSmile".to_owned(),
        vec![
            kf(0.0, 0.1, MotionEase::EaseInOut),
            kf(4.6, 1.0, MotionEase::Linear),
            kf(6.18, 1.0, MotionEase::EaseOut),
            kf(6.6, 0.2, MotionEase::EaseInOut),
            kf(10.8, 0.1, MotionEase::EaseInOut),
        ],
    );
    tracks.insert(
        "ParamEyeRSmile".to_owned(),
        tracks["ParamEyeLSmile"].clone(),
    );
    tracks.insert(
        "ParamMouthOpenY".to_owned(),
        vec![
            kf(0.0, 0.0, MotionEase::Linear),
            kf(4.6, 0.45, MotionEase::EaseInOut),
            kf(6.2, 0.12, MotionEase::EaseInOut),
            kf(7.0, 0.35, MotionEase::EaseInOut),
            kf(7.8, 0.0, MotionEase::EaseInOut),
            kf(10.8, 0.0, MotionEase::Linear),
        ],
    );
    tracks.insert(
        "ParamMouthForm".to_owned(),
        vec![
            kf(0.0, 0.25, MotionEase::EaseInOut),
            kf(4.6, 0.92, MotionEase::EaseInOut),
            kf(6.4, 0.55, MotionEase::EaseInOut),
            kf(10.8, 0.25, MotionEase::EaseInOut),
        ],
    );

    vec![MotionClip {
        id: "showcase_10s".to_owned(),
        name: "10s VTuber Showcase".to_owned(),
        name_zh: "十秒橱窗秀".to_owned(),
        description: "斜视回眸 → 低首上目 → 弯眼甜笑 → 侧转轻语 → 温柔闭眼".to_owned(),
        duration: 10.8,
        looping: true,
        beats: vec![
            MotionBeat {
                t: 0.0,
                label: "01 · 侧首斜眸".to_owned(),
            },
            MotionBeat {
                t: 2.1,
                label: "02 · 流畅回眸".to_owned(),
            },
            MotionBeat {
                t: 3.5,
                label: "03 · 低首上目".to_owned(),
            },
            MotionBeat {
                t: 4.5,
                label: "04 · 弯眼甜笑".to_owned(),
            },
            MotionBeat {
                t: 6.4,
                label: "05 · 侧转轻语".to_owned(),
            },
            MotionBeat {
                t: 7.7,
                label: "06 · 温柔闭眼".to_owned(),
            },
            MotionBeat {
                t: 8.9,
                label: "07 · 眸光回正".to_owned(),
            },
        ],
        tracks,
    }]
}
