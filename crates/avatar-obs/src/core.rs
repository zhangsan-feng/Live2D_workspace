//! Pure OBS broadcast output window metadata and resolution helpers.

use nsh_core::prelude::{Points, Size, px, size};

pub const OBS_WINDOW_ID: &str = "obs_broadcast_output";
pub const OBS_WINDOW_TITLE: &str = "Live2D Studio - OBS Output";

/// Common streaming canvas resolutions (landscape & vertical).
pub const OBS_RESOLUTION_PRESETS: &[(&str, u32, u32)] = &[
    ("720p 横屏", 1280, 720),
    ("1080p 横屏", 1920, 1080),
    ("720p 竖屏", 720, 1280),
    ("1080p 竖屏", 1080, 1920),
];

pub fn clamped_window_size(width: u32, height: u32) -> Size<Points> {
    let w = width.clamp(320, 3840) as f32;
    let h = height.clamp(240, 2160) as f32;
    size(px(w), px(h))
}
