//! Normalized avatar animation, tracking, and physics-output parameters.

use std::f32::consts::TAU;

/// Standard parameter bag modeled after Live2D / VTuber rigs.
#[derive(Debug, Clone, PartialEq)]
pub struct AvatarParams {
    /// Head yaw in degrees (`-30.0..=30.0`).
    pub head_angle_x: f32,
    /// Head pitch in degrees (`-30.0..=30.0`).
    pub head_angle_y: f32,
    /// Head roll in degrees (`-30.0..=30.0`).
    pub head_angle_z: f32,
    /// Upper body horizontal sway (`-10.0..=10.0`).
    pub body_angle_x: f32,
    /// Left eye openness (`0.0..=1.0`).
    pub eye_l_open: f32,
    /// Right eye openness (`0.0..=1.0`).
    pub eye_r_open: f32,
    /// Mouth vertical openness (`0.0..=1.0`).
    pub mouth_open_y: f32,
    /// Breathing cycle (`0.0..=1.0`).
    pub breath: f32,
    /// Normalized pointer / gaze X (`-1.0..=1.0`).
    pub pointer_x: f32,
    /// Normalized pointer / gaze Y (`-1.0..=1.0`).
    pub pointer_y: f32,
    /// Physics-driven secondary hair sway X (`-1.0..=1.0`).
    pub hair_sway_x: f32,
    /// Physics-driven secondary hair bounce Y (`-1.0..=1.0`).
    pub hair_sway_y: f32,
    /// Elapsed simulation time in seconds.
    pub time_secs: f32,
}

impl Default for AvatarParams {
    fn default() -> Self {
        Self {
            head_angle_x: 0.0,
            head_angle_y: 0.0,
            head_angle_z: 0.0,
            body_angle_x: 0.0,
            eye_l_open: 1.0,
            eye_r_open: 1.0,
            mouth_open_y: 0.12,
            breath: 0.5,
            pointer_x: 0.0,
            pointer_y: 0.0,
            hair_sway_x: 0.0,
            hair_sway_y: 0.0,
            time_secs: 0.0,
        }
    }
}

impl AvatarParams {
    /// Clamps every parameter to its valid authoring range.
    pub fn clamp(&mut self) {
        self.head_angle_x = self.head_angle_x.clamp(-30.0, 30.0);
        self.head_angle_y = self.head_angle_y.clamp(-30.0, 30.0);
        self.head_angle_z = self.head_angle_z.clamp(-30.0, 30.0);
        self.body_angle_x = self.body_angle_x.clamp(-10.0, 10.0);
        self.eye_l_open = self.eye_l_open.clamp(0.0, 1.0);
        self.eye_r_open = self.eye_r_open.clamp(0.0, 1.0);
        self.mouth_open_y = self.mouth_open_y.clamp(0.0, 1.0);
        self.breath = self.breath.clamp(0.0, 1.0);
        self.pointer_x = self.pointer_x.clamp(-1.0, 1.0);
        self.pointer_y = self.pointer_y.clamp(-1.0, 1.0);
        self.hair_sway_x = self.hair_sway_x.clamp(-1.0, 1.0);
        self.hair_sway_y = self.hair_sway_y.clamp(-1.0, 1.0);
    }

    /// Advances procedural idle animation (breathing, subtle sway, auto-blink).
    pub fn step_idle(&mut self, dt_secs: f32, enable_idle: bool) {
        let dt = dt_secs.clamp(0.0, 0.1);
        self.time_secs += dt;

        if !enable_idle {
            self.clamp();
            return;
        }

        let t = self.time_secs;
        self.breath = 0.5 + 0.5 * (t * TAU / 3.4).sin();

        let target_x = self.pointer_x * 22.0 + (t * 0.75).sin() * 6.5;
        let target_y = self.pointer_y * 16.0 + (t * 0.52).cos() * 3.0;
        let target_z = self.pointer_x * -7.5 + (t * 0.65).sin() * 4.0;
        let lerp = (dt * 7.5).min(1.0);

        self.head_angle_x += (target_x - self.head_angle_x) * lerp;
        self.head_angle_y += (target_y - self.head_angle_y) * lerp;
        self.head_angle_z += (target_z - self.head_angle_z) * lerp;
        self.body_angle_x = (self.head_angle_x * 0.25).clamp(-10.0, 10.0);

        let blink_phase = t % 4.2;
        let blink_open = if blink_phase < 0.08 {
            1.0 - (blink_phase / 0.08)
        } else if blink_phase < 0.17 {
            (blink_phase - 0.08) / 0.09
        } else {
            1.0
        };
        self.eye_l_open = blink_open;
        self.eye_r_open = blink_open;

        self.clamp();
    }

    /// Updates a parameter by canonical string key.
    pub fn set_by_name(&mut self, name: &str, value: f32) -> bool {
        match name {
            "head_angle_x" => self.head_angle_x = value,
            "head_angle_y" => self.head_angle_y = value,
            "head_angle_z" => self.head_angle_z = value,
            "body_angle_x" => self.body_angle_x = value,
            "eye_l_open" => self.eye_l_open = value,
            "eye_r_open" => self.eye_r_open = value,
            "mouth_open_y" => self.mouth_open_y = value,
            "breath" => self.breath = value,
            "pointer_x" => self.pointer_x = value,
            "pointer_y" => self.pointer_y = value,
            "hair_sway_x" => self.hair_sway_x = value,
            "hair_sway_y" => self.hair_sway_y = value,
            _ => return false,
        }
        self.clamp();
        true
    }
}

#[cfg(test)]
mod tests {
    use super::AvatarParams;

    #[test]
    fn clamps_parameters_safely() {
        let mut p = AvatarParams::default();
        assert!(p.set_by_name("head_angle_x", 120.0));
        assert!(p.set_by_name("eye_l_open", -0.5));
        assert!(!p.set_by_name("nonexistent", 1.0));
        assert_eq!(p.head_angle_x, 30.0);
        assert_eq!(p.eye_l_open, 0.0);
    }

    #[test]
    fn idle_motion_stays_within_bounds() {
        let mut p = AvatarParams::default();
        for _ in 0..300 {
            p.step_idle(1.0 / 60.0, true);
            assert!((0.0..=1.0).contains(&p.breath));
            assert!((0.0..=1.0).contains(&p.eye_l_open));
            assert!((-30.0..=30.0).contains(&p.head_angle_x));
        }
    }
}
