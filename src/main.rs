//! Workspace root entry point: run `cargo run` directly from the project root.

fn main() -> std::process::ExitCode {
    if std::env::args().nth(1).as_deref() == Some("--mcp") {
        return avatar_mcp::run_stdio();
    }
    avatar_desktop::run_with_shell_hooks(avatar_desktop::ShellHooks {
        startup: avatar_mcp::start_bridge,
        open_pet: avatar_pet::open_attached,
        close_pet: avatar_pet::close_attached,
        set_pet_click_through: avatar_pet::set_attached_click_through,
        open_obs: avatar_obs::open_attached,
        close_obs: avatar_obs::close_attached,
        resize_obs: avatar_obs::resize_attached,
    })
}
