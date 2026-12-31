//! Node color overrides in straight RGB, resolved down the layer hierarchy.
use serde::{Deserialize, Serialize};
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct LayerColor {
    pub multiply: [f32; 3],
    pub screen: [f32; 3],
}
impl Default for LayerColor {
    fn default() -> Self {
        Self {
            multiply: [1.0; 3],
            screen: [0.0; 3],
        }
    }
}
impl LayerColor {
    pub fn valid(&self) -> bool {
        self.multiply
            .iter()
            .chain(&self.screen)
            .all(|v| v.is_finite() && (0.0..=1.0).contains(v))
    }
    pub fn compose(&mut self, child: Self) {
        for i in 0..3 {
            self.multiply[i] *= child.multiply[i];
            self.screen[i] = 1.0 - (1.0 - self.screen[i]) * (1.0 - child.screen[i]);
        }
    }
    pub fn multiply_uniform(self) -> [f32; 4] {
        [self.multiply[0], self.multiply[1], self.multiply[2], 1.0]
    }
    pub fn screen_uniform(self) -> [f32; 4] {
        [self.screen[0], self.screen[1], self.screen[2], 0.0]
    }
}
