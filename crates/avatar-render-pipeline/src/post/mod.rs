//! Post-processing, broadcast chroma-key, and desktop-pet transparency helpers.

use avatar_core::SceneState;
use avatar_render_engine::wgpu;

/// Computes the GPU clear color for the active scene backdrop mode.
pub fn clear_color_for_scene(scene: &SceneState) -> wgpu::Color {
    let [r, g, b, a] = scene.background.clear_color_rgba();
    wgpu::Color { r, g, b, a }
}
