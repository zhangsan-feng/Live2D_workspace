//! Texture mip generation and shared frame bind groups.
use super::*;

#[allow(clippy::too_many_arguments)]
pub(super) fn upload_texture_with_mips(
    ctx: &EngineContext<'_>,
    gpu_tex: &wgpu::Texture,
    base_rgba: &[u8],
    base_w: u32,
    base_h: u32,
    mip_levels: u32,
    scratch_a: &mut Vec<u8>,
    scratch_b: &mut Vec<u8>,
) -> usize {
    let write_level = |level: u32, pixels: &[u8], w: u32, h: u32| {
        ctx.queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: gpu_tex,
                mip_level: level,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            pixels,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(4 * w),
                rows_per_image: Some(h),
            },
            wgpu::Extent3d {
                width: w,
                height: h,
                depth_or_array_layers: 1,
            },
        );
    };

    write_level(0, base_rgba, base_w, base_h);
    let mut written = base_rgba.len();
    if mip_levels <= 1 {
        return written;
    }

    let mut cur_w = base_w;
    let mut cur_h = base_h;
    for level in 1..mip_levels {
        let next_w = (cur_w / 2).max(1);
        let next_h = (cur_h / 2).max(1);
        let dst_len = (next_w * next_h * 4) as usize;
        if level == 1 {
            scratch_a.resize(dst_len, 0);
            downsample_premul_2x(
                base_rgba,
                cur_w,
                cur_h,
                &mut scratch_a[..dst_len],
                next_w,
                next_h,
            );
            write_level(level, &scratch_a[..dst_len], next_w, next_h);
        } else if level % 2 == 0 {
            scratch_b.resize(dst_len, 0);
            downsample_premul_2x(
                scratch_a,
                cur_w,
                cur_h,
                &mut scratch_b[..dst_len],
                next_w,
                next_h,
            );
            write_level(level, &scratch_b[..dst_len], next_w, next_h);
        } else {
            scratch_a.resize(dst_len, 0);
            downsample_premul_2x(
                scratch_b,
                cur_w,
                cur_h,
                &mut scratch_a[..dst_len],
                next_w,
                next_h,
            );
            write_level(level, &scratch_a[..dst_len], next_w, next_h);
        }
        written += dst_len;
        cur_w = next_w;
        cur_h = next_h;
    }
    written
}

fn downsample_premul_2x(src: &[u8], sw: u32, sh: u32, dst: &mut [u8], dw: u32, dh: u32) {
    let sw_u = sw as usize;
    let sh_u = sh as usize;
    let dw_u = dw as usize;
    let dh_u = dh as usize;
    for y in 0..dh_u {
        let sy0 = (y * 2).min(sh_u - 1);
        let sy1 = (sy0 + 1).min(sh_u - 1);
        let row0 = sy0 * sw_u * 4;
        let row1 = sy1 * sw_u * 4;
        let drow = y * dw_u * 4;
        for x in 0..dw_u {
            let sx0 = (x * 2).min(sw_u - 1) * 4;
            let sx1 = ((x * 2 + 1).min(sw_u - 1)) * 4;
            let p00 = row0 + sx0;
            let p10 = row0 + sx1;
            let p01 = row1 + sx0;
            let p11 = row1 + sx1;
            let out = drow + x * 4;
            for c in 0..4 {
                let sum = src[p00 + c] as u32
                    + src[p10 + c] as u32
                    + src[p01 + c] as u32
                    + src[p11 + c] as u32;
                dst[out + c] = ((sum + 2) >> 2) as u8;
            }
        }
    }
}

pub(super) fn build_global_bg(
    ctx: &EngineContext<'_>,
    layout: &wgpu::BindGroupLayout,
    frame_uniform: &UniformBuffer<FrameUniform>,
    draw_pool: &DrawUniformPool,
    clip_mask_view: &wgpu::TextureView,
    label: &str,
) -> wgpu::BindGroup {
    ctx.device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some(label),
        layout,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: frame_uniform.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: draw_pool.binding_resource(),
            },
            wgpu::BindGroupEntry {
                binding: 2,
                resource: wgpu::BindingResource::TextureView(clip_mask_view),
            },
        ],
    })
}
