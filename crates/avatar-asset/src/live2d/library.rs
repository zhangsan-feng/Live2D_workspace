//! Native asset-library paths and portable references for GUI sessions.

use std::path::{Path, PathBuf};

/// Development uses the workspace root; release uses the executable directory,
/// matching the runtime data directory policy.
fn application_root() -> PathBuf {
    avatar_core::data_dir()
        .parent()
        .map(Path::to_path_buf)
        .unwrap_or_else(|| PathBuf::from("."))
}

pub fn application_models_dir() -> PathBuf {
    application_root().join("models")
}

/// Canonical destination for migrated and newly authored Live2D packages.
pub fn live2d_library_dir() -> PathBuf {
    application_models_dir().join("Live2D")
}

/// References inside the application's model directories are saved relative to
/// the application root. Explicitly imported external files remain absolute.
pub fn portable_live2d_reference(path: &Path) -> PathBuf {
    let root = application_root();
    let root = root.canonicalize().unwrap_or(root);
    let absolute = if path.is_absolute() {
        path.to_path_buf()
    } else {
        application_root().join(path)
    };
    let absolute = absolute.canonicalize().unwrap_or(absolute);
    portable_reference_under(&root, &absolute)
}

fn portable_reference_under(root: &Path, absolute: &Path) -> PathBuf {
    if let Ok(relative) = absolute.strip_prefix(root)
        && (relative.starts_with("models") || relative.starts_with("data/models"))
    {
        return relative.to_path_buf();
    }
    absolute.to_path_buf()
}

/// Resolve a saved model reference independently of the process working directory.
pub fn resolve_live2d_reference(path: &Path) -> PathBuf {
    resolve_reference_under(&application_root(), path)
}

fn resolve_reference_under(root: &Path, path: &Path) -> PathBuf {
    if path.is_absolute() {
        path.to_path_buf()
    } else {
        root.join(path)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn runtime_model_references_survive_workspace_relocation() {
        let root = application_root();
        let relative = Path::new("models/Live2D/character/uuid/project/package/model/rig.json");
        let absolute = root.join(relative);
        assert_eq!(portable_reference_under(&root, &absolute), relative);
        assert_eq!(resolve_reference_under(&root, relative), absolute);
        let relocated = root.join("another-installation");
        assert_eq!(
            resolve_reference_under(&relocated, relative),
            relocated.join(relative)
        );
        let external = root.join("external/rig.json");
        assert_eq!(portable_reference_under(&root, &external), external);
    }
}
