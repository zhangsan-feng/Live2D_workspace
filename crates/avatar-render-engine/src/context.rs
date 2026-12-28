//! Lightweight device/queue and render-target abstractions decoupled from NSH types.

use crate::wgpu;

/// Borrowed GPU device and command queue passed to engine & pipeline subsystems.
pub struct EngineContext<'a> {
    pub device: &'a wgpu::Device,
    pub queue: &'a wgpu::Queue,
}

impl<'a> EngineContext<'a> {
    pub fn new(device: &'a wgpu::Device, queue: &'a wgpu::Queue) -> Self {
        Self { device, queue }
    }
}

/// Active output render target for a single frame (window swapchain, NSH GPU view, or offscreen).
pub struct FrameSurface<'a> {
    pub target: &'a wgpu::TextureView,
    pub width: u32,
    pub height: u32,
    pub format: wgpu::TextureFormat,
}

impl<'a> FrameSurface<'a> {
    pub fn aspect_ratio(&self) -> f32 {
        if self.height == 0 {
            return 1.0;
        }
        (self.width.max(1) as f32) / (self.height as f32)
    }
}
