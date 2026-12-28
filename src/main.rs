//! Workspace root entry point: run `cargo run` directly from the project root.

fn main() -> std::process::ExitCode {
    if std::env::args().nth(1).as_deref() == Some("--mcp") {
        return avatar_mcp::run_stdio();
    }
    avatar_desktop::run_with_hooks(
        avatar_mcp::start_bridge,
        avatar_pet::open_attached,
        avatar_pet::close_attached,
        avatar_pet::set_attached_click_through,
    )
}
