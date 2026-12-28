//! Pure-CPU fixed-timestep physics simulation for 2D pendulum chains & 3D SpringBones.

pub mod bones2d;
pub mod live2d;
pub mod pendulum;
pub mod skeleton2d;
pub mod spring_bone;
pub mod world;

pub use live2d::{Live2DPhysicsEngine, MultiPendulumChain, default_physics_chains};
pub use pendulum::{PendulumChain, PendulumConfig};
pub use spring_bone::{Collider3D, SpringBoneConfig, SpringBoneState};
pub use world::PhysicsWorld;
