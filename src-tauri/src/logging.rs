//! Local logging: one owner for the plugin configuration, the log location the
//! UI can open, and a main-thread watchdog.
//!
//! Why the watchdog exists: Tauri runs non-`async` commands on the main thread,
//! so a slow command freezes input while the window keeps its last paint — the
//! "page looks fine but nothing is clickable" symptom. Ordinary log lines only
//! show *what* ran; the watchdog shows *when the UI thread stopped draining
//! events*, which is what tells a frozen app apart from a frozen desktop.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Manager};

/// Opt into chatty diagnostics with `AGENT_SYNC_LOG=debug` (or `trace`).
const LOG_ENV: &str = "AGENT_SYNC_LOG";

/// How often the watchdog asks the main thread to run a closure.
const PROBE_INTERVAL: Duration = Duration::from_millis(500);
/// A probe that waits longer than this means the UI could not process input.
const BLOCK_THRESHOLD: Duration = Duration::from_millis(1500);
/// Never write more than one "blocked" line per cooldown, so a long stall does
/// not turn into a log flood.
const WARN_COOLDOWN: Duration = Duration::from_secs(5);

/// Log level, `info` unless the user asks for more.
pub fn level() -> log::LevelFilter {
    let raw = std::env::var(LOG_ENV).unwrap_or_default();
    match raw.trim().to_ascii_lowercase().as_str() {
        "trace" => log::LevelFilter::Trace,
        "debug" => log::LevelFilter::Debug,
        "warn" => log::LevelFilter::Warn,
        "error" => log::LevelFilter::Error,
        "off" => log::LevelFilter::Off,
        _ => log::LevelFilter::Info,
    }
}

/// `{FOLDERID_LocalAppData}/{bundle_id}/logs` — where the plugin writes.
pub fn dir(app: &AppHandle) -> Option<String> {
    app.path()
        .app_log_dir()
        .ok()
        .map(|path| path.to_string_lossy().to_string())
}

/// Spawns the probe thread. It stops on its own when the app is shutting down
/// (`run_on_main_thread` fails once the event loop is gone).
pub fn spawn_main_thread_watchdog(app: AppHandle) {
    let outstanding = Arc::new(AtomicBool::new(false));
    let last_warn = Arc::new(Mutex::new(None::<Instant>));

    let spawned = std::thread::Builder::new()
        .name("agent-sync-watchdog".to_string())
        .spawn(move || loop {
            std::thread::sleep(PROBE_INTERVAL);

            // One probe in flight at a time: a stalled main thread must not
            // collect a queue of probes that all report the same stall.
            if outstanding.swap(true, Ordering::Relaxed) {
                continue;
            }

            let queued_at = Instant::now();
            let probe_done = Arc::clone(&outstanding);
            let last_warn = Arc::clone(&last_warn);

            let posted = app.run_on_main_thread(move || {
                let waited = queued_at.elapsed();
                probe_done.store(false, Ordering::Relaxed);

                if waited < BLOCK_THRESHOLD {
                    log::trace!(
                        target: "agent_sync::main_thread",
                        "probe handled in {}ms",
                        waited.as_millis()
                    );
                    return;
                }

                let should_warn = match last_warn.lock() {
                    Ok(mut last) => {
                        let fresh = last.map_or(true, |at| at.elapsed() >= WARN_COOLDOWN);
                        if fresh {
                            *last = Some(Instant::now());
                        }
                        fresh
                    }
                    Err(_) => true,
                };
                if !should_warn {
                    return;
                }
                log::warn!(
                    target: "agent_sync::main_thread",
                    "main thread blocked {}ms — UI could not process input",
                    waited.as_millis()
                );
            });

            if posted.is_err() {
                log::trace!(target: "agent_sync", "watchdog stopping: event loop gone");
                return;
            }
        });

    if let Err(error) = spawned {
        log::error!(target: "agent_sync", "cannot start main-thread watchdog: {error}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The env var is the documented switch for verbose logs; the default must
    /// stay quiet so a normal install does not grow the file.
    #[test]
    fn level_defaults_to_info_and_reads_env() {
        std::env::remove_var(LOG_ENV);
        assert_eq!(level(), log::LevelFilter::Info);

        for (raw, expected) in [
            ("trace", log::LevelFilter::Trace),
            ("DEBUG", log::LevelFilter::Debug),
            ("warn", log::LevelFilter::Warn),
            ("off", log::LevelFilter::Off),
            ("nonsense", log::LevelFilter::Info),
        ] {
            std::env::set_var(LOG_ENV, raw);
            assert_eq!(level(), expected, "raw value {raw}");
        }
        std::env::remove_var(LOG_ENV);
    }
}
