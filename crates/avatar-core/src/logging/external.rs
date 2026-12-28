//! Application-facing logging API.

use std::path::Path;

pub use super::core::LoggingGuard;
pub use super::memory::log_memory;

/// Initialize once before creating the window. Keep the guard until shutdown.
pub fn initialize() -> Result<LoggingGuard, Box<dyn std::error::Error>> {
    super::core::initialize(&crate::data_path("logs"))
}

pub fn output_file() -> Option<&'static Path> {
    super::OUTPUT_FILE.get().map(|path| path.as_path())
}

pub fn is_output_file(path: &Path) -> bool {
    let canonical = path.canonicalize().unwrap_or_else(|_| path.to_path_buf());
    output_file().is_some_and(|output| output == canonical)
}
