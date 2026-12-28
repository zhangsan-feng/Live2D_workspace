//! CPU-side texture & asset loading, color-space tagging, and default fallbacks.

pub mod procedural;
pub mod store;
pub mod texture;

pub use procedural::{
    build_default_store, default_black_emissive, default_flat_normal, default_white_albedo,
};
pub use store::AssetStore;
pub use texture::{AssetError, ColorSpace, TextureAsset, load_png_from_bytes, load_png_from_path};

pub mod live2d;
pub mod model3d;
pub mod vmd;
