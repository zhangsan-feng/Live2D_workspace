//! Live2D `rig.json` parser, parallel PNG texture loader, and local character pack discovery.

mod artwork;
mod bind_preview;
mod head_turn;
mod strand;
pub mod decontaminate;
mod library;
pub mod loader;
pub mod mirror;
mod pack;
pub mod parse_blends_glue;
pub mod parse_deformers;
pub mod parse_physics_motions;
pub mod parser;

use std::fmt;

pub use bind_preview::{RigBindPreview, build_bind_preview};
pub use library::{
    application_models_dir, live2d_library_dir, portable_live2d_reference, resolve_live2d_reference,
};
pub use loader::{
    DiscoveredLive2DRig, LoadedLive2DRig, LoadedPartTexture, RigThumbnail, discover_live2d_rigs,
    load_live2d_rig_cancellable, load_live2d_rig_from_path, premultiply_alpha_in_place,
    resolve_part_texture_path,
};
pub use parser::parse_rig_manifest_str;

#[derive(Debug, Clone)]
pub enum Live2DAssetError {
    Io(String),
    Parse(String),
    Decode(String),
}

impl fmt::Display for Live2DAssetError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(msg) => write!(f, "Live2D I/O 错误: {msg}"),
            Self::Parse(msg) => write!(f, "Live2D rig.json 解析错误: {msg}"),
            Self::Decode(msg) => write!(f, "Live2D 纹理解码错误: {msg}"),
        }
    }
}

impl std::error::Error for Live2DAssetError {}
