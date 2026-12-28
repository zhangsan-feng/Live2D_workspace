//! Native desktop pet window and integration (`avatar-pet`).
//!
//! Displays the active Live2D avatar directly on the desktop in a frameless,
//! per-pixel transparent window with global cursor eye-gaze tracking while
//! sharing unified scene and animation state via `avatar-pipeline`.

mod core;
pub mod external;
mod ui;

pub use external::{close_attached, open_attached, set_attached_click_through};
