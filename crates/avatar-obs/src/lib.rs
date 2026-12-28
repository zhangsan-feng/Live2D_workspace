//! OBS broadcast output channel adapter supporting both 2D Live2D and 3D-to-2D output.
//! Controlled strictly through `avatar-pipeline` and assembled by the root application.

mod core;
pub mod external;
mod ui;

pub use core::{OBS_RESOLUTION_PRESETS, OBS_WINDOW_TITLE};
pub use external::{close_attached, open_attached, resize_attached};
