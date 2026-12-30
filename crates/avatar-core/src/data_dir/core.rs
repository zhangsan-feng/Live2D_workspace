//! Internal kernel for resolving and initializing the runtime `data` directory.

use std::{
    fs, io,
    path::{Path, PathBuf},
};

/// Folder name used to store application runtime data.
pub(crate) const DATA_DIR_NAME: &str = "data";

/// Build-profile strategy used to locate the runtime `data` directory.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DataDirMode {
    /// Development (`debug_assertions`): stored under the workspace source root (`<repo>/data`).
    Development,
    /// Release (`not(debug_assertions)`): stored alongside the executable (`<exe_dir>/data`).
    Release,
}

impl DataDirMode {
    /// Human-readable label describing the active data directory strategy.
    pub fn label(self) -> &'static str {
        match self {
            Self::Development => "开发模式（代码目录）",
            Self::Release => "发布模式（二进制同级目录）",
        }
    }
}

/// Resolved runtime data directory handle with helper methods for subpaths and initialization.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RuntimeDataPaths {
    root: PathBuf,
    mode: DataDirMode,
}

impl RuntimeDataPaths {
    /// Constructs a handle from an explicit root and mode.
    pub fn new(root: PathBuf, mode: DataDirMode) -> Self {
        Self { root, mode }
    }

    /// Returns the resolved `data` directory path.
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// Returns whether the path was resolved in development or release mode.
    pub fn mode(&self) -> DataDirMode {
        self.mode
    }

    /// Joins a relative path beneath the `data` directory.
    pub fn join(&self, relative: impl AsRef<Path>) -> PathBuf {
        self.root.join(relative)
    }

    /// Ensures the `data` root directory exists on disk.
    pub fn ensure_root(&self) -> io::Result<&Path> {
        fs::create_dir_all(&self.root)?;
        Ok(&self.root)
    }

    /// Ensures a subdirectory beneath `data` exists on disk and returns its path.
    pub fn ensure_subdir(&self, relative: impl AsRef<Path>) -> io::Result<PathBuf> {
        let dir = self.root.join(relative);
        fs::create_dir_all(&dir)?;
        Ok(dir)
    }
}

/// Returns the active build profile's data directory mode.
pub(crate) const fn current_mode() -> DataDirMode {
    if cfg!(debug_assertions) {
        DataDirMode::Development
    } else {
        DataDirMode::Release
    }
}

/// Walks upward from `manifest_dir` to locate the workspace root containing `[workspace]`.
pub(crate) fn find_workspace_root(manifest_dir: &Path) -> Option<PathBuf> {
    let mut fallback_cargo_root = None;
    for ancestor in manifest_dir.ancestors() {
        let cargo_toml = ancestor.join("Cargo.toml");
        if cargo_toml.is_file() {
            fallback_cargo_root = Some(ancestor.to_path_buf());
            if let Ok(content) = fs::read_to_string(&cargo_toml)
                && content.lines().any(|line| line.trim() == "[workspace]")
            {
                return Some(ancestor.to_path_buf());
            }
        }
    }
    fallback_cargo_root
}

/// Resolves `<workspace_root>/data` for development builds, falling back gracefully
/// if the compile-time source directory is unavailable at runtime.
pub(crate) fn resolve_dev_data_dir(
    manifest_dir: &Path,
    current_dir: Option<&Path>,
    exe_path: Option<&Path>,
) -> PathBuf {
    if let Some(root) = find_workspace_root(manifest_dir) {
        return root.join(DATA_DIR_NAME);
    }
    if manifest_dir.is_dir() {
        return manifest_dir.join(DATA_DIR_NAME);
    }
    if let Some(cwd) = current_dir {
        return cwd.join(DATA_DIR_NAME);
    }
    if let Some(exe_dir) = exe_path.and_then(Path::parent) {
        return exe_dir.join(DATA_DIR_NAME);
    }
    PathBuf::from(DATA_DIR_NAME)
}

/// Resolves `<exe_dir>/data` for release builds, falling back to `current_dir` only if
/// the executable path cannot be queried.
pub(crate) fn resolve_release_data_dir(
    exe_path: Option<&Path>,
    current_dir: Option<&Path>,
) -> PathBuf {
    if let Some(exe_dir) = exe_path.and_then(Path::parent) {
        return exe_dir.join(DATA_DIR_NAME);
    }
    if let Some(cwd) = current_dir {
        return cwd.join(DATA_DIR_NAME);
    }
    PathBuf::from(DATA_DIR_NAME)
}

/// Resolves the `data` directory for an explicit mode (used by both runtime API and tests).
pub(crate) fn resolve_data_dir_for_mode(
    mode: DataDirMode,
    manifest_dir: &Path,
    current_dir: Option<&Path>,
    exe_path: Option<&Path>,
) -> PathBuf {
    match mode {
        DataDirMode::Development => resolve_dev_data_dir(manifest_dir, current_dir, exe_path),
        DataDirMode::Release => resolve_release_data_dir(exe_path, current_dir),
    }
}

/// Resolves the runtime `data` directory for the current process and build profile.
pub(crate) fn resolve_runtime_data_paths() -> RuntimeDataPaths {
    let mode = current_mode();
    let manifest_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    let current_dir = std::env::current_dir().ok();
    let exe_path = std::env::current_exe().ok();
    let root = resolve_data_dir_for_mode(
        mode,
        manifest_dir,
        current_dir.as_deref(),
        exe_path.as_deref(),
    );
    RuntimeDataPaths::new(root, mode)
}
