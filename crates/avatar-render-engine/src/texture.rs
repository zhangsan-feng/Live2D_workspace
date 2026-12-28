//! GPU texture allocation, color-space-aware format mapping, and revision-synced cache.

mod mipmap;

use std::collections::HashMap;

use avatar_asset::{AssetStore, ColorSpace, TextureAsset};
use avatar_core::TextureId;

use crate::{context::EngineContext, wgpu};

/// Uploaded GPU texture handle paired with its view and default linear sampler.
pub struct GpuTexture {
    pub texture: wgpu::Texture,
    pub view: wgpu::TextureView,
    pub sampler: wgpu::Sampler,
    pub width: u32,
    pub height: u32,
    pub color_space: ColorSpace,
}

impl GpuTexture {
    /// Uploads a CPU [`TextureAsset`] to the GPU preserving sRGB vs Linear color space.
    pub fn from_asset(ctx: &EngineContext<'_>, asset: &TextureAsset) -> Self {
        Self::upload(ctx, asset, false)
    }

    /// Uploads a 3D material texture with a complete trilinear mip chain.
    pub fn from_asset_mipmapped(ctx: &EngineContext<'_>, asset: &TextureAsset) -> Self {
        Self::upload(ctx, asset, true)
    }

    fn upload(ctx: &EngineContext<'_>, asset: &TextureAsset, mipmapped: bool) -> Self {
        let format = match asset.color_space {
            ColorSpace::Srgb => wgpu::TextureFormat::Rgba8UnormSrgb,
            ColorSpace::Linear => wgpu::TextureFormat::Rgba8Unorm,
        };

        let size = wgpu::Extent3d {
            width: asset.width.max(1),
            height: asset.height.max(1),
            depth_or_array_layers: 1,
        };

        let mip_count = if mipmapped {
            u32::BITS - size.width.max(size.height).leading_zeros()
        } else {
            1
        };
        let texture = ctx.device.create_texture(&wgpu::TextureDescriptor {
            label: Some(&asset.label),
            size,
            mip_level_count: mip_count,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });

        let mut extent = size;
        let mut mip = Vec::new();
        for level in 0..mip_count {
            let pixels = if level == 0 {
                &asset.rgba8[..]
            } else {
                &mip[..]
            };
            ctx.queue.write_texture(
                wgpu::TexelCopyTextureInfo {
                    texture: &texture,
                    mip_level: level,
                    origin: wgpu::Origin3d::ZERO,
                    aspect: wgpu::TextureAspect::All,
                },
                pixels,
                wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(4 * extent.width),
                    rows_per_image: Some(extent.height),
                },
                extent,
            );
            if level + 1 < mip_count {
                mip = mipmap::downsample(pixels, extent.width, extent.height, asset.color_space);
                extent.width = (extent.width / 2).max(1);
                extent.height = (extent.height / 2).max(1);
            }
        }

        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        let sampler = ctx.device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("avatar_linear_sampler"),
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            address_mode_w: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::MipmapFilterMode::Linear,
            ..Default::default()
        });

        Self {
            texture,
            view,
            sampler,
            width: size.width,
            height: size.height,
            color_space: asset.color_space,
        }
    }
}

/// Manages GPU textures synchronized against an [`AssetStore`].
#[derive(Default)]
pub struct TextureCache {
    entries: HashMap<TextureId, GpuTexture>,
    synced_revision: u64,
}

impl TextureCache {
    pub fn new() -> Self {
        Self::default()
    }

    /// Uploads all textures whenever the CPU [`AssetStore`] revision advances.
    pub fn sync_from_store(&mut self, ctx: &EngineContext<'_>, store: &AssetStore) -> bool {
        if self.synced_revision == store.revision() && !self.entries.is_empty() {
            return false;
        }
        self.entries.clear();
        for (&id, asset) in store.iter() {
            self.entries.insert(id, GpuTexture::from_asset(ctx, asset));
        }
        self.synced_revision = store.revision();
        true
    }

    pub fn get(&self, id: TextureId) -> Option<&GpuTexture> {
        self.entries.get(&id)
    }

    /// Resolves a texture ID with a guaranteed fallback ID.
    pub fn get_or_fallback(&self, id: TextureId, fallback: TextureId) -> Option<&GpuTexture> {
        self.entries
            .get(&id)
            .or_else(|| self.entries.get(&fallback))
    }
}
