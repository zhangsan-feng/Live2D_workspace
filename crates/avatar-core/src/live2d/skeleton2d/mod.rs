//! Shared 2D skeleton authoring data, automatic skinning weights, and rig templates.
mod core;
pub(crate) mod hand_fingers;
pub use hand_fingers::{bind_hand_fingers, driver_value, finger_spread};
pub(crate) use hand_fingers::finger_curl;
mod spring;
mod template;
mod template_extra;
mod template_parts;
mod weights;

pub use core::*;
pub use spring::{BoneParamDriver, BoneSpringParams};
pub use template::{generate_arm_skeleton, generate_default_skeleton};
pub use template_extra::add_eye_pupil_bones;
pub use weights::{auto_skin_for_bones, subtree_bones};
