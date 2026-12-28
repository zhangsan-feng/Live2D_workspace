//! In-memory texture asset store with revision tracking for GPU synchronization.

use std::collections::HashMap;

use avatar_core::TextureId;

use crate::texture::TextureAsset;

/// Registry of CPU-side decoded textures with monotonic revision counter.
#[derive(Debug, Default, Clone)]
pub struct AssetStore {
    textures: HashMap<TextureId, TextureAsset>,
    revision: u64,
}

impl AssetStore {
    pub fn new() -> Self {
        Self::default()
    }

    /// Inserts or replaces a texture and advances the store revision.
    pub fn insert(&mut self, asset: TextureAsset) {
        debug_assert!(asset.is_valid(), "invalid texture buffer dimensions");
        self.textures.insert(asset.id, asset);
        self.revision = self.revision.wrapping_add(1);
    }

    pub fn get(&self, id: TextureId) -> Option<&TextureAsset> {
        self.textures.get(&id)
    }

    pub fn iter(&self) -> impl Iterator<Item = (&TextureId, &TextureAsset)> {
        self.textures.iter()
    }

    pub fn revision(&self) -> u64 {
        self.revision
    }

    pub fn len(&self) -> usize {
        self.textures.len()
    }

    pub fn is_empty(&self) -> bool {
        self.textures.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use avatar_core::TextureId;

    use crate::{ColorSpace, build_default_store};

    #[test]
    fn default_store_provides_valid_fallback_and_prototype_textures() {
        let store = build_default_store();
        assert_eq!(store.len(), 5);

        let albedo = store.get(TextureId::PROTOTYPE_ALBEDO).unwrap();
        assert_eq!(albedo.color_space, ColorSpace::Srgb);
        assert!(albedo.is_valid());

        let normal = store.get(TextureId::PROTOTYPE_NORMAL).unwrap();
        assert_eq!(normal.color_space, ColorSpace::Linear);
        assert!(normal.is_valid());
    }
}
