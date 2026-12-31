//! Layer 2: 2D/3D rendering passes, unified lighting uniforms, WGSL shaders, and post-processing.

pub mod lighting;
pub mod orchestrator;
pub mod pipeline_2d;
pub mod pipeline_3d;
pub mod post;
pub mod warp_viewport;

pub use lighting::{LightUniforms, PointLightGpu, pack_light_rig};
pub use orchestrator::{
    AvatarRenderPipeline, Live2DRigRuntimeMeta, Live2DRigSlot, RenderSurfaceMode,
    SharedLive2DRigHandle, SharedSceneHandle,
};
pub use pipeline_2d::{Pipeline2D, live2d::Live2DRenderer};
pub use pipeline_3d::Pipeline3D;
