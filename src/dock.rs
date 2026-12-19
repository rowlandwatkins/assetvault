//! macOS Dock tile badge for active/queued Activity jobs (in-app NSDockTile).
//! A Dock Tile Plug-in for closed-app badges is noted in TASKS.md as a
//! potential future feature; this module only updates the running app tile.

pub(crate) fn set_activity_count(count: usize) {
    #[cfg(target_os = "macos")]
    {
        let label = (count > 0).then(|| count.to_string());
        macos_set_badge_label(label.as_deref());
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = count;
    }
}

#[cfg(target_os = "macos")]
fn macos_set_badge_label(label: Option<&str>) {
    use objc2::msg_send;
    use objc2::runtime::{AnyClass, AnyObject};
    use std::ffi::CString;

    let Some(app_cls) = AnyClass::get(c"NSApplication") else {
        return;
    };
    unsafe {
        let app: *mut AnyObject = msg_send![app_cls, sharedApplication];
        if app.is_null() {
            return;
        }
        let tile: *mut AnyObject = msg_send![app, dockTile];
        if tile.is_null() {
            return;
        }
        match label {
            Some(text) => {
                let Ok(c_text) = CString::new(text) else {
                    return;
                };
                let Some(ns_cls) = AnyClass::get(c"NSString") else {
                    return;
                };
                let ns: *mut AnyObject =
                    msg_send![ns_cls, stringWithUTF8String: c_text.as_ptr()];
                if ns.is_null() {
                    return;
                }
                let _: () = msg_send![tile, setBadgeLabel: ns];
            }
            None => {
                let nil: *mut AnyObject = std::ptr::null_mut();
                let _: () = msg_send![tile, setBadgeLabel: nil];
            }
        }
        let _: () = msg_send![tile, display];
    }
}
