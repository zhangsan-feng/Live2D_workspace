//! Shared 2D skeleton authoring data, automatic skinning weights, and rig templates.
mod core;
pub(crate) mod hand_fingers;
pub use hand_fingers::{bind_hand_fingers, driver_value, finger_spread};
pub(crate) use hand_fingers::finger_curl;
mod legs;
mod spring;
mod template;
mod template_extra;
mod template_parts;
mod torso_drivers;
mod weights;

pub use core::*;
pub use legs::{ensure_leg_bones, is_leg_bone_name};
pub use spring::{BoneParamDriver, BoneSpringParams};
pub use template::{generate_arm_skeleton, generate_default_skeleton};
pub use template_extra::add_eye_pupil_bones;
pub use torso_drivers::{bind_torso_drivers, find_body_root, is_body_driver_param, rig_drives_body};
pub use weights::{auto_skin_for_bones, subtree_bones};
