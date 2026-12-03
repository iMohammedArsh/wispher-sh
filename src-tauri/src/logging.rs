use tracing_appender::non_blocking::WorkerGuard;
use tracing_subscriber::{fmt, prelude::*, EnvFilter};

/// Logs go to stderr and to a daily rolling file in the app data folder. Only the last
/// seven days are kept: the files hold errors and lengths, but there is no reason to keep them.
/// The returned guard must live for the whole process so buffered lines get flushed.
pub fn init() -> WorkerGuard {
    let file_appender = tracing_appender::rolling::Builder::new()
        .rotation(tracing_appender::rolling::Rotation::DAILY)
        .filename_prefix("hams.log")
        .max_log_files(7)
        .build(crate::paths::logs_dir())
        // A log is never worth stopping Hams for: fall back to the plain daily file.
        .unwrap_or_else(|_| tracing_appender::rolling::daily(crate::paths::logs_dir(), "hams.log").into());
    let (file_writer, guard) = tracing_appender::non_blocking(file_appender);
    let filter = EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info,hams_lib=debug"));
    tracing_subscriber::registry()
        .with(filter)
        .with(fmt::layer().with_target(false))
        .with(fmt::layer().with_ansi(false).with_writer(file_writer))
        .init();
    guard
}
