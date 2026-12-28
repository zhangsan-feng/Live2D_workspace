//! Layer 3: Native GPU desktop GUI crate (`avatar-desktop`).
//!
//! Only exposes [`run`] as the application entry point; internal kernel,
//! platform shell, and `main_window` submodules remain private.

use avatar_pipeline::core;
mod external;
mod background_task;
mod main_window;
mod settings_window;
mod theme;

pub use external::{ShellHooks, run, run_with_hooks, run_with_shell_hooks, run_with_startup};
