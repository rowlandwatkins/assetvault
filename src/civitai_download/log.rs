//! Minimal timestamped logger (console + optional append-only log file).

use chrono::Local;
use std::fs::OpenOptions;
use std::io::Write;
use std::path::Path;
use std::sync::{Arc, Mutex, OnceLock};

type Listener = Arc<dyn Fn(&str, &str) + Send + Sync>;

struct Logger {
    debug: bool,
    file: Option<Mutex<std::fs::File>>,
}

static LOGGER: OnceLock<Logger> = OnceLock::new();
static LISTENER: OnceLock<Mutex<Option<Listener>>> = OnceLock::new();

fn listener_slot() -> &'static Mutex<Option<Listener>> {
    LISTENER.get_or_init(|| Mutex::new(None))
}

/// Initialise logging, optionally appending to a log file.
pub fn init(path: Option<&Path>, debug: bool) -> std::io::Result<()> {
    let file = match path {
        Some(path) => Some(Mutex::new(
            OpenOptions::new().create(true).append(true).open(path)?,
        )),
        None => None,
    };
    if LOGGER.get().is_some() {
        return Ok(());
    }
    let _ = LOGGER.set(Logger { debug, file });
    Ok(())
}

/// Install a callback that receives every emitted `(level, message)` pair.
pub fn set_listener(listener: Option<Listener>) {
    *listener_slot().lock().unwrap() = listener;
}

fn write(level: &str, msg: &str) {
    let line = format!(
        "{} - {level} - {msg}",
        Local::now().format("%Y-%m-%d %H:%M:%S")
    );
    if let Some(logger) = LOGGER.get() {
        if level != "DEBUG" {
            eprintln!("{line}");
        }
        if level != "DEBUG" || logger.debug {
            if let Some(file) = &logger.file {
                if let Ok(mut file) = file.lock() {
                    let _ = writeln!(file, "{line}");
                }
            }
        }
    } else if level != "DEBUG" {
        eprintln!("{line}");
    }

    let callback = listener_slot().lock().ok().and_then(|guard| guard.clone());
    if let Some(callback) = callback {
        callback(level, msg);
    }
}

pub fn info(msg: impl AsRef<str>) {
    write("INFO", msg.as_ref());
}

pub fn warn(msg: impl AsRef<str>) {
    write("WARNING", msg.as_ref());
}

pub fn error(msg: impl AsRef<str>) {
    write("ERROR", msg.as_ref());
}

pub fn debug(msg: impl AsRef<str>) {
    write("DEBUG", msg.as_ref());
}
