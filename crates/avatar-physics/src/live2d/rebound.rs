//! Damped response for continuous pose channels, with one independent state per axis.

pub use avatar_core::live2d::manifest::ReboundProfile;

pub fn spring_coefficients(freq_hz: f32, damping_ratio: f32) -> (f32, f32) {
    let omega = std::f32::consts::TAU * freq_hz;
    (
        damping_ratio * omega,
        omega * (1. - damping_ratio.powi(2)).sqrt(),
    )
}

#[derive(Clone, Copy)]
pub enum Response {
    Head,
    Torso,
    Limbs,
}

pub struct PoseSpring<const N: usize> {
    profile: ReboundProfile,
    positions: Option<[f32; N]>,
    velocity: [f32; N],
}

impl<const N: usize> Default for PoseSpring<N> {
    fn default() -> Self {
        Self {
            profile: Default::default(),
            positions: None,
            velocity: [0.; N],
        }
    }
}

impl<const N: usize> PoseSpring<N> {
    pub fn seed(&mut self, values: [f32; N]) {
        self.positions.get_or_insert(values);
    }

    pub fn set_profile(&mut self, profile: ReboundProfile) {
        if self.profile != profile {
            self.reset();
            self.profile = profile;
        }
    }

    pub fn reset(&mut self) {
        *self = Self::default();
    }

    /// Exact underdamped solution for a target held over one frame. No
    /// substeps or per-frame allocations. A zero time step freezes the pose.
    pub fn step(
        &mut self,
        target: [f32; N],
        dt: f32,
        limits: [f32; N],
        response: Response,
    ) -> [f32; N] {
        let target: [f32; N] = std::array::from_fn(|i| {
            let v = target[i];
            if v.is_finite() {
                v.clamp(-limits[i], limits[i])
            } else {
                0.
            }
        });
        let positions = self.positions.get_or_insert(target);
        if !dt.is_finite() || dt <= 0. {
            return *positions;
        }
        if dt > 0.2 {
            self.velocity = [0.; N];
            *positions = target;
            return target;
        }
        // Decay per second and damped angular frequency in radians per second.
        let (decay, frequency): (f32, f32) = match (self.profile, response) {
            (ReboundProfile::Responsive, Response::Head) => spring_coefficients(4.5, 0.75),
            (ReboundProfile::Responsive, Response::Torso) => spring_coefficients(3.6, 0.8),
            (ReboundProfile::Responsive, Response::Limbs) => spring_coefficients(5.5, 0.78),
            (_, Response::Head) => (5.6, 15.5),
            (_, Response::Torso) => (5.1, 12.5),
            (_, Response::Limbs) => (9., 24.),
        };

        let envelope = (-decay * dt).exp();
        let (sin, cos) = (frequency * dt).sin_cos();
        let s = sin / frequency;
        let stiffness = frequency * frequency + decay * decay;
        for i in 0..N {
            let offset = positions[i] - target[i];
            let speed = self.velocity[i];
            let displacement = envelope * ((cos + decay * s) * offset + speed * s);
            let velocity = envelope * ((cos - decay * s) * speed - stiffness * s * offset);
            let value = target[i] + displacement;
            positions[i] = value.clamp(-limits[i], limits[i]);
            self.velocity[i] = if value != positions[i] { 0. } else { velocity };
        }
        *positions
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn responsive_release() {
        let mut spring = PoseSpring::default();
        spring.set_profile(ReboundProfile::Responsive);
        spring.seed([20.]);
        let mut peak = 0_f32;
        let mut settled = 0;
        for ms in 1..=1000 {
            let x = spring.step([0.], 0.001, [30.], Response::Head)[0];
            peak = peak.max(-x);
            if x.abs() > 0.4 {
                settled = ms + 1;
            }
        }
        println!("overshoot={peak} settling={settled}ms");
        assert!((0.3..=0.9).contains(&peak) && settled <= 250);
    }

    fn sample_step(spring: &mut PoseSpring<3>, target: [f32; 3], dt: f32) -> [f32; 3] {
        spring.step(target, dt, [30.; 3], Response::Head)
    }

    #[test]
    fn release_crosses_center_and_decays_on_all_axes() {
        let mut spring = PoseSpring::default();
        sample_step(&mut spring, [20., -18., 10.], 0.);
        let a = sample_step(&mut spring, [0.; 3], 0.2);
        let b = sample_step(&mut spring, [0.; 3], 0.2);
        assert!(a[0] < -5. && a[1] > 4. && a[2] < -2.);
        for i in 0..3 {
            assert!(a[i] * b[i] < 0. && b[i].abs() < a[i].abs());
        }
        assert_eq!(sample_step(&mut spring, [15.; 3], 0.), b);
        spring.reset();
        assert_eq!(sample_step(&mut spring, [7.; 3], 0.01), [7.; 3]);
    }

    #[test]
    fn frame_rate_independent_and_bounded() {
        let sample = |fps| {
            let mut spring = PoseSpring::default();
            sample_step(&mut spring, [0.; 3], 0.);
            let mut result = [0.; 3];
            for _ in 0..fps / 5 {
                result = sample_step(&mut spring, [13., -12., 30.], 1. / fps as f32);
                assert!(result.iter().all(|x| x.abs() <= 30.));
            }
            result
        };
        for fps in [60, 120, 240] {
            for (a, b) in sample(30).into_iter().zip(sample(fps)) {
                assert!((a - b).abs() < 0.001);
            }
        }
    }
}
