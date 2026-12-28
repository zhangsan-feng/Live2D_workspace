//! Typed event topics shared by all operation sources and subscribers.

/// Coalescible state-change notifications. Consumers read the latest snapshot
/// from the controller. Raw input, frame data, and operations are not events.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum PipelineTopic {
    Scene,
    Camera,
    Rig,
    Models3d,
    Layers,
    Tracking,
    InputOwner,
    ObsOutput,
    PoseActivity,
    Parameters,
    Motion,
    Timeline3D,
    Physics,
    Bones2D,
    RenderOptions,
}

impl PipelineTopic {
    /// Topics whose state can change together when loading a model or restoring a session.
    pub(crate) const RIG_CHANGED: &[Self] = &[
        Self::Rig,
        Self::Camera,
        Self::Layers,
        Self::Tracking,
        Self::PoseActivity,
        Self::Parameters,
        Self::Motion,
        Self::Physics,
        Self::Bones2D,
        Self::RenderOptions,
    ];

    pub(crate) const LIVE2D: &[Self] = &[
        Self::Camera,
        Self::Layers,
        Self::Tracking,
        Self::PoseActivity,
        Self::Parameters,
        Self::Motion,
        Self::Physics,
        Self::RenderOptions,
    ];
}
