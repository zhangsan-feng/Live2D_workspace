//! Console and file output, filtering, and panic diagnostics.

use std::{path::Path, str::FromStr};

use tracing_appender::non_blocking::{NonBlockingBuilder, WorkerGuard};

/// Owns background writer lifetimes and flushes queued entries on normal shutdown.
#[must_use = "keep the logging guard alive until the application exits"]
pub struct LoggingGuard {
    _stdout: WorkerGuard,
    _file: WorkerGuard,
}

const PROJECT_TARGETS: &[&str] = &[
    "live2d_studio",
    "avatar_core",
    "avatar_asset",
    "avatar_physics",
    "avatar_desktop",
    "avatar_pipeline",
    "avatar_animation",
    "avatar_input",
    "avatar_tracking",
    "avatar_mcp",
    "avatar_render_engine",
    "avatar_render_pipeline",
];

fn application_level() -> log::LevelFilter {
    std::env::var("LIVE2D_LOG_LEVEL")
        .ok()
        .and_then(|level| log::LevelFilter::from_str(&level).ok())
        .unwrap_or(log::LevelFilter::Info)
}

pub(super) fn initialize(log_dir: &Path) -> Result<LoggingGuard, Box<dyn std::error::Error>> {
    std::fs::create_dir_all(log_dir)?;
    let log_file = log_dir.join(format!("{}.log", chrono::Local::now().format("%Y-%m-%d")));
    let file = fern::log_file(&log_file)?;
    let canonical = log_file.canonicalize()?;
    let (stdout_writer, stdout_guard) = NonBlockingBuilder::default()
        .lossy(false)
        .finish(std::io::stdout());
    let (file_writer, file_guard) = NonBlockingBuilder::default().lossy(false).finish(file);

    let mut dispatch = fern::Dispatch::new().level(log::LevelFilter::Warn);
    for target in PROJECT_TARGETS {
        dispatch = dispatch.level_for(*target, application_level());
    }
    dispatch
        .format(|out, message, record| {
            out.finish(format_args!(
                "[{}] [{}] [{}] [{}:{}] {}",
                chrono::Local::now().format("%Y-%m-%d %H:%M:%S%.3f"),
                record.level(),
                record.target(),
                record.file().unwrap_or("<unknown>"),
                record.line().unwrap_or(0),
                message
            ))
        })
        .chain(fern::Output::writer(Box::new(stdout_writer), "\n"))
        .chain(fern::Output::writer(Box::new(file_writer), "\n"))
        .apply()?;

    let _ = super::OUTPUT_FILE.set(canonical);
    if let Err(error) = super::bridge::initialize() {
        log::warn!("Could not install tracing bridge: {error}");
    }
    let default_panic_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        log::error!(
            "application panic: {info}\n{}",
            std::backtrace::Backtrace::force_capture()
        );
        default_panic_hook(info);
    }));

    log::info!(
        "Logger initialized: {} (application level: {})",
        log_file.display(),
        application_level()
    );
    Ok(LoggingGuard {
        _stdout: stdout_guard,
        _file: file_guard,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn log_and_tracing_write_to_same_file_and_flush_on_shutdown() {
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir =
            std::env::temp_dir().join(format!("live2d-logging-{}-{stamp}", std::process::id()));
        let guard = initialize(&dir).unwrap();
        let path = crate::logging::output_file().unwrap().to_owned();
        assert!(crate::logging::is_output_file(&path));
        log::warn!(target: "logging_test", "plain log entry");
        tracing::warn!(target: "logging_test", part_count = 330, "structured trace entry");
        std::thread::spawn(|| log::error!(target: "logging_test", "background log entry"))
            .join()
            .unwrap();
        drop(guard);
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.contains("[WARN] [logging_test]"));
        assert!(text.contains("plain log entry"));
        assert!(text.contains("structured trace entry part_count=330"));
        assert!(text.contains("background log entry"));
        let _ = std::fs::remove_file(path);
        let _ = std::fs::remove_dir(dir);
    }
}
