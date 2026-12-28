//! GPU-agnostic material and texture handle descriptions.

/// Stable handle referencing a texture stored in `avatar-asset` and uploaded by `avatar-render-engine`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct TextureId(pub u32);

impl TextureId {
    /// Built-in 1x1 white sRGB fallback texture.
    pub const WHITE_ALBEDO: Self = Self(0);
    /// Built-in 1x1 flat linear normal texture (`[128, 128, 255, 255]`).
    pub const FLAT_NORMAL: Self = Self(1);
    /// Built-in 1x1 black sRGB emissive fallback texture.
    pub const BLACK_EMISSIVE: Self = Self(2);
    /// Procedural prototype albedo texture.
    pub const PROTOTYPE_ALBEDO: Self = Self(3);
    /// Procedural prototype normal map texture.
    pub const PROTOTYPE_NORMAL: Self = Self(4);
}

/// Alpha / color compositing mode for 2D & 3D materials.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum BlendMode {
    /// Standard premultiplied alpha blending (compatible with `nsh-gpu`).
    #[default]
    AlphaPremultiplied,
    /// Additive glow (highlights, magic effects).
    Additive,
    /// Multiply shading (Live2D shadow overlays).
    Multiply,
}

/// Target shading model used by `avatar-render-pipeline`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ShadingModel {
    /// Pure textured / vertex-colored output without scene lighting.
    Unlit,
    /// 2D normal-mapped lighting + rim light (ideal for stylized Live2D + live-stream lights).
    #[default]
    Lit2D,
    /// Reserved 3D anime/VRM MToon shading.
    Toon3D,
    /// Reserved 3D physically based rendering.
    Pbr3D,
}

/// Material descriptor binding texture maps and lighting response parameters.
#[derive(Debug, Clone, PartialEq)]
pub struct MaterialDesc {
    pub id: u32,
    pub name: String,
    pub albedo_tex: TextureId,
    pub normal_tex: TextureId,
    pub emissive_tex: TextureId,
    /// Linear tint multiplier RGBA.
    pub tint: [f32; 4],
    /// Emissive intensity RGB.
    pub emissive_factor: [f32; 3],
    /// Strength of normal-map perturbation (`0.0..=2.0`).
    pub normal_strength: f32,
    /// Strength of view-facing rim light (`0.0..=2.0`).
    pub rim_strength: f32,
    /// Rim highlight RGB tint.
    pub rim_color: [f32; 3],
    pub shading: ShadingModel,
    pub blend: BlendMode,
}

impl Default for MaterialDesc {
    fn default() -> Self {
        Self {
            id: 0,
            name: "default".to_owned(),
            albedo_tex: TextureId::WHITE_ALBEDO,
            normal_tex: TextureId::FLAT_NORMAL,
            emissive_tex: TextureId::BLACK_EMISSIVE,
            tint: [1.0, 1.0, 1.0, 1.0],
            emissive_factor: [0.0, 0.0, 0.0],
            normal_strength: 1.0,
            rim_strength: 0.35,
            rim_color: [0.65, 0.82, 1.0],
            shading: ShadingModel::Lit2D,
            blend: BlendMode::AlphaPremultiplied,
        }
    }
}
