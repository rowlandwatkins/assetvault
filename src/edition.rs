//! One executable serves every ordinary download. A copy running from its own
//! MSIX package is the Microsoft Store edition: no online catalogue, no Danbooru
//! tagger, no self-update. The Mac App Store needs its own build (`app-store`),
//! which has the same limits and leaves the GPL video libraries out.

#[cfg(all(feature = "app-store", feature = "video"))]
compile_error!("Build `app-store` with --no-default-features: it must not link libmpv.");

/// Matches the bundle identifier that build-app.sh writes.
pub(crate) const APP_ID: &str = if cfg!(feature = "app-store") {
    "me.rowlandwatkins.prismvault"
} else {
    "me.rowlandwatkins.prismvault.direct"
};
/// Shown if anything still asks for the catalogue in the Store edition.
pub(crate) const OFFLINE: &str =
    if cfg!(feature = "app-store") {
        "The online catalogue is not part of the App Store version of PrismVault."
    } else {
        "The online catalogue is not part of the Microsoft Store version of PrismVault."
    };
pub(crate) const STORE_UPDATES: &str =
    if cfg!(feature = "app-store") {
        "This version of PrismVault is updated through the App Store."
    } else {
        "This version of PrismVault is updated through the Microsoft Store."
    };

/// `ASSETVAULT_EDITION=store` previews the Store edition from any build. No
/// value turns the restrictions off in a packaged copy.
pub(crate) fn is_store() -> bool {
    if cfg!(feature = "app-store") {
        return true;
    }
    #[cfg(test)]
    if let Some(store) = OVERRIDE.get() {
        return store;
    }
    static STORE: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *STORE.get_or_init(|| {
        packaged() || std::env::var_os("ASSETVAULT_EDITION").is_some_and(|value| value == "store")
    })
}

#[cfg(not(windows))]
fn packaged() -> bool {
    false
}

/// A portable copy started by another packaged app can inherit that app's
/// identity, so the package must also contain this executable.
#[cfg(windows)]
fn packaged() -> bool {
    use std::os::windows::ffi::OsStringExt;
    use windows_sys::Win32::Foundation::{APPMODEL_ERROR_NO_PACKAGE, ERROR_SUCCESS};
    use windows_sys::Win32::Storage::Packaging::Appx::GetCurrentPackagePath;

    let mut buffer = vec![0u16; 32_768];
    let mut length = buffer.len() as u32;
    // SAFETY: `length` is the capacity of the live, writable `buffer`.
    let status = unsafe { GetCurrentPackagePath(&mut length, buffer.as_mut_ptr()) };
    if status == APPMODEL_ERROR_NO_PACKAGE {
        return false;
    }
    if status != ERROR_SUCCESS {
        return true;
    }
    let path = &buffer[..(length as usize).min(buffer.len())];
    let end = path.iter().position(|c| *c == 0).unwrap_or(path.len());
    let package = std::path::PathBuf::from(std::ffi::OsString::from_wide(&path[..end]));
    match (std::env::current_exe(), package.canonicalize()) {
        (Ok(exe), Ok(package)) => exe
            .canonicalize()
            .map_or(true, |exe| exe.starts_with(&package)),
        // Packaged but unreadable: keep the stricter edition.
        _ => true,
    }
}

#[cfg(test)]
thread_local! {
    static OVERRIDE: std::cell::Cell<Option<bool>> = const { std::cell::Cell::new(None) };
}

/// Run `test` as the Store edition on this thread.
#[cfg(test)]
pub(crate) fn as_store<T>(test: impl FnOnce() -> T) -> T {
    struct Reset;
    impl Drop for Reset {
        fn drop(&mut self) {
            OVERRIDE.set(None);
        }
    }
    let _reset = Reset;
    OVERRIDE.set(Some(true));
    test()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[cfg_attr(feature = "app-store", ignore = "checks the ordinary edition")]
    fn ordinary_builds_keep_the_catalogue() {
        assert!(!is_store());
        assert!(as_store(is_store));
        assert!(!is_store());
    }

    #[cfg(feature = "app-store")]
    #[test]
    fn the_app_store_build_is_always_the_store_edition() {
        assert!(is_store());
        assert!(OFFLINE.contains("App Store") && STORE_UPDATES.contains("App Store"));
        assert!(!OFFLINE.contains("Microsoft") && !STORE_UPDATES.contains("Microsoft"));
        let url = "https://image.civitai.com/a/b.mp4";
        assert_eq!(crate::video::validate_video_url(url).unwrap_err(), OFFLINE);
    }

    /// Each HTTP client must be reviewed for the Store edition before it is
    /// added here. The catalogue ones refuse to run; `update` is never started.
    #[test]
    fn every_http_client_is_known_to_the_store_edition() {
        fn visit(dir: &std::path::Path, found: &mut Vec<String>) {
            for entry in std::fs::read_dir(dir).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    visit(&path, found);
                } else if path.extension().is_some_and(|e| e == "rs")
                    && !path.ends_with("edition.rs")
                    && !path.ends_with("tests.rs")
                {
                    let text = std::fs::read_to_string(&path).unwrap();
                    if text.contains("Client::builder(") || text.contains("Client::new(") {
                        found.push(path.file_name().unwrap().to_string_lossy().into_owned());
                    }
                }
            }
        }
        let mut found = vec![];
        visit(
            &std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src"),
            &mut found,
        );
        found.sort();
        assert_eq!(
            found,
            ["ai_search.rs", "downloader.rs", "update.rs", "weights.rs"]
        );
    }
}
