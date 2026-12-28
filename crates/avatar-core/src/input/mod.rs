//! Shared input samples; no platform or device dependencies.
mod core;
mod tracking;
pub use core::{InputState, SystemInput};
pub use tracking::TrackingSettings;
