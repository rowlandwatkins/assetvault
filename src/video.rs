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

mod mailbox;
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

// mpv omits these two switches when the corresponding scripting features
// are compiled out. An existing switch must still accept our setting.
fn option_accepted(name: &CStr, result: c_int) -> bool {
    result >= 0
        || (result == mpv_error_MPV_ERROR_OPTION_NOT_FOUND
            && (name == c"load-scripts" || name == c"osc"))
}

fn player_loop(url: &str, commands: mpsc::Receiver<PlayerCommand>, updates: &mailbox::Sender) {
    unsafe {
        let mpv = mpv_create();
        if mpv.is_null() {
            send_error(updates, "Could not create the video player");
            return;
        }

        macro_rules! option {
            ($name:literal, $value:literal) => {
                let result = mpv_set_option_string(mpv, $name.as_ptr(), $value.as_ptr());
                if !option_accepted($name, result) {
                    send_error(
                        updates,
                        &format!(
                            "Could not configure the video player ({})",
                            stringify!($name)
                        ),
                    );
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
        option!(c"audio-client-name", c"PrismVault");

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
            Ok(u) => vec![
                CString::new("loadfile").unwrap(),
                u,
                CString::new("replace").unwrap(),
            ],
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

        'playback: while running {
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
            let mut timeout = 0.01;
            loop {
                let event = mpv_wait_event(mpv, timeout);
                if event.is_null() || (*event).event_id == mpv_event_id_MPV_EVENT_NONE {
                    break;
                }
                // END_FILE may follow other queued events. Inspect its data
                // before the next wait invalidates the pointer.
                if (*event).event_id == mpv_event_id_MPV_EVENT_END_FILE && !(*event).data.is_null()
                {
                    let end = &*((*event).data as *const mpv_event_end_file);
                    if end.reason == mpv_end_file_reason_MPV_END_FILE_REASON_ERROR as c_int {
                        let message = error_text(end.error);
                        send_error(updates, &format!("Could not play video: {message}"));
                        break 'playback;
                    }
                }
                timeout = 0.0;
            }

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
            if has_frame
                && target_w > 0
                && target_h > 0
                && let Some(pixels) = render_frame(render, target_w, target_h)
                && let Some(buf) =
                    image::RgbaImage::from_raw(target_w as u32, target_h as u32, pixels)
            {
                image = Some(Arc::new(gpui_kit::RenderImage::new(vec![
                    image::Frame::new(buf),
                ])));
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
                updates.publish(VideoUpdate {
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
    for px in pixels.as_chunks_mut::<4>().0 {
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

    #[test]
    fn only_absent_script_controls_are_optional() {
        let missing = mpv_error_MPV_ERROR_OPTION_NOT_FOUND;
        for name in [c"load-scripts", c"osc"] {
            assert!(option_accepted(name, missing));
            assert!(!option_accepted(name, mpv_error_MPV_ERROR_OPTION_ERROR));
        }
        for name in [c"config", c"vo", c"hwdec", c"unknown"] {
            assert!(!option_accepted(name, missing));
            assert!(option_accepted(name, 0));
        }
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
        let bytes = first_frame(&path);
        assert_eq!(bytes.len(), w * h * 4);
        let (pixels, remainder) = bytes.as_chunks::<4>();
        assert!(remainder.is_empty());
        assert!(pixels.iter().any(|px| px[0] > 100));
        assert!(pixels.iter().all(|px| px[3] == 255));
    }

    #[test]
    fn software_renderer_downscales_landscape_without_losing_contrast() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("contrast.y4m");
        let mut clip = b"YUV4MPEG2 W1280 H720 F10:1 Ip A1:1 C420jpeg\n".to_vec();
        for _ in 0..3 {
            clip.extend_from_slice(b"FRAME\n");
            // Limited-range black above white, with neutral chroma.
            clip.extend(std::iter::repeat_n(16, 1280 * 360));
            clip.extend(std::iter::repeat_n(235, 1280 * 360));
            clip.extend(std::iter::repeat_n(128, 1280 * 360));
        }
        std::fs::write(&path, clip).unwrap();
        let bytes = first_frame(&path);
        let (pixels, remainder) = bytes.as_chunks::<4>();
        assert!(remainder.is_empty());
        assert_eq!(pixels.len(), 960 * 540);
        for x in [240, 720] {
            assert!(pixels[135 * 960 + x][..3].iter().all(|&v| v < 30));
            assert!(pixels[405 * 960 + x][..3].iter().all(|&v| v > 225));
        }
    }

    #[test]
    fn renders_portrait_h264_and_vp9_clips() {
        // Synthetic silent solid red, 48×64, one second. Check BGRA colour,
        // not just the opaque alpha channel applied by render_frame.
        for clip in ["red.mp4", "red.webm"] {
            let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("tests/fixtures/playback")
                .join(clip);
            let bytes = first_frame(&path);
            assert_eq!(bytes.len(), 48 * 64 * 4, "{clip}");
            let center = &bytes[(32 * 48 + 24) * 4..][..4];
            assert!(
                center[0] < 40 && center[1] < 40 && center[2] > 200 && center[3] == 255,
                "{clip}: expected red, got {center:?}"
            );
        }
    }

    #[test]
    fn failed_load_reports_an_error_instead_of_spinning() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("missing.mp4");
        let update = exercise_player(&path, |updates, _| wait_for(updates, |u| u.error.is_some()));
        assert!(update.error.unwrap().starts_with("Could not play video:"));
    }

    #[test]
    fn compressed_clip_pauses_seeks_mutes_and_resumes() {
        let path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/playback/red.mp4");
        exercise_player(&path, |updates, tx| {
            wait_for(updates, |u| u.frame.is_some() && u.duration > 0.0);
            tx.send(PlayerCommand::TogglePause).unwrap();
            wait_for(updates, |u| u.paused);
            tx.send(PlayerCommand::ToggleMute).unwrap();
            wait_for(updates, |u| u.paused && u.muted);
            tx.send(PlayerCommand::Seek(0.5)).unwrap();
            wait_for(updates, |u| u.paused && (u.time - 0.5).abs() < 0.11);
            tx.send(PlayerCommand::ToggleMute).unwrap();
            tx.send(PlayerCommand::TogglePause).unwrap();
            wait_for(updates, |u| !u.muted && !u.paused && u.time > 0.61)
        });
    }

    fn exercise_player<T>(
        path: &std::path::Path,
        exercise: impl FnOnce(&mut mailbox::Updates, &mpsc::Sender<PlayerCommand>) -> T,
    ) -> T {
        let (tx, rx) = mpsc::channel();
        let (sender, mut updates) = mailbox::channel();
        let url = path.to_string_lossy().into_owned();
        let worker = thread::spawn(move || run_player(url, rx, sender));
        let result =
            std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| exercise(&mut updates, &tx)));
        let _ = tx.send(PlayerCommand::Stop);
        worker.join().unwrap();
        result.unwrap_or_else(|panic| std::panic::resume_unwind(panic))
    }

    fn wait_for(
        updates: &mut mailbox::Updates,
        matches: impl Fn(&VideoUpdate) -> bool,
    ) -> VideoUpdate {
        let start = Instant::now();
        while start.elapsed() < Duration::from_secs(10) {
            if let Some(update) = updates.try_recv() {
                if matches(&update) {
                    return update;
                }
                assert!(update.error.is_none(), "{:?}", update.error);
            }
            thread::sleep(Duration::from_millis(5));
        }
        panic!("Timed out waiting for player state");
    }

    fn first_frame(path: &std::path::Path) -> Vec<u8> {
        let update = exercise_player(path, |updates, _| wait_for(updates, |u| u.frame.is_some()));
        let frame = update.frame.unwrap();
        frame.as_bytes(0).expect("frame has pixels").to_vec()
    }
}
