//! Independent animation evaluation crate.
mod core;
pub mod motion3d;
mod pose;
mod rebound;
pub mod skeleton2d;
pub use core::Live2DRuntimeDriver;

use avatar_core::SceneState;
use avatar_physics::PhysicsWorld;
use avatar_render_pipeline::SharedLive2DRigHandle;

/// Coordinates the generic physics world and Live2D driver.
pub struct AvatarAnimationRuntime {
    physics: PhysicsWorld,
    live2d: Live2DRuntimeDriver,
}

impl AvatarAnimationRuntime {
    pub fn new(slot: SharedLive2DRigHandle) -> Self {
        Self {
            physics: PhysicsWorld::new(),
            live2d: Live2DRuntimeDriver::new(slot),
        }
    }

    pub fn step(&mut self, dt: f32, scene: &mut SceneState) {
        if scene.enable_physics {
            self.physics.step(dt, &mut scene.params);
        } else {
            scene.params.hair_sway_x = 0.0;
            scene.params.hair_sway_y = 0.0;
        }
        self.live2d.step(dt, scene);
    }
}
