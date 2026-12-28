//! Native video playback for remote Civitai clips, backed by libmpv's
//! software render API.
//!
//! GPUI has no video surface, so a dedicated player thread owns the mpv handle
//! and render context, decodes into a BGRA buffer, and sends completed frames
//! to the UI as ordinary GPUI `RenderImage`s. The UI draws those frames with
//! the same `img(...)` element it uses for stills; audio is handled by mpv on
//! its own thread.

use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc;
use std::thread::{self, JoinHandle};

mod mailbox;
#[cfg(feature = "video")]
mod playback;
#[cfg(feature = "video")]
use playback::player_loop;
use url::Url;

/// Builds without libmpv never offer playback; this is only a safe answer.
#[cfg(not(feature = "video"))]
fn player_loop(_: &str, _: mpsc::Receiver<PlayerCommand>, updates: &mailbox::Sender) {
    send_error(updates, "Video playback is not part of this version.");
}

/// A frame plus the player state at the moment it was produced.
pub struct VideoUpdate {
    pub frame: Option<Arc<gpui_kit::RenderImage>>,
    pub time: f64,
    pub duration: f64,
    pub paused: bool,
    pub muted: bool,
    pub ended: bool,
    pub error: Option<String>,
}

#[cfg_attr(not(feature = "video"), allow(dead_code))]
enum PlayerCommand {
    TogglePause,
    Seek(f64),
    ToggleMute,
    Stop,
}

/// UI-side handle for the background mpv player.
pub struct VideoPlayer {
    pub id: u64,
    pub url: String,
    pub frame: Option<Arc<gpui_kit::RenderImage>>,
    pub time: f64,
    pub duration: f64,
    pub paused: bool,
    pub muted: bool,
    pub ended: bool,
    pub loading: bool,
    pub error: Option<String>,
    /// True while the user is dragging the seek slider, so incoming playback
    /// timestamps do not fight the thumb.
    pub dragging: bool,
    commands: Option<mpsc::Sender<PlayerCommand>>,
    join: Option<JoinHandle<()>>,
}

impl VideoPlayer {
    /// Validate `url` and start a player thread. On validation/spawn failure
    /// the returned player carries `error` and a closed update receiver.
    pub fn open(url: String) -> (Self, mailbox::Updates) {
        static NEXT_ID: AtomicU64 = AtomicU64::new(1);
        let id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
        let (cmd_tx, cmd_rx) = mpsc::channel();
        let (upd_tx, upd_rx) = mailbox::channel();
        let mut player = VideoPlayer {
            id,
            url: url.clone(),
            frame: None,
            time: 0.0,
            duration: 0.0,
            paused: false,
            muted: false,
            ended: false,
            loading: true,
            error: None,
            dragging: false,
            commands: Some(cmd_tx),
            join: None,
        };
        if let Err(message) = validate_video_url(&url) {
            player.loading = false;
            player.error = Some(message);
            return (player, upd_rx);
        }
        match thread::Builder::new()
            .name("assetvault-video".into())
            .spawn(move || run_player(url, cmd_rx, upd_tx))
        {
            Ok(handle) => player.join = Some(handle),
            Err(e) => {
                player.loading = false;
                player.error = Some(format!("Could not start video player: {e}"));
            }
        }
        (player, upd_rx)
    }

    pub fn toggle_pause(&self) {
        self.send(PlayerCommand::TogglePause);
    }

    pub fn seek(&self, seconds: f64) {
        self.send(PlayerCommand::Seek(seconds));
    }

    pub fn toggle_mute(&self) {
        self.send(PlayerCommand::ToggleMute);
    }

    pub fn stop(&mut self) {
        self.dragging = false;
        self.send(PlayerCommand::Stop);
        self.commands = None;
        if let Some(handle) = self.join.take() {
            let _ = handle.join();
        }
    }

    fn send(&self, command: PlayerCommand) {
        if let Some(tx) = &self.commands {
            let _ = tx.send(command);
        }
    }
}

impl Drop for VideoPlayer {
    fn drop(&mut self) {
        self.stop();
    }
}

/// Only Civitai HTTPS hosts are valid video sources. The URL comes from the
/// provider listing; this guard keeps the player from being pointed at local
/// files or arbitrary origins.
pub(crate) fn validate_video_url(raw: &str) -> Result<(), String> {
    if crate::edition::is_store() {
        return Err(crate::edition::OFFLINE.into());
    }
    let url = Url::parse(raw).map_err(|_| "Invalid video URL".to_string())?;
    let host = url.host_str().unwrap_or("");
    let trusted = url.scheme() == "https"
        && url.port().is_none()
        && url.username().is_empty()
        && url.password().is_none()
        && (host == "civitai.com"
            || host.ends_with(".civitai.com")
            || host == "civitai.red"
            || host.ends_with(".civitai.red"));
    if trusted {
        Ok(())
    } else {
        Err("Video URL is not a trusted Civitai address".to_string())
    }
}

/// Format seconds as `m:ss` (or `h:mm:ss` for long clips) for the player UI.
pub(crate) fn format_time(seconds: f64) -> String {
    let total = if seconds.is_finite() && seconds > 0.0 {
        seconds.floor() as u64
    } else {
        0
    };
    let (h, m, s) = (total / 3600, (total % 3600) / 60, total % 60);
    if h > 0 {
        format!("{h}:{m:02}:{s:02}")
    } else {
        format!("{m}:{s:02}")
    }
}

fn run_player(url: String, commands: mpsc::Receiver<PlayerCommand>, updates: mailbox::Sender) {
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        player_loop(&url, commands, &updates);
    }));
    if result.is_err() {
        send_error(&updates, "Video player stopped unexpectedly");
    }
}

fn send_error(updates: &mailbox::Sender, message: &str) {
    updates.publish(VideoUpdate {
        frame: None,
        time: 0.0,
        duration: 0.0,
        paused: true,
        muted: false,
        ended: false,
        error: Some(message.to_string()),
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[cfg_attr(feature = "app-store", ignore = "checks the ordinary edition")]
    fn only_civitai_https_urls_are_allowed() {
        assert!(validate_video_url("https://image.civitai.com/a/b.mp4").is_ok());
        assert!(
            crate::edition::as_store(|| validate_video_url("https://image.civitai.com/a/b.mp4"))
                .is_err()
        );
        assert!(validate_video_url("https://civitai.com/api/download/models/1").is_ok());
        assert!(validate_video_url("https://image.civitai.red/a/b.mp4").is_ok());
        assert!(validate_video_url("http://image.civitai.com/a/b.mp4").is_err());
        assert!(validate_video_url("https://example.com/a.mp4").is_err());
        assert!(validate_video_url("file:///tmp/a.mp4").is_err());
        assert!(validate_video_url("https://user:pass@civitai.com/a.mp4").is_err());
    }

    #[test]
    fn time_formatting() {
        assert_eq!(format_time(0.0), "0:00");
        assert_eq!(format_time(5.9), "0:05");
        assert_eq!(format_time(65.0), "1:05");
        assert_eq!(format_time(3661.0), "1:01:01");
        assert_eq!(format_time(f64::NAN), "0:00");
    }
}
