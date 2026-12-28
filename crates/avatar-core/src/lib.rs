//! Renderer- and UI-agnostic avatar core domain.
//!
//! Owns normalized animation parameters, 2D deformable meshes,
//! material descriptors, unified 2D/3D light rigs, and scene modes.

pub mod data_dir;
pub mod input;
pub mod lighting;
pub mod live2d;
pub mod logging;
pub mod material;
pub mod mesh2d;
pub mod motion3d;
pub mod params;
pub mod rig;
pub mod rig3d;
pub mod rotation3d;
pub mod scene;
pub mod scene3d;
pub mod scene3d_gizmo;
pub mod scene3d_skinning;

pub use data_dir::{
    DataDirMode, RuntimeDataPaths, data_dir, data_dir_mode, data_path, ensure_data_dir,
    ensure_data_subdir, runtime_data_paths,
};
pub use lighting::{AmbientLight, DirectionalLight, LightRig, PointLight};
pub use live2d::{
    Live2DDeformState, Live2DDrawItem, Live2DFrameOutput, Live2DMotionPlayer, Live2DParams,
    Live2DPhysicsConfig, Live2DTrackingMode, Live2DVertex, RigManifest,
};
pub use material::{BlendMode, MaterialDesc, ShadingModel, TextureId};
pub use mesh2d::{
    DeformWeight, DeformedMesh2D, DrawBatch2D, MeshLayer2D, Vertex2D, evaluate_deformed_mesh,
};
pub use params::AvatarParams;
pub use rig::{PrototypeScene, build_prototype_scene};
pub use scene::{
    BackgroundMode, ChannelOutputSource, DisplayMode, Live2DInputOwner, Live2DSceneState,
    ObsBackdropMode, ObsChannelState, PetOutputSource, RenderDimension, SceneState,
};
