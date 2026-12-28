//! MCP shell. The desktop owns the live pipeline; stdio forwards to it.
mod channels;
mod core;
mod external;
mod protocol;
mod scene3d;
mod skeleton2d;
pub use external::{run_stdio, start_bridge};
