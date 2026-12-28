//! Texture asset representation, PNG decoding, and premultiplied-alpha helpers.

use std::fmt;
use std::path::Path;

use avatar_core::TextureId;

/// Pixel color space; strictly separates sRGB color maps from linear data maps.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ColorSpace {
    /// Color textures such as Albedo / BaseColor / Emissive.
    Srgb,
    /// Data textures such as Normal / Roughness / Metallic / Clipping Mask.
    Linear,
}

/// Decoded RGBA8 texture ready to be uploaded by `avatar-render-engine`.
#[derive(Debug, Clone)]
pub struct TextureAsset {
    pub id: TextureId,
    pub label: String,
    pub width: u32,
    pub height: u32,
    pub color_space: ColorSpace,
    pub rgba8: Vec<u8>,
}

impl TextureAsset {
    /// Validates that the backing byte buffer matches `width * height * 4`.
    pub fn is_valid(&self) -> bool {
        self.width > 0
            && self.height > 0
            && self.rgba8.len() == (self.width as usize) * (self.height as usize) * 4
    }
}

/// Errors encountered while reading or decoding assets.
#[derive(Debug)]
pub enum AssetError {
    Io(std::io::Error),
    Decode(String),
}

impl fmt::Display for AssetError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(err) => write!(f, "asset I/O error: {err}"),
            Self::Decode(msg) => write!(f, "asset decode error: {msg}"),
        }
    }
}

impl std::error::Error for AssetError {}

impl From<std::io::Error> for AssetError {
    fn from(value: std::io::Error) -> Self {
        Self::Io(value)
    }
}

/// Decodes an in-memory PNG image into a [`TextureAsset`].
pub fn load_png_from_bytes(
    id: TextureId,
    label: impl Into<String>,
    bytes: &[u8],
    color_space: ColorSpace,
) -> Result<TextureAsset, AssetError> {
    let img = image::load_from_memory_with_format(bytes, image::ImageFormat::Png)
        .map_err(|e| AssetError::Decode(e.to_string()))?
        .to_rgba8();
    let (width, height) = img.dimensions();
    Ok(TextureAsset {
        id,
        label: label.into(),
        width,
        height,
        color_space,
        rgba8: img.into_raw(),
    })
}

/// Loads a PNG file from disk into a [`TextureAsset`].
pub fn load_png_from_path(
    id: TextureId,
    path: impl AsRef<Path>,
    color_space: ColorSpace,
) -> Result<TextureAsset, AssetError> {
    let path = path.as_ref();
    let bytes = std::fs::read(path)?;
    let label = path
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("texture.png");
    load_png_from_bytes(id, label, &bytes, color_space)
}

/// Converts straight RGBA8 pixels in-place to premultiplied alpha.
pub fn premultiply_alpha_in_place(rgba8: &mut [u8]) {
    for px in rgba8.chunks_exact_mut(4) {
        let a = px[3] as u16;
        px[0] = ((px[0] as u16 * a + 127) / 255) as u8;
        px[1] = ((px[1] as u16 * a + 127) / 255) as u8;
        px[2] = ((px[2] as u16 * a + 127) / 255) as u8;
    }
}

// Decode a local 3D color map (PNG/BMP/TGA) with bounded dimensions.
pub fn load_model_albedo(path: &Path) -> Result<TextureAsset, AssetError> {
    let mut reader = image::ImageReader::open(path)?;
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(8192);
    limits.max_image_height = Some(8192);
    limits.max_alloc = Some(300 * 1024 * 1024);
    reader.limits(limits);
    let img = reader
        .decode()
        .map_err(|e| AssetError::Decode(e.to_string()))?
        .to_rgba8();
    let (width, height) = img.dimensions();
    Ok(TextureAsset {
        id: TextureId::WHITE_ALBEDO,
        label: path.to_string_lossy().into_owned(),
        width,
        height,
        color_space: ColorSpace::Srgb,
        rgba8: img.into_raw(),
    })
}
