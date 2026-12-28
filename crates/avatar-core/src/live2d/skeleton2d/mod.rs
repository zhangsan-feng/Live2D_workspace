//! Shared 2D skeleton authoring data, automatic skinning weights, and rig templates.
mod core;
mod template;
mod template_parts;
mod weights;

pub use core::*;
pub use template::generate_default_skeleton;
pub use weights::{auto_skin_for_bones, subtree_bones};
