//! Offscreen color + optional depth render targets (for 3D, clipping masks, and broadcast capture).

use crate::{context::EngineContext, wgpu};

/// Managed offscreen render target with optional depth attachment.
pub struct OffscreenTarget {
    pub color_texture: wgpu::Texture,
    pub color_view: wgpu::TextureView,
    pub depth_texture: Option<wgpu::Texture>,
    pub depth_view: Option<wgpu::TextureView>,
    pub width: u32,
    pub height: u32,
    pub format: wgpu::TextureFormat,
}

impl OffscreenTarget {
    pub fn new(
        ctx: &EngineContext<'_>,
        label: &str,
        width: u32,
        height: u32,
        format: wgpu::TextureFormat,
        with_depth: bool,
    ) -> Self {
        let w = width.max(1);
        let h = height.max(1);
        let size = wgpu::Extent3d {
            width: w,
            height: h,
            depth_or_array_layers: 1,
        };

        let color_texture = ctx.device.create_texture(&wgpu::TextureDescriptor {
            label: Some(label),
            size,
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                | wgpu::TextureUsages::TEXTURE_BINDING
                | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let color_view = color_texture.create_view(&wgpu::TextureViewDescriptor::default());

        let (depth_texture, depth_view) = if with_depth {
            let depth = ctx.device.create_texture(&wgpu::TextureDescriptor {
                label: Some("avatar_offscreen_depth"),
                size,
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Depth32Float,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
                view_formats: &[],
            });
            let view = depth.create_view(&wgpu::TextureViewDescriptor::default());
            (Some(depth), Some(view))
        } else {
            (None, None)
        };

        Self {
            color_texture,
            color_view,
            depth_texture,
            depth_view,
            width: w,
            height: h,
            format,
        }
    }

    /// Resizes the target only when dimensions or format change.
    pub fn ensure_size(
        &mut self,
        ctx: &EngineContext<'_>,
        label: &str,
        width: u32,
        height: u32,
        format: wgpu::TextureFormat,
        with_depth: bool,
    ) {
        let w = width.max(1);
        let h = height.max(1);
        if self.width == w
            && self.height == h
            && self.format == format
            && self.depth_texture.is_some() == with_depth
        {
            return;
        }
        *self = Self::new(ctx, label, w, h, format, with_depth);
    }
}
