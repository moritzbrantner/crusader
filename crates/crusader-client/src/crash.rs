//! A record of a crash for its report.

use crate::environment::ENVIRONMENT;

/// On a panic, also writes what happened to `crash.log` beside the settings, and says where.
pub fn install_crash_log() {
    let default = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        default(info);
        let Some(dir) = &ENVIRONMENT.home else {
            return;
        };
        let path = dir.join("crash.log");
        let when = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        let report = format!(
            "crusader {} crashed (unix time {when})\n{info}\n\n{}\n",
            env!("CARGO_PKG_VERSION"),
            std::backtrace::Backtrace::force_capture()
        );
        if std::fs::create_dir_all(dir).is_ok() && std::fs::write(&path, report).is_ok() {
            eprintln!(
                "\ncrusader: sorry, the game crashed. The details are in {}",
                path.display()
            );
        }
    }));
}
