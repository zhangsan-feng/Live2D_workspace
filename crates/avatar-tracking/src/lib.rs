//! Adapter for OpenPose BODY_25 + Face keypoints, or normalized avatar channels.
mod core;
mod pose;
pub use core::OpenPoseFrame;
pub use pose::{is_calibration_channel, transform_pose};
