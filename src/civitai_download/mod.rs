#![allow(dead_code)]
//! CivitAI image and video downloader library.

pub mod cli;
mod db;
mod downloader;
mod flow;
mod http;
mod log;
mod publication;
mod sort;
#[cfg(test)]
mod tests;
mod util;

use anyhow::Result;
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

pub use cli::{Config, Mode, Quality};

/// Events emitted while a download session runs.
#[derive(Debug, Clone)]
pub enum Event {
    Log {
        level: String,
        message: String,
    },
    Progress {
        downloaded: u64,
        skipped: u64,
        api_items: u64,
    },
    Status {
        status: String,
    },
    Finished {
        downloaded: u64,
        skipped: u64,
        no_meta: u64,
        api_items: u64,
        success: bool,
    },
}

pub type EventSink = Arc<dyn Fn(Event) + Send + Sync>;

/// Per-identifier outcome at the end of a session.
#[derive(Debug, Clone)]
pub struct ItemStatus {
    pub key: String,
    pub status: String,
    pub reason: Option<String>,
}

/// Aggregated outcome of a download session.
#[derive(Debug, Clone, Default)]
pub struct Summary {
    pub success: bool,
    pub downloaded: u64,
    pub skipped: u64,
    pub no_meta: u64,
    pub sidecar_conflicts: u64,
    pub sidecar_errors: u64,
    pub report_errors: u64,
    pub api_items: u64,
    pub statuses: Vec<ItemStatus>,
}

impl Summary {
    pub fn output_warning(&self) -> String {
        let mut warning = match (self.sidecar_conflicts, self.sidecar_errors) {
            (0, 0) => String::new(),
            (c, 0) => format!(" · Sidecars: {c} already existed"),
            (0, e) => format!(" · Sidecars: {e} failed"),
            (c, e) => format!(" · Sidecars: {c} already existed, {e} failed"),
        };
        if self.report_errors > 0 {
            warning.push_str(&format!(" · CSV reports: {} failed", self.report_errors));
        }
        warning
    }
}

/// Configure logging. Pass `None` to skip the log file.
pub fn configure_logging(path: Option<&Path>, debug: bool) -> std::io::Result<()> {
    log::init(path, debug)
}

/// Run a download session with an event sink and a cooperative cancel flag.
pub async fn run_with_observer(
    config: Config,
    observer: EventSink,
    cancel: Arc<AtomicBool>,
) -> Result<Summary> {
    anyhow::ensure!(!crate::edition::is_store(), crate::edition::OFFLINE);
    let log_observer = Arc::clone(&observer);
    log::set_listener(Some(Arc::new(move |level, message| {
        log_observer(Event::Log {
            level: level.to_string(),
            message: message.to_string(),
        })
    })));
    let downloader = Arc::new(downloader::Downloader::new_with(
        config,
        Some(observer),
        cancel,
    )?);
    let result = Arc::clone(&downloader).run().await;
    log::set_listener(None);
    result?;
    Ok(downloader.summary())
}

/// Run a download session from parsed CLI arguments.
pub async fn run(cli: cli::Cli) -> Result<()> {
    configure_logging(Some(Path::new("civitai.log")), cli.debug)?;
    let config = cli::resolve(cli)?;
    log::info(format!(
        "Starting CivitAI downloader: mode={}, quality={}, redownload={}, output={}",
        config.mode.key(),
        config.quality.as_str(),
        if config.allow_redownload { "Yes" } else { "No" },
        config.output_dir.display()
    ));

    let cancel = Arc::new(AtomicBool::new(false));
    let observer: EventSink = Arc::new(|event| {
        if let Event::Finished {
            downloaded,
            skipped,
            no_meta,
            api_items,
            success,
        } = event
        {
            log::info(format!(
                "Run finished (success={success}): downloaded={downloaded}, skipped={skipped}, no_meta={no_meta}, api_items={api_items}"
            ));
        }
    });
    let summary = run_with_observer(config, observer, Arc::clone(&cancel)).await?;
    if cancel.load(Ordering::Relaxed) {
        log::warn("Run cancelled.");
    }
    log::info("Finished.");
    let _ = summary;
    println!("\nDownload process complete.");
    Ok(())
}
