//! Built-in 1x1 fallback textures and procedural prototype albedo/normal maps.

use avatar_core::TextureId;

use crate::{
    store::AssetStore,
    texture::{ColorSpace, TextureAsset},
};

/// 1x1 white sRGB fallback albedo texture.
pub fn default_white_albedo() -> TextureAsset {
    TextureAsset {
        id: TextureId::WHITE_ALBEDO,
        label: "default_white_albedo".to_owned(),
        width: 1,
        height: 1,
        color_space: ColorSpace::Srgb,
        rgba8: vec![255, 255, 255, 255],
    }
}

/// 1x1 flat linear normal map (`(0, 0, 1)` encoded as `[128, 128, 255, 255]`).
pub fn default_flat_normal() -> TextureAsset {
    TextureAsset {
        id: TextureId::FLAT_NORMAL,
        label: "default_flat_normal".to_owned(),
        width: 1,
        height: 1,
        color_space: ColorSpace::Linear,
        rgba8: vec![128, 128, 255, 255],
    }
}

/// 1x1 black sRGB fallback emissive texture.
pub fn default_black_emissive() -> TextureAsset {
    TextureAsset {
        id: TextureId::BLACK_EMISSIVE,
        label: "default_black_emissive".to_owned(),
        width: 1,
        height: 1,
        color_space: ColorSpace::Srgb,
        rgba8: vec![0, 0, 0, 255],
    }
}

/// Procedural soft-shaded albedo texture used by the v1 prototype avatar.
pub fn prototype_albedo_texture(size: u32) -> TextureAsset {
    let mut rgba8 = Vec::with_capacity((size * size * 4) as usize);
    let inv = 1.0 / (size.max(1) as f32);

    for y in 0..size {
        let v = (y as f32 + 0.5) * inv;
        for x in 0..size {
            let u = (x as f32 + 0.5) * inv;
            let dx = (u - 0.5) * 2.0;
            let dy = (v - 0.45) * 2.0;
            let radial = (1.0 - (dx * dx + dy * dy).sqrt() * 0.16).clamp(0.82, 1.0);
            let weave = 0.985 + 0.015 * ((u * 24.0).sin() * (v * 24.0).cos());
            let lum = (radial * weave * 255.0).round().clamp(0.0, 255.0) as u8;
            rgba8.extend_from_slice(&[lum, lum, lum, 255]);
        }
    }

    TextureAsset {
        id: TextureId::PROTOTYPE_ALBEDO,
        label: "prototype_albedo".to_owned(),
        width: size,
        height: size,
        color_space: ColorSpace::Srgb,
        rgba8,
    }
}

/// Procedural spherical-dome tangent-space normal map for vivid 2D real-time lighting.
pub fn prototype_normal_texture(size: u32) -> TextureAsset {
    let mut rgba8 = Vec::with_capacity((size * size * 4) as usize);
    let inv = 1.0 / (size.max(1) as f32);

    for y in 0..size {
        let v = (y as f32 + 0.5) * inv;
        for x in 0..size {
            let u = (x as f32 + 0.5) * inv;
            let nx = (u - 0.5) * 1.15;
            let ny = (0.5 - v) * 1.15;
            let nz_sq = (1.0 - nx * nx - ny * ny).max(0.20);
            let nz = nz_sq.sqrt();
            let inv_len = (nx * nx + ny * ny + nz * nz).sqrt().recip();

            let r = ((nx * inv_len * 0.5 + 0.5) * 255.0)
                .round()
                .clamp(0.0, 255.0) as u8;
            let g = ((ny * inv_len * 0.5 + 0.5) * 255.0)
                .round()
                .clamp(0.0, 255.0) as u8;
            let b = ((nz * inv_len * 0.5 + 0.5) * 255.0)
                .round()
                .clamp(0.0, 255.0) as u8;
            rgba8.extend_from_slice(&[r, g, b, 255]);
        }
    }

    TextureAsset {
        id: TextureId::PROTOTYPE_NORMAL,
        label: "prototype_normal".to_owned(),
        width: size,
        height: size,
        color_space: ColorSpace::Linear,
        rgba8,
    }
}

/// Builds an [`AssetStore`] populated with all fallback and v1 procedural textures.
pub fn build_default_store() -> AssetStore {
    let mut store = AssetStore::new();
    store.insert(default_white_albedo());
    store.insert(default_flat_normal());
    store.insert(default_black_emissive());
    store.insert(prototype_albedo_texture(128));
    store.insert(prototype_normal_texture(128));
    store
}
