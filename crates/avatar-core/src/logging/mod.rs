//! Shared runtime logging infrastructure, independent of the GUI and renderer.

mod bridge;
mod core;
mod external;
mod memory;

pub use external::{LoggingGuard, initialize, is_output_file, log_memory, output_file};

static OUTPUT_FILE: std::sync::OnceLock<std::path::PathBuf> = std::sync::OnceLock::new();
