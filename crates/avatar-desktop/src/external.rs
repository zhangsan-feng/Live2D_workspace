//! External shell: Windows platform bootstrap via `nsh-platform-windows`.

use avatar_pipeline::AppController;
use std::{process::ExitCode, sync::OnceLock};

type PetOpenHook = fn(AppController, Box<dyn Fn()>, Box<dyn Fn(bool)>) -> bool;
type ObsOpenHook = fn(AppController, Box<dyn Fn()>) -> bool;

/// Composition-root shell hooks injected by the root binary without cross-shell crate dependencies.
pub struct ShellHooks {
    pub startup: fn(AppController),
    pub open_pet: PetOpenHook,
    pub close_pet: fn(),
    pub set_pet_click_through: fn(bool),
    pub open_obs: ObsOpenHook,
    pub close_obs: fn(),
    pub resize_obs: fn(u32, u32),
}

static STARTUP: OnceLock<fn(AppController)> = OnceLock::new();
static PET_OPEN: OnceLock<PetOpenHook> = OnceLock::new();
static PET_CLOSE: OnceLock<fn()> = OnceLock::new();
static PET_CLICK_THROUGH: OnceLock<fn(bool)> = OnceLock::new();
static OBS_OPEN: OnceLock<ObsOpenHook> = OnceLock::new();
static OBS_CLOSE: OnceLock<fn()> = OnceLock::new();
static OBS_RESIZE: OnceLock<fn(u32, u32)> = OnceLock::new();

/// Optional composition-root hook; Desktop does not depend on other operation shells.
pub fn run_with_startup(startup: fn(AppController)) -> ExitCode {
    if STARTUP.set(startup).is_err() {
        return ExitCode::FAILURE;
    }
    run()
}

/// Launches Desktop with composition-root hooks for external shells (such as MCP and Desktop Pet)
/// without introducing cross-shell crate dependencies.
pub fn run_with_hooks(
    startup: fn(AppController),
    open_pet: PetOpenHook,
    close_pet: fn(),
    set_pet_click_through: fn(bool),
) -> ExitCode {
    if STARTUP.set(startup).is_err()
        || PET_OPEN.set(open_pet).is_err()
        || PET_CLOSE.set(close_pet).is_err()
        || PET_CLICK_THROUGH.set(set_pet_click_through).is_err()
    {
        return ExitCode::FAILURE;
    }
    run()
}

/// Launches Desktop with full composition-root shell hooks (MCP, Desktop Pet, OBS)
/// without introducing cross-shell crate dependencies.
pub fn run_with_shell_hooks(hooks: ShellHooks) -> ExitCode {
    if STARTUP.set(hooks.startup).is_err()
        || PET_OPEN.set(hooks.open_pet).is_err()
        || PET_CLOSE.set(hooks.close_pet).is_err()
        || PET_CLICK_THROUGH.set(hooks.set_pet_click_through).is_err()
        || OBS_OPEN.set(hooks.open_obs).is_err()
        || OBS_CLOSE.set(hooks.close_obs).is_err()
        || OBS_RESIZE.set(hooks.resize_obs).is_err()
    {
        return ExitCode::FAILURE;
    }
    run()
}

pub(crate) fn controller_ready(controller: AppController) {
    if let Some(startup) = STARTUP.get() {
        startup(controller);
    }
}

pub(crate) fn open_pet(
    controller: AppController,
    on_close: Box<dyn Fn()>,
    on_click_through_change: Box<dyn Fn(bool)>,
) -> bool {
    PET_OPEN
        .get()
        .is_some_and(|open| open(controller, on_close, on_click_through_change))
}

pub(crate) fn close_pet() {
    if let Some(close) = PET_CLOSE.get() {
        close();
    }
}

pub(crate) fn set_pet_click_through(enabled: bool) {
    if let Some(set_ct) = PET_CLICK_THROUGH.get() {
        set_ct(enabled);
    }
}

pub(crate) fn open_obs(controller: AppController, on_close: Box<dyn Fn()>) -> bool {
    OBS_OPEN
        .get()
        .is_some_and(|open| open(controller, on_close))
}

pub(crate) fn close_obs() {
    if let Some(close) = OBS_CLOSE.get() {
        close();
    }
}

pub(crate) fn resize_obs(width: u32, height: u32) {
    if let Some(resize) = OBS_RESIZE.get() {
        resize(width, height);
    }
}

/// Initializes the runtime `data` directory before launching the application window.
fn init_runtime_data_dir() {
    if let Err(err) = avatar_core::ensure_data_dir() {
        log::warn!(
            "警告: 初始化运行数据目录 ({}) 失败: {err}",
            avatar_core::data_dir().display()
        );
    }
}

/// Launches the desktop application window.
#[cfg(windows)]
pub fn run() -> ExitCode {
    use nsh_platform_windows::{AppOptions, AppSource, Root, run_app};

    let _logging = initialize_logging();
    init_runtime_data_dir();
    log::info!(
        "Application starting; data={}",
        avatar_core::data_dir().display()
    );
    avatar_core::logging::log_memory("startup");

    let options = AppOptions {
        title: "Live2D Studio (Native NSH + wgpu)".to_owned(),
        app_id: "dev.live2d.workspace.studio".to_owned(),
        size: (1280, 820),
        ..Default::default()
    };

    let exit = run_app(
        AppSource::Rust(Root::of::<crate::main_window::MainWindowApp>()),
        options,
    );
    avatar_core::logging::log_memory("shutdown");
    log::info!("Application exited: {exit:?}");
    exit
}

#[cfg(not(windows))]
pub fn run() -> ExitCode {
    let _logging = initialize_logging();
    init_runtime_data_dir();
    log::info!(
        "Application starting; data={}",
        avatar_core::data_dir().display()
    );
    avatar_core::logging::log_memory("startup");
    log::warn!(
        "avatar-desktop currently targets Windows (`nsh-platform-windows`); \
         wire `nsh-platform-macos` or `nsh-platform-linux` for other desktops."
    );
    ExitCode::SUCCESS
}

fn initialize_logging() -> Option<avatar_core::logging::LoggingGuard> {
    match avatar_core::logging::initialize() {
        Ok(guard) => Some(guard),
        Err(error) => {
            eprintln!("Could not initialize runtime logging: {error}");
            None
        }
    }
}
