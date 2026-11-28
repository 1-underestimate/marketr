//! Timestamped log file shared by the UI thread, WebView callbacks and helper threads.

use std::{
    fs::File,
    io::Write,
    path::Path,
    sync::{Mutex, OnceLock},
    time::{Instant, SystemTime, UNIX_EPOCH},
};

static LOG: OnceLock<Mutex<File>> = OnceLock::new();
static START: OnceLock<Instant> = OnceLock::new();

pub fn init(path: &Path) {
    START.get_or_init(Instant::now);
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let file = File::create(path).expect("cannot create log file");
    let _ = LOG.set(Mutex::new(file));
}

/// Milliseconds since `main` started.
pub fn now_ms() -> f64 {
    START.get_or_init(Instant::now).elapsed().as_secs_f64() * 1000.0
}

/// Wall clock in epoch milliseconds, comparable with `Date.now()` in pages.
pub fn epoch_ms() -> f64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs_f64() * 1000.0)
        .unwrap_or(0.0)
}

pub fn write(msg: String) {
    let line = format!("[{:9.1}] [{:.1}] {}\n", now_ms(), epoch_ms(), msg);
    if let Some(log) = LOG.get() {
        if let Ok(mut f) = log.lock() {
            let _ = f.write_all(line.as_bytes());
            let _ = f.flush();
        }
    }
    eprint!("{line}");
}

#[macro_export]
macro_rules! slog {
    ($($t:tt)*) => { $crate::log::write(format!($($t)*)) };
}

static PROCESS_CREATED: OnceLock<f64> = OnceLock::new();

pub fn set_process_created(epoch_ms: f64) {
    let _ = PROCESS_CREATED.set(epoch_ms);
}

/// Milliseconds since the OS created this process (covers loader and runtime start-up).
pub fn since_process_ms() -> f64 {
    epoch_ms() - PROCESS_CREATED.get().copied().unwrap_or_else(epoch_ms)
}
