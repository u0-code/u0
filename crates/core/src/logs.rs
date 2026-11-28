//! What u0 logs, and where.

/// What u0 logs goes to stderr and to a file a day in its home's
/// `logs/`, of which the last `days` are kept.
pub fn start(days: u16) {
    use tracing_subscriber::{fmt, layer::SubscriberExt as _, util::SubscriberInitExt as _};
    if let Err(e) = crate::settings::keep_private(&crate::settings::home()) {
        eprintln!("u0's home is not kept private: {e}");
    }
    let file = tracing_appender::rolling::Builder::new()
        .rotation(tracing_appender::rolling::Rotation::DAILY)
        .filename_prefix("u0")
        .filename_suffix("log")
        .max_log_files(usize::from(days.max(1)))
        .build(crate::settings::home().join("logs"))
        .map_err(|e| eprintln!("u0 keeps no log file: {e}"))
        .ok();
    tracing_subscriber::registry()
        .with(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "u0_desk=info,u0_core=info".into()),
        )
        .with(fmt::layer().with_writer(std::io::stderr))
        .with(file.map(|file| fmt::layer().with_ansi(false).with_writer(file)))
        .init();
    // A panic is logged, with where it came from, before the process goes:
    // one inside AppKit's callbacks aborts the app as it unwinds, and the
    // log is all that is left of it.
    let before = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |panic| {
        let thread = std::thread::current();
        tracing::error!(
            "thread '{}' {panic}\n{}",
            thread.name().unwrap_or("unnamed"),
            std::backtrace::Backtrace::force_capture()
        );
        before(panic);
    }));
}
