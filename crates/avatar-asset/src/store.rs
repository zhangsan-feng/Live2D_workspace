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
