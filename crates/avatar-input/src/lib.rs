//! Windows system-wide input polling, only in explicit SystemInput or desktop-pet gaze tracking.
mod external;
pub use external::{cursor_screen_position, is_left_mouse_down, sample};
