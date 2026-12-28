//! Local pack ownership, manifest paths and safe resource lookup.
use super::Live2DAssetError;
use serde_json::Value;
use std::path::{Component, Path, PathBuf};

fn relative_path(src: &str) -> Option<PathBuf> {
    let src = src.trim().strip_prefix("./").unwrap_or(src.trim());
    if src.is_empty()
        || src.contains([':', '\\'])
        || src
            .split('/')
            .any(|s| s == ".." || s == "." || s.is_empty())
    {
        return None;
    }
    let p = PathBuf::from(src);
    p.components()
        .all(|c| matches!(c, Component::Normal(_)))
        .then_some(p)
}

pub(super) fn owner(dir: &Path) -> PathBuf {
    if let Some(pack) = dir.ancestors().find(|p| p.join("pack.json").is_file()) {
        return pack.to_path_buf();
    }
    if dir.file_name().is_some_and(|n| n == "model") {
        return dir.parent().unwrap_or(dir).to_path_buf();
    }
    dir.to_path_buf()
}

/// Existing files must remain in the owning package, including symlink targets.
fn contained_existing(root: &Path, candidate: &Path) -> bool {
    let (Ok(root), Ok(candidate)) = (root.canonicalize(), candidate.canonicalize()) else {
        return false;
    };
    candidate.starts_with(&root)
        && candidate.is_file()
        && candidate.parent().is_some_and(|dir| {
            let nearest = dir.ancestors().find(|p| p.join("pack.json").is_file());
            nearest.is_none_or(|p| p == root)
        })
}

pub(super) struct TextureResolver {
    dir: PathBuf,
    root: PathBuf,
    asset_base: Option<PathBuf>,
}

impl TextureResolver {
    pub(super) fn new(dir: &Path) -> Self {
        let root = owner(dir);
        let asset_base = manifest(&root).and_then(|m| relative_path(m.get("assetBase")?.as_str()?));
        Self {
            dir: dir.to_path_buf(),
            root,
            asset_base,
        }
    }

    pub(super) fn resolve(&self, src: &str) -> Result<Option<PathBuf>, Live2DAssetError> {
        if src.trim().is_empty() {
            return Ok(None);
        }
        let relative = relative_path(src)
            .ok_or_else(|| Live2DAssetError::Parse(format!("Unsafe local texture path: {src}")))?;
        let candidates = if let Some(local) = self
            .asset_base
            .as_ref()
            .and_then(|base| relative.strip_prefix(base).ok())
        {
            vec![self.root.join(local), self.dir.join(local)]
        } else {
            vec![self.dir.join(&relative), self.root.join(&relative)]
        };
        for path in candidates {
            if path.exists() {
                if contained_existing(&self.root, &path) {
                    return Ok(Some(path));
                }
                return Err(Live2DAssetError::Parse(format!(
                    "Texture outside owning package: {src}"
                )));
            }
        }
        Err(Live2DAssetError::Io(format!("Missing texture: {src}")))
    }
}

pub(super) fn resolve_texture(dir: &Path, src: &str) -> Result<Option<PathBuf>, Live2DAssetError> {
    TextureResolver::new(dir).resolve(src)
}

fn manifest(root: &Path) -> Option<Value> {
    serde_json::from_str(&std::fs::read_to_string(root.join("pack.json")).ok()?).ok()
}

pub(super) fn pack_rig(root: &Path) -> Option<PathBuf> {
    let value = manifest(root)?;
    let relative = relative_path(value.get("rig")?.as_str()?)?;
    let p = root.join(relative);
    contained_existing(root, &p).then_some(p)
}

pub(super) fn pack_avatar(root: &Path) -> Option<PathBuf> {
    let value = manifest(root)?;
    value
        .get("avatar")?
        .get("candidates")?
        .as_array()?
        .iter()
        .find_map(|v| {
            let candidate = root.join(relative_path(v.as_str()?)?);
            contained_existing(root, &candidate).then_some(candidate)
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn existing_workspace_rigs_have_valid_owned_texture_paths() {
        for rig in super::super::discover_live2d_rigs() {
            let text = std::fs::read_to_string(&rig.rig_path).unwrap();
            let parsed = super::super::parse_rig_manifest_str(&text, &rig.model_name).unwrap();
            let paths = TextureResolver::new(rig.rig_path.parent().unwrap());
            for part in parsed.parts {
                paths.resolve(&part.src).unwrap_or_else(|err| {
                    panic!("{} / {}: {err}", rig.rig_path.display(), part.id)
                });
            }
        }
    }

    #[test]
    fn rejects_traversal_and_windows_absolute_paths() {
        for bad in [
            "../x.png",
            "/x.png",
            "C:/x.png",
            "a/../x.png",
            "a/./x.png",
            "https://x",
            "a\\x",
        ] {
            assert!(relative_path(bad).is_none(), "{bad}");
        }
        assert_eq!(
            relative_path("./model/parts/x.png"),
            Some(PathBuf::from("model/parts/x.png"))
        );
    }
    #[test]
    fn resolves_manifest_and_thumbnail_without_sibling_fallback() {
        let root = std::env::temp_dir().join(format!("avatar-pack-test-{}", std::process::id()));
        let pack = root.join("a");
        let other = root.join("b");
        std::fs::create_dir_all(pack.join("model")).unwrap();
        std::fs::create_dir_all(&other).unwrap();
        std::fs::write(pack.join("pack.json"), r#"{"rig":"model/custom.json","assetBase":"./characters/a","avatar":{"candidates":["missing.png","model/face.png"]}}"#).unwrap();
        std::fs::write(pack.join("model/custom.json"), "{}").unwrap();
        std::fs::write(pack.join("model/face.png"), "").unwrap();
        std::fs::write(other.join("face.png"), "").unwrap();
        assert_eq!(pack_rig(&pack), Some(pack.join("model/custom.json")));
        assert_eq!(pack_avatar(&pack), Some(pack.join("model/face.png")));
        assert_eq!(
            resolve_texture(&pack.join("model"), "./characters/a/model/face.png").unwrap(),
            Some(pack.join("model/face.png"))
        );
        assert!(resolve_texture(&pack.join("model"), "../b/face.png").is_err());
        assert!(resolve_texture(&pack.join("model"), "missing.png").is_err());
        std::fs::remove_dir_all(root).unwrap();
    }
}
