//! Shared 2D skeleton authoring data, automatic skinning weights, and rig templates.
mod core;
mod spring;
mod template;
mod template_extra;
mod template_parts;
mod weights;

pub use core::*;
pub use spring::{BoneParamDriver, BoneSpringParams};
pub use template::generate_default_skeleton;
pub use template_extra::add_eye_pupil_bones;
pub use weights::{auto_skin_for_bones, subtree_bones};
