//! Compact bind-space character composite for the bone editor. Built once from
//! already decoded rig textures; never reads the live GPU or changes the model.
use super::{LoadedLive2DRig, LoadedPartTexture};
use avatar_core::live2d::{
    Live2DParams,
    deformer::{Live2DDeformState, Live2DFrameOutput},
    manifest::{PartBlendMode, PartBounds},
};

#[derive(Debug, Clone)]
pub struct RigBindPreview {
    pub width: u32,
    pub height: u32,
    pub rgba8: Vec<u8>,
    /// Cropped image rectangle in the original rig canvas coordinates.
    pub bounds: [f32; 4],
}

fn sample(texture: &LoadedPartTexture, b: PartBounds, x: f32, y: f32) -> [f32; 4] {
    if b.w <= 0.0 || b.h <= 0.0 || texture.width == 0 || texture.height == 0 {
        return [0.0; 4];
    }
    let u = (x - b.x) / b.w;
    let v = (y - b.y) / b.h;
    if !(0.0..1.0).contains(&u) || !(0.0..1.0).contains(&v) {
        return [0.0; 4];
    }
    let ix = (u * texture.width as f32) as usize;
    let iy = (v * texture.height as f32) as usize;
    let i = (iy * texture.width as usize + ix) * 4;
    texture
        .rgba8_premul
        .get(i..i + 4)
        .map_or([0.0; 4], |p| std::array::from_fn(|c| p[c] as f32 / 255.0))
}

pub fn build_bind_preview(rig: &LoadedLive2DRig) -> Option<RigBindPreview> {
    let m = &rig.manifest;
    if m.canvas_width <= 0.0
        || m.canvas_height <= 0.0
        || !m.canvas_width.is_finite()
        || !m.canvas_height.is_finite()
        || rig.textures.len() != m.parts.len()
    {
        return None;
    }
    // Evaluate default visibility and draw order (neutral eyes, mouth and hand
    // variants). The artwork itself stays in bind coordinates for editing.
    let mut deformer = Live2DDeformState::new(m.clone());
    let mut frame = Live2DFrameOutput::default();
    deformer.evaluate(&Live2DParams::default(), 0.0, true, &[], &mut frame);
    let scale = (720.0 / m.canvas_width.max(m.canvas_height)).min(1.0);
    let width = (m.canvas_width * scale).ceil().max(1.0) as usize;
    let height = (m.canvas_height * scale).ceil().max(1.0) as usize;
    let mut pixels = vec![[0.0_f32; 4]; width * height];
    for draw in &frame.draw_items {
        let i = draw.part_index;
        let part = &m.parts[i];
        let texture = &rig.textures[i];
        let b = part.bounds;
        let x0 = (b.x * scale).floor().clamp(0.0, width as f32) as usize;
        let x1 = ((b.x + b.w) * scale).ceil().clamp(0.0, width as f32) as usize;
        let y0 = (b.y * scale).floor().clamp(0.0, height as f32) as usize;
        let y1 = ((b.y + b.h) * scale).ceil().clamp(0.0, height as f32) as usize;
        for y in y0..y1 {
            let py = (y as f32 + 0.5) / scale;
            for x in x0..x1 {
                let px = (x as f32 + 0.5) / scale;
                let mut src = sample(texture, b, px, py);
                if src[3] <= 0.0 {
                    continue;
                }
                let mask = draw.clip_by_index.map_or(1.0, |mi| {
                    let a = sample(&rig.textures[mi], m.parts[mi].bounds, px, py)[3];
                    if draw.clip_invert { 1.0 - a } else { a }
                });
                let opacity = draw.opacity.clamp(0.0, 1.0) * mask;
                for c in &mut src {
                    *c *= opacity;
                }
                let dest = &mut pixels[y * width + x];
                let inv = 1.0 - src[3];
                if draw.blend == PartBlendMode::Multiply {
                    for c in 0..3 {
                        dest[c] = dest[c] * (inv + src[c]) + src[c] * (1.0 - dest[3]);
                    }
                } else {
                    for c in 0..3 {
                        dest[c] = src[c] + dest[c] * inv;
                    }
                }
                dest[3] = src[3] + dest[3] * inv;
            }
        }
    }
    let (mut x0, mut y0, mut x1, mut y1) = (width, height, 0, 0);
    for (i, p) in pixels.iter().enumerate() {
        if p[3] > 0.01 {
            let (x, y) = (i % width, i / width);
            x0 = x0.min(x);
            y0 = y0.min(y);
            x1 = x1.max(x + 1);
            y1 = y1.max(y + 1);
        }
    }
    if x0 >= x1 || y0 >= y1 {
        return None;
    }
    let mut rgba8 = Vec::with_capacity((x1 - x0) * (y1 - y0) * 4);
    for y in y0..y1 {
        for p in &pixels[y * width + x0..y * width + x1] {
            for c in 0..3 {
                // A muted bind reference lets colored bones remain readable.
                let straight = if p[3] > 1e-6 { p[c] / p[3] } else { 0.0 };
                rgba8.push((straight.clamp(0.0, 1.0) * 255.0).round() as u8);
            }
            rgba8.push((p[3].clamp(0.0, 1.0) * 190.0).round() as u8);
        }
    }
    Some(RigBindPreview {
        width: (x1 - x0) as u32,
        height: (y1 - y0) as u32,
        rgba8,
        bounds: [
            x0 as f32 / scale,
            y0 as f32 / scale,
            (x1 - x0) as f32 / scale,
            (y1 - y0) as f32 / scale,
        ],
    })
}
