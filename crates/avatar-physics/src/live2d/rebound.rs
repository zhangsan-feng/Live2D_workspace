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
