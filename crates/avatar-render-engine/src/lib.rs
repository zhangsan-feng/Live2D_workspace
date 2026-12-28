//! Layer 1: Low-level GPU rendering engine built on `wgpu` and `nsh-gpu`.
//!
//! Responsibilities:
//! - Re-export the single canonical `wgpu` crate from `nsh-gpu`.
//! - Manage GPU texture upload/caching, growable buffers, uniforms, and offscreen targets.
//! - Bridge engine-level [`StageRenderer`] implementations into `nsh_gpu::GpuRenderer`.

pub mod bridge;
pub mod buffer;
pub mod context;
pub mod target;
pub mod texture;

pub use nsh_gpu;
pub use nsh_gpu::wgpu;

pub use bridge::{ACTIVE_FRAME_INTERVAL, GpuFrameMetrics, NshGpuBridge, StageRenderer};
pub use buffer::{DynamicBuffer, UniformBuffer};
pub use context::{EngineContext, FrameSurface};
pub use target::OffscreenTarget;
pub use texture::{GpuTexture, TextureCache};
