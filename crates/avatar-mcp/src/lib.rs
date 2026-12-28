//! MCP shell. The desktop owns the live pipeline; stdio forwards to it.
mod core;
mod external;
mod protocol;
pub use external::{run_stdio, start_bridge};
