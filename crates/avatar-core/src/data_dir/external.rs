//! Public interface for locating and initializing the runtime `data` directory.

use std::{
    io,
    path::{Path, PathBuf},
};

pub use super::core::{DataDirMode, RuntimeDataPaths};

/// Returns the active resolution strategy (`Development` or `Release`).
pub fn data_dir_mode() -> DataDirMode {
    super::core::current_mode()
}

/// Returns a [`RuntimeDataPaths`] handle for the current build profile.
pub fn runtime_data_paths() -> RuntimeDataPaths {
    super::core::resolve_runtime_data_paths()
}

/// Returns the resolved runtime `data` directory path:
/// - Development (`debug_assertions`): `<workspace_root>/data`
/// - Release (`not(debug_assertions)`): `<exe_dir>/data`
pub fn data_dir() -> PathBuf {
    runtime_data_paths().root().to_path_buf()
}

/// Ensures the runtime `data` directory exists on disk and returns its path.
pub fn ensure_data_dir() -> io::Result<PathBuf> {
    let paths = runtime_data_paths();
    paths.ensure_root()?;
    Ok(paths.root().to_path_buf())
}

/// Returns a path joined beneath the runtime `data` directory without creating it.
pub fn data_path(relative: impl AsRef<Path>) -> PathBuf {
    runtime_data_paths().join(relative)
}

/// Ensures a subdirectory beneath the runtime `data` directory exists and returns its path.
pub fn ensure_data_subdir(relative: impl AsRef<Path>) -> io::Result<PathBuf> {
    runtime_data_paths().ensure_subdir(relative)
}
