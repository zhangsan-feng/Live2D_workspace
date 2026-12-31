//! Schema-2 Live2D rig manifest data structures (ported from `banana-live2d-player`).

use super::motion::MotionClip;

/// Bounding rectangle of a part in canvas pixel coordinates (Y-down).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PartBounds {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PartBlendMode {
    #[default]
    Normal,
    Multiply,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PartGripMode {
    Blend,
    Rigid,
    Pendulum,
}

#[derive(Debug, Clone, PartialEq)]
pub struct PartGrip {
    pub part: String,
    pub at: [f32; 2],
    pub part2: Option<String>,
    pub at2: Option<[f32; 2]>,
    pub mode: Option<PartGripMode>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AngleFadeAxis {
    pub min_opacity: f32,
    pub max_opacity: f32,
    pub fade_in_start: Option<f32>,
    pub fade_in_end: Option<f32>,
    pub fade_out_start: Option<f32>,
    pub fade_out_end: Option<f32>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AngleFade {
    pub x: Option<AngleFadeAxis>,
    pub y: Option<AngleFadeAxis>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct PartMesh {
    pub vertices: Vec<f32>,
    pub triangles: Vec<u16>,
    pub hash: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct PartDrape {
    pub cols: usize,
    pub rows: usize,
    pub weights: Vec<f32>,
    pub amp: Option<f32>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TwintailSwing {
    pub amp: f32,
    pub follow: Option<f32>,
    pub bend: Option<f32>,
}

/// Complete metadata for a single Live2D ArtMesh part.
#[derive(Debug, Clone)]
pub struct PartMeta {
    pub id: String,
    pub name: String,
    pub name_zh: String,
    pub group: String,
    pub z_index: f32,
    pub pivot: [f32; 2],
    pub mesh_cols: usize,
    pub mesh_rows: usize,
    pub src: String,
    pub bounds: PartBounds,
    pub visible: bool,
    pub opacity: f32,
    pub clip_by: Option<String>,
    pub clip_invert: bool,
    pub mask_only: bool,
    pub led_glow: Option<bool>,
    pub blend: PartBlendMode,
    pub role: Option<String>,
    pub side: Option<String>,
    pub role_as: Option<String>,
    pub grip: Option<PartGrip>,
    pub angle_opacity: Option<AngleFade>,
    pub mesh: Option<PartMesh>,
    pub drape: Option<PartDrape>,
    pub follow_body: f32,
    pub turn: super::head_turn::PartTurn,
    pub hair_mode: Option<String>,
    pub swing: Option<TwintailSwing>,
    /// Optional explicit multi-pose arm slot (`"down"`, `"raised"`, `"chest"`).
    /// Auto-detected from part ID (`arm_*_up*`, `arm_*_chest*`, etc.) when omitted.
    pub arm_pose: Option<String>,
    /// Optional canvas-space wrist anchor `[x, y]` on swapped raised/chest arm art
    /// for mounting a live 16-bone 3D hand.
    pub wrist_anchor: Option<[f32; 2]>,
    /// Optional unit direction `[dx, dy]` of the hand at `wrist_anchor` (defaults to `[0, -1]`).
    pub wrist_dir: Option<[f32; 2]>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RigBustConfig {
    pub left: [f32; 2],
    pub right: [f32; 2],
    pub radius: [f32; 2],
    pub amount: f32,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HeadRangeConfig {
    pub x: f32,
    pub y: f32,
    pub z: f32,
}

impl Default for HeadRangeConfig {
    fn default() -> Self {
        Self { x: 1.0, y: 1.0, z: 1.0 }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct JawMeshConfig {
    pub drop_px: f32,
    pub pivot_y: f32,
    pub width: f32,
    pub bottom_y: Option<f32>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MouthProfile {
    pub hinge_v: f32,
    pub open_gain: f32,
    pub form_gain: f32,
    pub round_gain: f32,
    pub press_gain: f32,
    pub shift_gain: f32,
    pub px_scale: f32,
    pub fallback_jaw_gain: f32,
}

impl Default for MouthProfile {
    fn default() -> Self {
        Self {
            hinge_v: 0.24,
            open_gain: 1.0,
            form_gain: 1.0,
            round_gain: 1.0,
            press_gain: 1.0,
            shift_gain: 1.0,
            px_scale: 1.0,
            fallback_jaw_gain: 1.0,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ArmSwingConfig {
    pub inward: f32,
    pub outward: f32,
    pub keep_in_frame: bool,
}

impl Default for ArmSwingConfig {
    fn default() -> Self {
        Self {
            inward: 0.25,
            outward: 0.25,
            keep_in_frame: false,
        }
    }
}

/// Keyform pose deltas (in canvas px) for warp or rotation deformers.
#[derive(Debug, Clone, PartialEq)]
pub struct KeyformPose {
    pub dx: Vec<f32>,
    pub dy: Vec<f32>,
    pub angle: Option<f32>,
    pub scale: Option<f32>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum KeyformInterpolation {
    #[default]
    Linear,
    Extended,
}

/// Parameter-driven multi-axis keyform grid.
#[derive(Debug, Clone, PartialEq)]
pub struct RigKeyforms {
    pub axes: Vec<String>,
    pub keys: Vec<Vec<f32>>,
    pub defaults: Vec<f32>,
    pub forms: Vec<Option<KeyformPose>>,
    pub interpolation: KeyformInterpolation,
}

/// Warp (4x4 Bezier or arbitrary lattice) or rotation deformer node.
#[derive(Debug, Clone, PartialEq)]
pub struct Head9AxisDeformer {
    pub turn: super::head_turn::PartTurn,
    pub id: String,
    pub parent: Option<String>,
    pub parts: Vec<String>,
    pub bounds: PartBounds,
    pub lattice: Option<[usize; 2]>,
    pub author_control: Option<[usize;2]>,
    pub is_rotation: bool,
    pub origin: Option<[f32; 2]>,
    pub keyforms: RigKeyforms,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Head9AxisConfig {
    pub parallax_scale: f32,
    pub deformers: Vec<Head9AxisDeformer>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct VertexBrush {
    pub at: [f32; 2],
    pub r: [f32; 2],
    pub move_xy: [f32; 2],
}

#[derive(Debug, Clone, PartialEq)]
pub struct VertexOffsets {
    pub idx: Vec<usize>,
    pub dx: Vec<f32>,
    pub dy: Vec<f32>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct VertexShape {
    pub brushes: Vec<VertexBrush>,
    pub offsets: Option<VertexOffsets>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct RigBlendDeformerTarget {
    pub deformer: usize,
    pub keyforms: RigKeyforms,
}

#[derive(Debug, Clone, PartialEq)]
pub struct RigBlendPartTarget {
    pub part: String,
    pub opacity: Vec<f32>,
    pub shapes: Option<Vec<VertexShape>>,
    pub mesh_hash: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct RigBlend {
    pub id: String,
    pub param: String,
    pub keys: Vec<f32>,
    pub deformers: Vec<RigBlendDeformerTarget>,
    pub parts: Vec<RigBlendPartTarget>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum GlueStrength {
    Constant(f32),
    Curve {
        param: String,
        keys: Vec<f32>,
        values: Vec<f32>,
    },
}

#[derive(Debug, Clone, PartialEq)]
pub struct RigGlue {
    pub id: String,
    pub a: String,
    pub b: String,
    pub near: f32,
    pub within: Option<PartBounds>,
    pub weight: f32,
    pub strength: GlueStrength,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PhysicsSignal {
    Breeze1,
    Breeze2,
    Aquatic,
    GravityX,
    GravityY,
    ShakeX,
    ShakeY,
}

impl PhysicsSignal {
    pub fn from_str(s: &str) -> Option<Self> {
        match s {
            "breeze1" => Some(Self::Breeze1),
            "breeze2" => Some(Self::Breeze2),
            "aquatic" => Some(Self::Aquatic),
            "gravityX" => Some(Self::GravityX),
            "gravityY" => Some(Self::GravityY),
            "shakeX" => Some(Self::ShakeX),
            "shakeY" => Some(Self::ShakeY),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct PhysicsTerm {
    pub param: Option<String>,
    pub signal: Option<PhysicsSignal>,
    pub weight: f32,
    pub center: Option<f32>,
    pub clamp: Option<f32>,
    pub abs: bool,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PhysicsNode {
    pub length: f32,
    pub reaction: f32,
    pub damping: f32,
    pub stiffness: f32,
    pub scale: f32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct PhysicsOutput {
    pub param: String,
    pub node: usize,
    pub clamp: Option<f32>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PhysicsIntensity {
    #[default]
    None,
    Cloth,
    Jelly,
    Ear,
}

#[derive(Debug, Clone, PartialEq)]
pub struct PhysicsChainSpec {
    pub strand: Option<super::strand::StrandSpec>,
    pub id: String,
    pub nodes: Vec<PhysicsNode>,
    pub angle: Vec<PhysicsTerm>,
    pub r#move: Vec<PhysicsTerm>,
    pub user_springs: bool,
    pub stiffness: f32,
    pub damping: f32,
    pub intensity: PhysicsIntensity,
    pub hair_tuning: bool,
    pub limit: Option<f32>,
    pub mix: f32,
    pub outputs: Vec<PhysicsOutput>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct EyeGazeConfig {
    pub iris_x: f32,
    pub iris_up_y: f32,
    pub iris_down_y: f32,
    pub pupil_x: f32,
    pub pupil_up_y: f32,
    pub pupil_down_y: f32,
    pub highlight_main_x: f32,
    pub highlight_main_y: f32,
    pub highlight_sub_x: f32,
    pub highlight_sub_y: f32,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BangsShadowConfig {
    pub alpha: f32,
    pub offset_y: f32,
    pub color: [f32; 3],
}

impl Default for BangsShadowConfig {
    fn default() -> Self {
        Self {
            alpha: 0.14,
            offset_y: 8.0,
            color: [0.24, 0.19, 0.42],
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HairPhysicsTuning {
    pub damping: f32,
    pub impulse: f32,
}

impl Default for HairPhysicsTuning {
    fn default() -> Self {
        Self { damping: 1.0, impulse: 1.0 }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct RenderConfig {
    pub rebound_profile: ReboundProfile,
    pub eye_lids: Option<EyeLids>,
    pub bangs_shadow: BangsShadowConfig,
    pub eye_gaze: Option<EyeGazeConfig>,
    pub collar_top: Option<f32>,
    pub shoulder_lift: f32,
    pub hair_physics: HairPhysicsTuning,
    pub front_hair_unified: bool,
    pub hair_hang: Option<f32>,
    pub eye_jelly_gain: f32,
    pub lash_wiggle: f32,
    pub cheek_curve: Option<f32>,
}

impl Default for RenderConfig {
    fn default() -> Self {
        Self {
            rebound_profile: ReboundProfile::default(),
            eye_lids: None,
            bangs_shadow: BangsShadowConfig::default(),
            eye_gaze: None,
            collar_top: None,
            shoulder_lift: 1.0,
            hair_physics: HairPhysicsTuning::default(),
            front_hair_unified: false,
            hair_hang: None,
            eye_jelly_gain: 1.0,
            lash_wiggle: 1.0,
            cheek_curve: None,
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct RigCapabilities {
    pub led_glow: bool,
    pub whale_tail: bool,
    pub head_fins: bool,
    pub cat_ears: bool,
    pub starry_eyes: bool,
    pub bust: bool,
    pub head9axis: bool,
    pub hand_gestures_r: bool,
    pub hand_gestures_l: bool,
    pub has_hand_peace: bool,
    pub arm_poses_r: bool,
    pub arm_poses_l: bool,
    pub has_arm_chest_r: bool,
    pub has_arm_chest_l: bool,
}

/// Parsed and validated Live2D character rig manifest (normalized to pixel coordinates).
#[derive(Debug, Clone)]
pub struct RigManifest {
    pub model_name: String,
    pub display_name: String,
    pub canvas_width: f32,
    pub canvas_height: f32,
    pub head_pivot: [f32; 2],
    pub neck_pivot: [f32; 2],
    pub eye_l_center: [f32; 2],
    pub eye_r_center: [f32; 2],
    pub mouth_center: [f32; 2],
    pub parts: Vec<PartMeta>,
    pub bust: Option<RigBustConfig>,
    pub head_range: Option<HeadRangeConfig>,
    pub hair_hang: Option<f32>,
    pub jaw_mesh: Option<JawMeshConfig>,
    pub mouth: MouthProfile,
    pub head9axis: Option<Head9AxisConfig>,
    pub blends: Vec<RigBlend>,
    pub glue: Vec<RigGlue>,
    pub arm_swing: ArmSwingConfig,
    pub physics: Option<Vec<PhysicsChainSpec>>,
    pub physics_fps: Option<f32>,
    pub render: RenderConfig,
    pub motions: Vec<MotionClip>,
    pub face_turn: super::head_turn::FaceTurn,
    pub yaw_limit: f32,
    pub capabilities: RigCapabilities,
}

#[derive(Debug, Clone, Copy, PartialEq, Default, serde::Deserialize)]
#[serde(rename_all="lowercase")]
pub enum ReboundProfile {
    #[default]
    Legacy,
    Responsive,
}

mod eye_lids;
pub use eye_lids::{EyeLids, LidCurves};
