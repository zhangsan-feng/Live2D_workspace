use avatar_asset::live2d::LoadedLive2DRig;
use avatar_core::live2d::{
    HeadRangeConfig, MotionClip, PhysicsChainSpec, manifest::HairPhysicsTuning,
};
use std::{
    path::PathBuf,
    sync::{Arc, Mutex},
};

/// Lightweight animation/physics metadata extracted from a loaded rig (no pixel buffers).
#[derive(Debug, Clone)]
pub struct Live2DRigRuntimeMeta {
    pub strand_geometry: Option<Arc<avatar_core::live2d::RigManifest>>,
    pub physics: Option<Vec<PhysicsChainSpec>>,
    pub physics_fps: Option<f32>,
    pub hair_physics: HairPhysicsTuning,
    pub head_range: Option<HeadRangeConfig>,
    pub rebound_profile: avatar_core::live2d::manifest::ReboundProfile,
    pub face_turn: avatar_core::live2d::head_turn::FaceTurn,
    pub yaw_limit: f32,
    pub motions: Vec<MotionClip>,
}

impl Live2DRigRuntimeMeta {
    pub fn from_rig(rig: &LoadedLive2DRig) -> Self {
        Self {
            strand_geometry: rig.manifest.physics.as_ref()
                .filter(|chains| chains.iter().any(|chain| chain.strand.is_some()))
                .map(|_| Arc::new(rig.manifest.clone())),
            physics: rig.manifest.physics.clone(),
            physics_fps: rig.manifest.physics_fps,
            hair_physics: rig.manifest.render.hair_physics,
            head_range: rig.manifest.head_range,
            rebound_profile: rig.manifest.render.rebound_profile,
            yaw_limit: rig.manifest.yaw_limit,
            face_turn: rig.manifest.face_turn.clone(),
            motions: rig.manifest.motions.clone(),
        }
    }
}

/// Hot-swappable CPU Live2D rig slot shared between GUI asset loading and the GPU render thread.
///
/// `pending_rig` is consumed (`take()`) on GPU upload so uncompressed RGBA8 pixel buffers
/// (hundreds of MB on 300+ layer characters) are immediately freed from CPU RAM.
#[derive(Default)]
pub struct Live2DRigSlot {
    pub revision: u64,
    /// Latest revision whose GPU resources have been installed.
    pub uploaded_revision: u64,
    pub runtime_meta: Option<Live2DRigRuntimeMeta>,
    pub source_path: Option<PathBuf>,
    pub pending_rig: Option<LoadedLive2DRig>,
}

pub type SharedLive2DRigHandle = Arc<Mutex<Live2DRigSlot>>;
