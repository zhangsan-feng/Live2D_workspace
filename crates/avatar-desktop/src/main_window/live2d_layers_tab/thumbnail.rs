//! Small source-art thumbnails; transparent textures keep their alpha and aspect ratio.
use nsh_core::{element::ImageSrc, prelude::*};

use super::super::widgets::*;
use avatar_pipeline::live2d_data::Live2DTextureInfo;

pub(super) const SIZE: u32 = 30;

pub(super) fn preview(tex: Option<&Live2DTextureInfo>, group: bool) -> View {
    let frame = view()
        .flex_none()
        .w(px(SIZE as f32))
        .h(px(SIZE as f32))
        .rounded(px(4.0))
        .bg(rgb(L2D_BG_CONTROL))
        .border(px(1.0))
        .border_color(rgb(L2D_BORDER_SOFT))
        .items_center()
        .justify_center()
        .overflow_hidden();
    let Some(tex) = tex else {
        return frame.child(
            text(if group { "▰" } else { "◇" })
                .text_xs()
                .text_color(rgb(L2D_TEXT_MUTED)),
        );
    };
    let img = &tex.mesh_preview;
    if img.width == 0 || img.height == 0 {
        return frame;
    }
    let scale = (SIZE - 4) as f32 / img.width.max(img.height) as f32;
    let width = (img.width as f32 * scale).round().max(1.0) as u32;
    let height = (img.height as f32 * scale).round().max(1.0) as u32;
    let mut pixels = Vec::with_capacity((width * height * 4) as usize);
    for y in 0..height {
        for x in 0..width {
            let src = ((y * img.height / height * img.width + x * img.width / width) * 4) as usize;
            pixels.extend_from_slice(img.rgba8.get(src..src + 4).unwrap_or(&[0, 0, 0, 0]));
        }
    }
    let src = ImageSrc::rgba(width, height, pixels).size(size(px(width as f32), px(height as f32)));
    frame.child(
        image(src)
            .w(px(width as f32))
            .h(px(height as f32))
            .pointer_events(PointerEvents::None),
    )
}
