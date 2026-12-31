//! Scene-level operating modes (2D/3D, Studio/Broadcast/DesktopPet, lighting, camera).

use crate::{
    lighting::LightRig,
    live2d::{Live2DParams, Live2DPhysicsConfig, Live2DTrackingMode},
    params::AvatarParams,
};

/// Active rendering dimension.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
pub enum RenderDimension {
    /// Custom 2D deformable mesh + texture + lighting pipeline.
    #[default]
    Mode2D,
    /// Independent 3D editor scene.
    Mode3D,
}

/// High-level product mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
pub enum DisplayMode {
    #[default]
    Studio,
    Broadcast,
    DesktopPet,
}

/// Backdrop clear strategy for the GPU viewport.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
pub enum BackgroundMode {
    #[default]
    WhiteGrid,
    StudioDark,
    Transparent,
    ChromaGreen,
}

impl BackgroundMode {
    pub fn clear_color_rgba(self) -> [f64; 4] {
        match self {
            // NSH GPU views receive sRGB-encoded colors.
            Self::WhiteGrid => [0.972, 0.976, 0.988, 1.0],
            Self::StudioDark => [0.16, 0.17, 0.20, 1.0],
            Self::Transparent => [0.0, 0.0, 0.0, 0.0],
            Self::ChromaGreen => [0.0, 0.69, 0.25, 1.0],
        }
    }

    pub fn from_index(index: u32) -> Self {
        match index {
            0 => Self::WhiteGrid,
            1 => Self::StudioDark,
            2 => Self::Transparent,
            3 => Self::ChromaGreen,
            _ => Self::WhiteGrid,
        }
    }

    pub fn as_index(self) -> u32 {
        match self {
            Self::WhiteGrid => 0,
            Self::StudioDark => 1,
            Self::Transparent => 2,
            Self::ChromaGreen => 3,
        }
    }
}

/// Runtime-only owner of the interactive Live2D cursor and simulation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Live2DInputOwner {
    #[default]
    Studio,
    DesktopPet,
}

/// Runtime-only output source rendered by a 2D/3D output channel (Desktop Pet / OBS).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
pub enum PetOutputSource {
    /// Follows the active workspace dimension (`Mode2D` -> Live2D, `Mode3D` -> 3D-to-2D).
    #[default]
    FollowWorkspace,
    /// Always outputs the 2D Live2D character.
    Live2D,
    /// Always outputs the 3D scene rendered as a clean 2D transparent character.
    Scene3DAs2D,
}

/// Shared 2D/3D output source selector reused by Desktop Pet, OBS, and MCP channels.
pub type ChannelOutputSource = PetOutputSource;

/// Backdrop mode for the dedicated OBS broadcast output channel.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
pub enum ObsBackdropMode {
    /// True per-pixel alpha = 0 transparent output (OBS Window Capture with Allow Transparency).
    #[default]
    Transparent,
    /// Standard chroma-key green screen (`#00B040`) with no editor grid.
    ChromaGreen,
}

/// Unified runtime configuration for the OBS broadcast output channel (supports both 2D & 3D).
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct ObsChannelState {
    pub active: bool,
    pub source: ChannelOutputSource,
    pub backdrop: ObsBackdropMode,
    pub width: u32,
    pub height: u32,
}

impl Default for ObsChannelState {
    fn default() -> Self {
        Self {
            active: false,
            source: ChannelOutputSource::FollowWorkspace,
            backdrop: ObsBackdropMode::Transparent,
            width: 1280,
            height: 720,
        }
    }
}

impl ObsChannelState {
    pub fn validated(self) -> Self {
        Self {
            active: self.active,
            source: self.source,
            backdrop: self.backdrop,
            width: self.width.clamp(320, 3840),
            height: self.height.clamp(240, 2160),
        }
    }
}

impl PetOutputSource {
    pub fn resolved_dimension(self, workspace: RenderDimension) -> RenderDimension {
        match self {
            Self::FollowWorkspace => workspace,
            Self::Live2D => RenderDimension::Mode2D,
            Self::Scene3DAs2D => RenderDimension::Mode3D,
        }
    }
}

/// State specific to the native 2D Live2D rendering & animation runtime.
#[derive(Debug, Clone)]
pub struct Live2DSceneState {
    pub layer_tree: std::sync::Arc<crate::live2d::layer_tree::LayerTree2D>,
    pub layer_tree_revision: u64,
    pub node_animation: crate::live2d::layer_tree::NodeAnimationPlayback,
    pub bones: std::sync::Arc<crate::live2d::bones::BoneRig>,
    pub legacy_bone_revision: u64,
    pub bone_pose: crate::live2d::bones::BonePose,
    pub skeleton: std::sync::Arc<crate::live2d::skeleton2d::SkeletonRig>,
    pub skeleton_revision: u64,
    pub skeleton_authored: std::sync::Arc<crate::live2d::skeleton2d::SkeletonPose>,
    pub skeleton_driven: std::sync::Arc<crate::live2d::skeleton2d::SkeletonPose>,
    pub skeleton_pose: std::sync::Arc<crate::live2d::skeleton2d::SkeletonPose>,
    pub tracking_mode: Live2DTrackingMode,
    pub natural_stand: crate::live2d::params::NaturalStandMotion,
    pub input_owner: Live2DInputOwner,
    /// Evaluated Live2D parameter snapshot consumed by the 2D deformer/renderer.
    pub params: Live2DParams,
    /// User/preset target parameter overrides blended before physics.
    pub manual_params: Live2DParams,
    pub physics: Live2DPhysicsConfig,
    pub active_expression: String,
    pub active_vowel: Option<String>,
    pub active_motion_index: usize,
    pub motion_request: u64,
    pub motion_clock: [f32; 2],
    pub motion_seek: Option<f32>,
    pub motion_loop_override: Option<bool>,
    pub motion_playing: bool,
    pub motion_speed: f32,
    pub show_wireframe: bool,
    pub head9axis_enabled: bool,
    /// Normalized cursor position in the 2D viewport `[-1, 1]`.
    pub pointer_norm: [f32; 2],
    pub pointer_active: bool,
    pub input: crate::input::InputState,
    pub tracking_settings: crate::input::TrackingSettings,
    /// Display name of the currently loaded Live2D rig (empty when no character is loaded).
    pub model_name: String,
    /// Incremented whenever a different Live2D rig is loaded.
    pub model_revision: u64,
    /// Incremented whenever layer visibility changes.
    pub layer_revision: u64,
    /// Elapsed runtime seconds for shader effects (LED glow, sparkle, etc.).
    pub elapsed_sec: f32,
    /// Hand gesture visibility overrides (`[left_idx, right_idx]`; `None` = rig default).
    pub hand_gesture_l: Option<usize>,
    pub hand_gesture_r: Option<usize>,
    /// Active expression FX overlay toggles (e.g. `tear`, `heart`, `gloom`, `blush_lines`, `sweat`, `anger`).
    pub active_fx: Vec<String>,
}

impl Default for Live2DSceneState {
    fn default() -> Self {
        Self {
            layer_tree: Default::default(),
            layer_tree_revision: 0,
            node_animation: Default::default(),
            bones: Default::default(),
            legacy_bone_revision: 0,
            bone_pose: Default::default(),
            skeleton: Default::default(),
            skeleton_revision: 0,
            skeleton_authored: Default::default(),
            skeleton_driven: Default::default(),
            skeleton_pose: Default::default(),
            tracking_mode: Live2DTrackingMode::default(),
            natural_stand: Default::default(),
            input_owner: Live2DInputOwner::Studio,
            params: Live2DParams::default(),
            manual_params: Live2DParams::default(),
            physics: Live2DPhysicsConfig::default(),
            active_expression: "default".to_owned(),
            active_vowel: None,
            active_motion_index: 0,
            motion_request: 0,
            motion_clock: [0.; 2],
            motion_seek: None,
            motion_loop_override: None,
            motion_playing: true,
            motion_speed: 1.0,
            show_wireframe: false,
            head9axis_enabled: true,
            pointer_norm: [0.0, 0.0],
            pointer_active: false,
            input: Default::default(),
            tracking_settings: Default::default(),
            model_name: String::new(),
            model_revision: 0,
            layer_revision: 0,
            elapsed_sec: 0.0,
            hand_gesture_l: None,
            hand_gesture_r: None,
            active_fx: Vec::new(),
        }
    }
}

/// Unified scene state shared between GUI, physics, and render pipelines.
#[derive(Debug, Clone)]
pub struct SceneState {
    pub dimension: RenderDimension,
    pub pet_output_source: PetOutputSource,
    pub obs_channel: ObsChannelState,
    pub display_mode: DisplayMode,
    pub background: BackgroundMode,
    pub auto_idle: bool,
    pub enable_physics: bool,
    pub zoom: f32,
    pub scene3d: crate::scene3d::Scene3D,
    pub offset: [f32; 2],
    pub params: AvatarParams,
    pub live2d: Live2DSceneState,
    pub lights: LightRig,
    /// Layer IDs currently hidden from the 2D scene outliner.
    pub hidden_layers: Vec<String>,
}

impl Default for SceneState {
    fn default() -> Self {
        Self {
            dimension: RenderDimension::Mode2D,
            pet_output_source: PetOutputSource::FollowWorkspace,
            obs_channel: ObsChannelState::default(),
            display_mode: DisplayMode::Studio,
            background: BackgroundMode::WhiteGrid,
            auto_idle: true,
            enable_physics: true,
            zoom: 1.0,
            scene3d: Default::default(),
            offset: [0.0, 0.0],
            params: AvatarParams::default(),
            live2d: Live2DSceneState::default(),
            lights: LightRig::studio(),
            hidden_layers: Vec::new(),
        }
    }
}

impl SceneState {
    /// Applies a display mode preset together with matching backdrop & lighting.
    pub fn set_display_mode(&mut self, mode: DisplayMode) {
        self.display_mode = mode;
        match mode {
            DisplayMode::Studio => {
                self.background = if self.dimension == RenderDimension::Mode2D {
                    BackgroundMode::WhiteGrid
                } else {
                    BackgroundMode::StudioDark
                };
                self.lights = LightRig::studio();
            }
            DisplayMode::Broadcast => {
                self.background = BackgroundMode::ChromaGreen;
                self.lights = LightRig::broadcast_neon();
            }
            DisplayMode::DesktopPet => {
                self.background = BackgroundMode::Transparent;
                self.lights = LightRig::desktop_pet_soft();
            }
        }
    }

    pub fn is_layer_visible(&self, layer_id: &str) -> bool {
        !self.hidden_layers.iter().any(|id| id == layer_id)
    }

    /// Toggles a 2D layer's visibility and returns the new `visible` state.
    pub fn toggle_layer_visibility(&mut self, layer_id: &str) -> bool {
        if let Some(pos) = self.hidden_layers.iter().position(|id| id == layer_id) {
            self.hidden_layers.remove(pos);
            true
        } else {
            self.hidden_layers.push(layer_id.to_owned());
            false
        }
    }
}
