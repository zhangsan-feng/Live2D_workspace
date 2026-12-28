//! 2D damped spring-pendulum chains for Live2D-style hair, ribbons, and clothing sway.

/// Tuning parameters for a 2D pendulum chain.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PendulumConfig {
    /// Spring restoring stiffness (`N*m/rad`).
    pub stiffness: f32,
    /// Viscous angular damping (`0.0..=20.0`).
    pub damping: f32,
    /// Effective gravity pull.
    pub gravity: f32,
    /// Multiplier for lateral head/body acceleration impulse.
    pub impulse_gain: f32,
    /// Multiplier for ambient wind.
    pub wind_gain: f32,
    /// Hard angular limit in radians to guarantee stability.
    pub max_angle_rad: f32,
}

impl Default for PendulumConfig {
    fn default() -> Self {
        Self {
            stiffness: 26.0,
            damping: 4.8,
            gravity: 9.8,
            impulse_gain: 1.35,
            wind_gain: 0.45,
            max_angle_rad: 0.85,
        }
    }
}

#[derive(Debug, Clone, Copy, Default)]
struct PendulumNode {
    angle: f32,
    angular_velocity: f32,
}

/// Multi-segment 2D pendulum chain solved with semi-implicit Euler integration.
#[derive(Debug, Clone)]
pub struct PendulumChain {
    pub name: String,
    pub config: PendulumConfig,
    nodes: Vec<PendulumNode>,
}

impl PendulumChain {
    pub fn new(name: impl Into<String>, segments: usize, config: PendulumConfig) -> Self {
        let count = segments.max(1);
        Self {
            name: name.into(),
            config,
            nodes: vec![PendulumNode::default(); count],
        }
    }

    /// Advances the pendulum chain by one fixed sub-step `dt`.
    pub fn step_fixed(&mut self, dt: f32, lateral_accel: f32, wind_x: f32) {
        let cfg = self.config;
        let mut parent_angle = 0.0_f32;
        let mut parent_vel = 0.0_f32;

        for node in &mut self.nodes {
            let rel_angle = node.angle - parent_angle;
            let rel_vel = node.angular_velocity - parent_vel;

            let restoring = -cfg.stiffness * rel_angle - cfg.gravity * node.angle.sin();
            let damping = -cfg.damping * rel_vel;
            let external = -lateral_accel * cfg.impulse_gain + wind_x * cfg.wind_gain;

            let angular_accel = restoring + damping + external;
            node.angular_velocity += angular_accel * dt;
            node.angle += node.angular_velocity * dt;

            if node.angle > cfg.max_angle_rad {
                node.angle = cfg.max_angle_rad;
                if node.angular_velocity > 0.0 {
                    node.angular_velocity *= -0.2;
                }
            } else if node.angle < -cfg.max_angle_rad {
                node.angle = -cfg.max_angle_rad;
                if node.angular_velocity < 0.0 {
                    node.angular_velocity *= -0.2;
                }
            }

            parent_angle = node.angle;
            parent_vel = node.angular_velocity;
        }
    }

    /// Returns normalized tip sway in `-1.0..=1.0`.
    pub fn normalized_tip_sway(&self) -> f32 {
        let tip = self.nodes.last().map(|n| n.angle).unwrap_or(0.0);
        (tip / self.config.max_angle_rad.max(0.01)).clamp(-1.0, 1.0)
    }

    pub fn angles(&self) -> impl Iterator<Item = f32> + '_ {
        self.nodes.iter().map(|node| node.angle)
    }

    /// Returns normalized vertical bounce magnitude in `0.0..=1.0`.
    pub fn normalized_bounce(&self) -> f32 {
        let vel = self
            .nodes
            .last()
            .map(|n| n.angular_velocity.abs())
            .unwrap_or(0.0);
        (vel * 0.12).clamp(0.0, 1.0)
    }
}
