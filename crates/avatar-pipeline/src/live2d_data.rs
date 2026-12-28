//! Summaries aggregated from the active Live2D rig for operation clients.
use std::sync::Arc;

use avatar_asset::live2d::LoadedLive2DRig;
use avatar_core::{
    Live2DMotionPlayer,
    live2d::{
        builtin_motion_clips,
        skeleton2d::{SkeletonRig, generate_default_skeleton},
    },
};

/// Small selection snapshot; no mesh, texture, history or per-frame data.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ParameterSelection {
    pub expression: String,
    pub vowel: Option<String>,
    pub hand_l: Option<usize>,
    pub hand_r: Option<usize>,
    pub effects: Vec<String>,
}

/// Lightweight UI-side summary of a loaded Live2D part for the outliner.
#[derive(Debug, Clone)]
pub struct Live2DLayerInfo {
    pub id: String,
    pub name_zh: String,
    pub group: String,
    pub is_clipped: bool,
    /// Rest-space UV bounds in character canvas pixels.
    pub bounds: [f32; 4],
}

/// Lightweight UI-side summary of a loaded Live2D part texture.
#[derive(Debug, Clone)]
pub struct Live2DTextureInfo {
    pub part_id: String,
    pub width: u32,
    pub height: u32,
}

/// Lightweight UI-side summary of an available motion clip.
#[derive(Debug, Clone)]
pub struct Live2DMotionInfo {
    pub name_zh: String,
}

/// UI metadata cache updated whenever a new Live2D rig is installed or unloaded.
#[derive(Debug, Clone)]
pub struct Live2DUiMeta {
    pub loaded: bool,
    pub display_name: String,
    pub canvas_width: u32,
    pub canvas_height: u32,
    pub layers: Vec<Live2DLayerInfo>,
    pub textures: Vec<Live2DTextureInfo>,
    pub motions: Vec<Live2DMotionInfo>,
    /// Precomputed anatomical 2D shared-skeleton template derived from rig anchors.
    pub default_skeleton: Arc<SkeletonRig>,
}

impl Default for Live2DUiMeta {
    fn default() -> Self {
        let builtin = builtin_motion_clips()
            .into_iter()
            .map(|c| Live2DMotionInfo { name_zh: c.name_zh })
            .collect();
        Self {
            loaded: false,
            display_name: String::new(),
            canvas_width: 0,
            canvas_height: 0,
            layers: Vec::new(),
            textures: Vec::new(),
            motions: builtin,
            default_skeleton: Default::default(),
        }
    }
}

impl Live2DUiMeta {
    pub fn from_rig(rig: &LoadedLive2DRig) -> Self {
        let mut layers: Vec<Live2DLayerInfo> = rig
            .manifest
            .parts
            .iter()
            .map(|p| Live2DLayerInfo {
                id: p.id.clone(),
                name_zh: p.name_zh.clone(),
                group: p.group.clone(),
                is_clipped: p.clip_by.is_some(),
                bounds: [p.bounds.x, p.bounds.y, p.bounds.w, p.bounds.h],
            })
            .collect();
        // Display front-to-back in outliner (highest z first).
        layers.reverse();

        let textures: Vec<Live2DTextureInfo> = rig
            .textures
            .iter()
            .map(|t| Live2DTextureInfo {
                part_id: t.part_id.clone(),
                width: t.width,
                height: t.height,
            })
            .collect();

        let mut player = Live2DMotionPlayer::default();
        player.set_clips_with_rig(&rig.manifest.motions);
        let motions = player
            .clips()
            .iter()
            .map(|c| Live2DMotionInfo {
                name_zh: c.name_zh.clone(),
            })
            .collect();
        let default_skeleton = Arc::new(generate_default_skeleton(&rig.manifest));

        Self {
            loaded: true,
            display_name: rig.manifest.display_name.clone(),
            canvas_width: rig.manifest.canvas_width.round() as u32,
            canvas_height: rig.manifest.canvas_height.round() as u32,
            layers,
            textures,
            motions,
            default_skeleton,
        }
    }
}
