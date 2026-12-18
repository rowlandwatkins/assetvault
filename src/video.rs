//! Native video playback for remote Civitai clips, backed by libmpv's
//! software render API.
//!
//! GPUI has no video surface, so a dedicated player thread owns the mpv handle
//! and render context, decodes into a BGRA buffer, and sends completed frames
//! to the UI as ordinary GPUI `RenderImage`s. The UI draws those frames with
//! the same `img(...)` element it uses for stills; audio is handled by mpv on
//! its own thread.

use std::ffi::{CStr, CString, c_char, c_int, c_void};
use std::ptr;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc;
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use futures::channel::mpsc::{UnboundedReceiver, UnboundedSender, unbounded};
use url::Url;

use libmpv_sys::*;

/// Longest edge of the rendered surface. libmpv's software renderer does
/// colour conversion and scaling on the CPU, so 960 px keeps short clips
/// responsive while staying crisp in the native viewer.
const MAX_RENDER_EDGE: i64 = 960;

// These four parameters post-date the pregenerated libmpv-sys 3.1 bindings
// (they are stable values from mpv's render.h). We pass them directly.
const MPV_RENDER_PARAM_SW_SIZE: mpv_render_param_type = 17;
const MPV_RENDER_PARAM_SW_FORMAT: mpv_render_param_type = 18;
const MPV_RENDER_PARAM_SW_STRIDE: mpv_render_param_type = 19;
const MPV_RENDER_PARAM_SW_POINTER: mpv_render_param_type = 20;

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
    pub fn open(url: String) -> (Self, UnboundedReceiver<VideoUpdate>) {
        static NEXT_ID: AtomicU64 = AtomicU64::new(1);
        let id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
        let (cmd_tx, cmd_rx) = mpsc::channel();
        let (upd_tx, upd_rx) = unbounded();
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

fn run_player(
    url: String,
    commands: mpsc::Receiver<PlayerCommand>,
    updates: UnboundedSender<VideoUpdate>,
) {
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        player_loop(&url, commands, &updates);
    }));
    if result.is_err() {
        let _ = updates.unbounded_send(VideoUpdate {
            frame: None,
            time: 0.0,
            duration: 0.0,
            paused: true,
            muted: false,
            ended: false,
            error: Some("Video player stopped unexpectedly".to_string()),
        });
    }
}

fn player_loop(
    url: &str,
    commands: mpsc::Receiver<PlayerCommand>,
    updates: &UnboundedSender<VideoUpdate>,
) {
    unsafe {
        let mpv = mpv_create();
        if mpv.is_null() {
            send_error(updates, "Could not create the video player");
            return;
        }

        macro_rules! option {
            ($name:literal, $value:literal) => {
                if mpv_set_option_string(mpv, $name.as_ptr(), $value.as_ptr()) < 0 {
                    send_error(updates, &format!("Could not configure the video player ({})", stringify!($name)));
                    mpv_terminate_destroy(mpv);
                    return;
                }
            };
        }

        // Deterministic embedded playback: no user config/scripts/OSD/key
        // bindings, software decode/scale through the render API, hold the last
        // frame at EOF.
        option!(c"config", c"no");
        option!(c"load-scripts", c"no");
        option!(c"input-default-bindings", c"no");
        option!(c"input-vo-keyboard", c"no");
        option!(c"osc", c"no");
        option!(c"osd-level", c"0");
        option!(c"vo", c"libmpv");
        option!(c"hwdec", c"no");
        option!(c"keep-open", c"yes");
        option!(c"terminal", c"no");
        option!(c"msg-level", c"all=error");
        option!(c"resume-playback", c"no");
        option!(c"save-position-on-quit", c"no");
        option!(c"audio-client-name", c"AssetVault");

        if mpv_initialize(mpv) < 0 {
            send_error(updates, "Could not initialise the video player");
            mpv_terminate_destroy(mpv);
            return;
        }

        let mut render = ptr::null_mut();
        let mut params = [
            mpv_render_param {
                type_: mpv_render_param_type_MPV_RENDER_PARAM_API_TYPE,
                data: c"sw".as_ptr() as *mut c_void,
            },
            mpv_render_param {
                type_: mpv_render_param_type_MPV_RENDER_PARAM_INVALID,
                data: ptr::null_mut(),
            },
        ];
        if mpv_render_context_create(&mut render, mpv, params.as_mut_ptr()) < 0 {
            send_error(updates, "Could not start the video renderer");
            mpv_terminate_destroy(mpv);
            return;
        }

        let load = match CString::new(url) {
            Ok(u) => vec![CString::new("loadfile").unwrap(), u, CString::new("replace").unwrap()],
            Err(_) => {
                send_error(updates, "Invalid video URL");
                mpv_render_context_free(render);
                mpv_terminate_destroy(mpv);
                return;
            }
        };
        if command(mpv, &load) < 0 {
            send_error(updates, "Could not open the video");
            mpv_render_context_free(render);
            mpv_terminate_destroy(mpv);
            return;
        }

        let mut target_w = 0i64;
        let mut target_h = 0i64;
        let mut last = (f64::NAN, f64::NAN, false, false, false);
        let mut last_send = Instant::now() - Duration::from_secs(1);
        let mut running = true;

        while running {
            while let Ok(cmd) = commands.try_recv() {
                match cmd {
                    PlayerCommand::Stop => {
                        running = false;
                        break;
                    }
                    PlayerCommand::TogglePause => {
                        let paused = get_flag(mpv, c"pause");
                        if paused && get_flag(mpv, c"eof-reached") {
                            set_double(mpv, c"time-pos", 0.0);
                        }
                        set_flag(mpv, c"pause", !paused);
                        last_send = Instant::now() - Duration::from_secs(1);
                    }
                    PlayerCommand::Seek(seconds) => {
                        let duration = get_double(mpv, c"duration").unwrap_or(0.0);
                        let target = if duration > 0.0 {
                            seconds.clamp(0.0, duration)
                        } else {
                            seconds.max(0.0)
                        };
                        set_double(mpv, c"time-pos", target);
                        last_send = Instant::now() - Duration::from_secs(1);
                    }
                    PlayerCommand::ToggleMute => {
                        let muted = get_flag(mpv, c"mute");
                        set_flag(mpv, c"mute", !muted);
                        last_send = Instant::now() - Duration::from_secs(1);
                    }
                }
            }
            if !running {
                break;
            }

            // Wait briefly for mpv activity, then drain queued events. Watch
            // for a load error so a bad/offline URL surfaces in the UI rather
            // than spinning forever.
            let event = mpv_wait_event(mpv, 0.01);
            if !event.is_null() {
                let event_id = (*event).event_id;
                if event_id == mpv_event_id_MPV_EVENT_END_FILE && !(*event).data.is_null() {
                    let end = &*((*event).data as *const mpv_event_end_file);
                    if end.reason == mpv_end_file_reason_MPV_END_FILE_REASON_ERROR as c_int {
                        let message = error_text(end.error);
                        send_error(updates, &format!("Could not play video: {message}"));
                        break;
                    }
                }
            }
            while {
                let extra = mpv_wait_event(mpv, 0.0);
                !extra.is_null() && (*extra).event_id != mpv_event_id_MPV_EVENT_NONE
            } {}

            let dw = get_i64(mpv, c"dwidth").unwrap_or(0);
            let dh = get_i64(mpv, c"dheight").unwrap_or(0);
            if dw > 0 && dh > 0 {
                let max_edge = dw.max(dh) as f64;
                let scale = (MAX_RENDER_EDGE as f64 / max_edge).min(1.0);
                let w = ((dw as f64 * scale).round() as i64).max(1);
                let h = ((dh as f64 * scale).round() as i64).max(1);
                if w != target_w || h != target_h {
                    target_w = w;
                    target_h = h;
                }
            }

            let flags = mpv_render_context_update(render);
            let has_frame = flags & u64::from(mpv_render_update_flag_MPV_RENDER_UPDATE_FRAME) != 0;
            let mut image = None;
            if has_frame && target_w > 0 && target_h > 0 {
                if let Some(pixels) = render_frame(render, target_w, target_h) {
                    if let Some(buf) = image::RgbaImage::from_raw(
                        target_w as u32,
                        target_h as u32,
                        pixels,
                    ) {
                        image = Some(Arc::new(gpui_kit::RenderImage::new(vec![
                            image::Frame::new(buf),
                        ])));
                    }
                }
            }

            let time = get_double(mpv, c"time-pos").unwrap_or(0.0);
            let duration = get_double(mpv, c"duration").unwrap_or(0.0);
            let paused = get_flag(mpv, c"pause");
            let muted = get_flag(mpv, c"mute");
            let ended = get_flag(mpv, c"eof-reached");
            let state_changed = (time - last.0).abs() > 0.001
                || (duration - last.1).abs() > 0.001
                || paused != last.2
                || muted != last.3
                || ended != last.4;
            if image.is_some() || state_changed || last_send.elapsed() > Duration::from_millis(250)
            {
                let _ = updates.unbounded_send(VideoUpdate {
                    frame: image,
                    time,
                    duration,
                    paused,
                    muted,
                    ended,
                    error: None,
                });
                last = (time, duration, paused, muted, ended);
                last_send = Instant::now();
            }
        }

        mpv_render_context_free(render);
        mpv_terminate_destroy(mpv);
    }
}

fn send_error(updates: &UnboundedSender<VideoUpdate>, message: &str) {
    let _ = updates.unbounded_send(VideoUpdate {
        frame: None,
        time: 0.0,
        duration: 0.0,
        paused: true,
        muted: false,
        ended: false,
        error: Some(message.to_string()),
    });
}

fn error_text(code: c_int) -> String {
    unsafe {
        let ptr = mpv_error_string(code);
        if ptr.is_null() {
            return format!("error {code}");
        }
        CStr::from_ptr(ptr).to_string_lossy().into_owned()
    }
}

unsafe fn command(mpv: *mut mpv_handle, args: &[CString]) -> c_int {
    let mut pointers: Vec<*const c_char> = args.iter().map(|a| a.as_ptr()).collect();
    pointers.push(ptr::null());
    unsafe { mpv_command(mpv, pointers.as_mut_ptr()) }
}

unsafe fn get_flag(mpv: *mut mpv_handle, name: &CStr) -> bool {
    let mut value: c_int = 0;
    let rc = unsafe {
        mpv_get_property(
            mpv,
            name.as_ptr(),
            mpv_format_MPV_FORMAT_FLAG,
            &mut value as *mut c_int as *mut c_void,
        )
    };
    rc >= 0 && value != 0
}

unsafe fn get_double(mpv: *mut mpv_handle, name: &CStr) -> Option<f64> {
    let mut value = 0.0_f64;
    let rc = unsafe {
        mpv_get_property(
            mpv,
            name.as_ptr(),
            mpv_format_MPV_FORMAT_DOUBLE,
            &mut value as *mut f64 as *mut c_void,
        )
    };
    (rc >= 0).then_some(value)
}

unsafe fn get_i64(mpv: *mut mpv_handle, name: &CStr) -> Option<i64> {
    let mut value = 0_i64;
    let rc = unsafe {
        mpv_get_property(
            mpv,
            name.as_ptr(),
            mpv_format_MPV_FORMAT_INT64,
            &mut value as *mut i64 as *mut c_void,
        )
    };
    (rc >= 0).then_some(value)
}

unsafe fn set_flag(mpv: *mut mpv_handle, name: &CStr, value: bool) {
    let mut flag: c_int = if value { 1 } else { 0 };
    unsafe {
        mpv_set_property(
            mpv,
            name.as_ptr(),
            mpv_format_MPV_FORMAT_FLAG,
            &mut flag as *mut c_int as *mut c_void,
        );
    }
}

unsafe fn set_double(mpv: *mut mpv_handle, name: &CStr, value: f64) {
    let mut value = value;
    unsafe {
        mpv_set_property(
            mpv,
            name.as_ptr(),
            mpv_format_MPV_FORMAT_DOUBLE,
            &mut value as *mut f64 as *mut c_void,
        );
    }
}

/// Render the current mpv frame into a freshly allocated BGRA buffer (`bgr0`
/// gives B,G,R,0 bytes; GPUI expects BGRA so we only have to fill in alpha).
unsafe fn render_frame(
    render: *mut mpv_render_context,
    width: i64,
    height: i64,
) -> Option<Vec<u8>> {
    if width <= 0 || height <= 0 {
        return None;
    }
    let w = width as usize;
    let h = height as usize;
    let stride = w.checked_mul(4)?;
    let len = stride.checked_mul(h)?;
    let mut pixels = vec![0_u8; len];
    let mut size = [width as c_int, height as c_int];
    let format = c"bgr0".as_ptr() as *mut c_void;
    let mut stride = stride;
    let ptr = pixels.as_mut_ptr() as *mut c_void;
    let mut params = [
        mpv_render_param {
            type_: MPV_RENDER_PARAM_SW_SIZE,
            data: size.as_mut_ptr() as *mut c_void,
        },
        mpv_render_param {
            type_: MPV_RENDER_PARAM_SW_FORMAT,
            data: format,
        },
        mpv_render_param {
            type_: MPV_RENDER_PARAM_SW_STRIDE,
            data: &mut stride as *mut usize as *mut c_void,
        },
        mpv_render_param {
            type_: MPV_RENDER_PARAM_SW_POINTER,
            data: ptr,
        },
        mpv_render_param {
            type_: mpv_render_param_type_MPV_RENDER_PARAM_INVALID,
            data: ptr::null_mut(),
        },
    ];
    let rc = unsafe { mpv_render_context_render(render, params.as_mut_ptr()) };
    if rc < 0 {
        return None;
    }
    for px in pixels.chunks_exact_mut(4) {
        px[3] = 255;
    }
    Some(pixels)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_civitai_https_urls_are_allowed() {
        assert!(validate_video_url("https://image.civitai.com/a/b.mp4").is_ok());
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

    #[test]
    fn native_player_renders_a_frame_from_a_local_clip() {
        // A tiny uncompressed YUV4MPEG2 clip: 32×24, 4:2:0, four frames.
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("clip.y4m");
        let (w, h) = (32usize, 24usize);
        let mut y4m = b"YUV4MPEG2 W32 H24 F10:1 Ip A1:1 C420jpeg\n".to_vec();
        for _ in 0..4 {
            y4m.extend_from_slice(b"FRAME\n");
            y4m.extend(std::iter::repeat_n(180u8, w * h)); // luma
            y4m.extend(std::iter::repeat_n(128u8, (w / 2) * (h / 2) * 2)); // chroma
        }
        std::fs::write(&path, y4m).unwrap();

        let (cmd_tx, cmd_rx) = mpsc::channel();
        let (upd_tx, mut upd_rx) = unbounded();
        let url = path.to_string_lossy().to_string();
        let handle = thread::spawn(move || run_player(url, cmd_rx, upd_tx));

        let mut got = None;
        let deadline = Instant::now() + Duration::from_secs(10);
        while Instant::now() < deadline {
            if let Ok(Some(update)) = upd_rx.try_next() {
                if let Some(err) = update.error {
                    panic!("native playback failed: {err}");
                }
                if let Some(frame) = update.frame {
                    got = Some(frame);
                    break;
                }
            }
            thread::sleep(Duration::from_millis(10));
        }
        let _ = cmd_tx.send(PlayerCommand::Stop);
        let _ = handle.join();
        let frame = got.expect("mpv produced a rendered video frame");
        let bytes = frame.as_bytes(0).expect("frame has pixels");
        assert_eq!(bytes.len(), 32 * 24 * 4);
        assert!(bytes.iter().any(|&b| b != 0), "frame contains pixels");
        assert!(
            bytes.chunks_exact(4).all(|px| px[3] == 255),
            "alpha bytes are filled in"
        );
    }
}
