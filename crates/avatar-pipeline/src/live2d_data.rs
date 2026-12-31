//! Summaries aggregated from the active Live2D rig for operation clients.
use std::sync::Arc;

use avatar_asset::live2d::{LoadedLive2DRig, RigBindPreview, build_bind_preview};
use avatar_core::live2d::{
    motion::studio_motion_clips,
    roles::{PartRole, resolve_role},
    skeleton2d::{SkeletonRig, generate_default_skeleton},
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
    pub role: PartRole,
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
    pub mesh_preview: Arc<MeshSourcePreview>,
}

/// Downsampled source artwork and exact runtime setup mesh in texture UV space.
#[derive(Debug, Clone, Default)]
pub struct MeshSourcePreview {
    pub width: u32,
    pub height: u32,
    pub rgba8: Arc<Vec<u8>>,
    pub vertices: Vec<[f32; 2]>,
    pub triangles: Vec<u16>,
}
impl MeshSourcePreview {
    fn from_texture(t: &avatar_asset::live2d::LoadedPartTexture, rig: &LoadedLive2DRig) -> Self {
        let scale = (256.0 / t.width.max(t.height).max(1) as f32).min(1.0);
        let width = (t.width as f32 * scale).round().max(1.0) as u32;
        let height = (t.height as f32 * scale).round().max(1.0) as u32;
        let mut rgba = Vec::with_capacity((width * height * 4) as usize);
        for y in 0..height {
            for x in 0..width {
                let i = ((y * t.height / height * t.width + x * t.width / width) * 4) as usize;
                if let Some(pixel) = t.rgba8_premul.get(i..i + 4) {
                    let a = pixel[3] as u32;
                    for &c in &pixel[..3] {
                        rgba.push(if a == 0 { 0 } else { ((c as u32 * 255 / a).min(255)) as u8 });
                    }
                    rgba.push(pixel[3]);
                } else {
                    rgba.extend_from_slice(&[0; 4]);
                }
            }
        }
        let mut preview = Self { width, height, rgba8: Arc::new(rgba), ..Default::default() };
        if let Some(p) = rig.manifest.parts.iter().find(|p| p.id == t.part_id) {
            use avatar_core::live2d::deformer::setup_mesh::*;
            let (_, _, mesh) = build_setup_mesh(&rig.manifest, p, is_grip_target(&rig.manifest, &p.id));
            preview.vertices = mesh.uvs.chunks_exact(2).map(|p| [p[0], p[1]]).collect();
            preview.triangles = mesh.indices;
        }
        preview
    }
}

/// Lightweight UI-side summary of an available motion clip.
#[derive(Debug, Clone)]
pub struct Live2DMotionInfo {
    pub name_zh: String,
    pub duration: f32,
    pub looping: bool,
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
    pub bind_preview: Option<Arc<RigBindPreview>>,
}

impl Default for Live2DUiMeta {
    fn default() -> Self {
        let builtin = studio_motion_clips()
            .into_iter()
            .map(|c| Live2DMotionInfo { name_zh: c.name_zh, duration: c.duration, looping: c.looping })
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
            bind_preview: None,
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
                role: resolve_role(&p.id, &p.group, p.role.as_deref(), p.side.as_deref(), p.role_as.as_deref()).role,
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
                mesh_preview: Arc::new(MeshSourcePreview::from_texture(t, rig)),
            })
            .collect();

        let player = avatar_core::Live2DMotionPlayer::studio_with_rig(&rig.manifest.motions);
        let motions = player
            .clips()
            .iter()
            .map(|clip| Live2DMotionInfo {
                name_zh: clip.name_zh.clone(),
                duration: clip.duration,
                looping: clip.looping,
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
            bind_preview: build_bind_preview(rig).map(Arc::new),
        }
    }
}
