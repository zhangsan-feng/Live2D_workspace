//! Live2D Physics3 simulation: coupled multi-stage pendulums, bust springs, breath, and blink.

mod blink;
pub mod chains;
pub mod engine;
pub mod strand2d;
pub mod rebound;

pub use chains::{MultiPendulumChain, default_physics_chains};
pub use engine::Live2DPhysicsEngine;
