//! Native Rust port of the `banana-live2d-player` 2.5D rigging, deformation, and motion kernel.

pub mod bones;
pub mod deformer;
pub mod head_turn;
pub mod layer_tree;
pub mod strand;
pub mod grip_glue;
pub mod hand3d;
pub mod keyforms;
pub mod manifest;
pub mod math;
pub mod motion;
pub mod params;
pub mod roles;
pub mod skeleton2d;

pub use deformer::{Live2DDeformState, Live2DDrawItem, Live2DFrameOutput, Live2DVertex};
pub use manifest::{
    AngleFade, ArmSwingConfig, EyeGazeConfig, Head9AxisConfig, Head9AxisDeformer, HeadRangeConfig,
    JawMeshConfig, MouthProfile, PartBlendMode, PartBounds, PartDrape, PartGrip, PartGripMode,
    PartMesh, PartMeta, PhysicsChainSpec, PhysicsIntensity, PhysicsNode, PhysicsOutput,
    PhysicsSignal, PhysicsTerm, RenderConfig, RigBlend, RigBlendDeformerTarget, RigBlendPartTarget,
    RigBustConfig, RigCapabilities, RigGlue, RigKeyforms, RigManifest, VertexBrush, VertexOffsets,
    VertexShape,
};
pub use motion::{
    Live2DMotionPlayer, MotionBeat, MotionClip, MotionKeyframe, builtin_motion_clips,
};
pub use params::{
    EXPRESSION_FX_PRESETS, EXPRESSION_PRESETS, ExpressionFxPreset, ExpressionPreset,
    Live2DParamDef, Live2DParams, Live2DPhysicsConfig, Live2DTrackingMode, PARAM_DEFINITIONS,
    VOWEL_PRESETS, VowelPreset, param_def, param_default, param_range, map_vtube_hand,
};
pub use roles::{
    PartRole, ResolvedRole, authored_opacity, follows_gaze, is_eye_role, is_mouth_role,
    moves_with_head, resolve_role,
};
