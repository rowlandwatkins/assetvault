//! Lets the Mac App Store build reopen vaults after a restart.
//!
//! Apple's sandbox grants access to a file the user picks, then forgets it when
//! the app quits. A security-scoped bookmark, made while access is still held,
//! restores it. Nothing here runs outside the sandbox.
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use objc2::rc::Retained;
use objc2::runtime::Bool;
use objc2_foundation::{
    NSData, NSString, NSURL, NSURLBookmarkCreationOptions, NSURLBookmarkResolutionOptions,
};

use crate::fsutil::encode_path;

/// Encoded vault path to base64 bookmark.
type Bookmarks = BTreeMap<String, String>;

static LOCK: Mutex<()> = Mutex::new(());

pub(crate) fn sandboxed() -> bool {
    std::env::var_os("APP_SANDBOX_CONTAINER_ID").is_some()
}

fn file() -> Option<PathBuf> {
    Some(
        dirs::config_dir()?
            .join("assetvault")
            .join("vault-access.json"),
    )
}

fn load(file: &Path) -> Bookmarks {
    std::fs::read(file)
        .ok()
        .and_then(|data| serde_json::from_slice(&data).ok())
        .unwrap_or_default()
}

fn save(file: &Path, bookmarks: &Bookmarks) -> std::io::Result<()> {
    let parent = file.parent().ok_or(std::io::ErrorKind::InvalidInput)?;
    std::fs::create_dir_all(parent)?;
    let mut tmp = tempfile::NamedTempFile::new_in(parent)?;
    serde_json::to_writer(&mut tmp, bookmarks)?;
    tmp.persist(file)?;
    Ok(())
}

/// Drop bookmarks for vaults no longer listed and add the missing ones.
fn reconcile(
    bookmarks: &mut Bookmarks,
    listed: &[PathBuf],
    create: impl Fn(&Path) -> Option<Vec<u8>>,
) -> bool {
    let keys: Vec<String> = listed.iter().map(|path| encode_path(path)).collect();
    let before = bookmarks.len();
    bookmarks.retain(|key, _| keys.contains(key));
    let mut changed = bookmarks.len() != before;
    for (path, key) in listed.iter().zip(keys) {
        if !bookmarks.contains_key(&key)
            && let Some(data) = create(path)
        {
            bookmarks.insert(key, STANDARD.encode(data));
            changed = true;
        }
    }
    changed
}

/// Keep access to the listed vaults. Call while a newly picked one is usable.
pub(crate) fn remember<'a>(listed: impl Iterator<Item = &'a Path>) {
    let Some(file) = file().filter(|_| sandboxed()) else {
        return;
    };
    let listed: Vec<PathBuf> = listed.map(Path::to_path_buf).collect();
    let _guard = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut bookmarks = load(&file);
    if reconcile(&mut bookmarks, &listed, create)
        && let Err(error) = save(&file, &bookmarks)
    {
        eprintln!("Cannot save vault access: {error}");
    }
}

/// Regain access to a vault before opening it. Access then lasts until the app
/// quits, because the vault can be locked and unlocked again at any time.
pub(crate) fn restore(path: &Path) {
    static HELD: Mutex<Vec<PathBuf>> = Mutex::new(Vec::new());
    let Some(file) = file().filter(|_| sandboxed()) else {
        return;
    };
    let mut held = HELD.lock().unwrap_or_else(|e| e.into_inner());
    if held.iter().any(|p| p == path) {
        return;
    }
    let _guard = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut bookmarks = load(&file);
    let key = encode_path(path);
    let Some(data) = bookmarks
        .get(&key)
        .and_then(|text| STANDARD.decode(text).ok())
    else {
        return;
    };
    let Some((granted, stale)) = resolve(&data) else {
        return;
    };
    // A bookmark follows a moved file, but the list still names the old place.
    if granted != path {
        return;
    }
    held.push(granted);
    if stale && let Some(data) = create(path) {
        bookmarks.insert(key, STANDARD.encode(data));
        let _ = save(&file, &bookmarks);
    }
}

fn create(path: &Path) -> Option<Vec<u8>> {
    let url = NSURL::fileURLWithPath(&NSString::from_str(path.to_str()?));
    let data = url
        .bookmarkDataWithOptions_includingResourceValuesForKeys_relativeToURL_error(
            NSURLBookmarkCreationOptions::WithSecurityScope,
            None,
            None,
        )
        .ok()?;
    Some(data.to_vec())
}

/// Resolve and start using a bookmark, without mounting a missing drive.
fn resolve(data: &[u8]) -> Option<(PathBuf, bool)> {
    let mut stale = Bool::NO;
    let options = NSURLBookmarkResolutionOptions::WithSecurityScope
        | NSURLBookmarkResolutionOptions::WithoutUI
        | NSURLBookmarkResolutionOptions::WithoutMounting;
    // SAFETY: `stale` is a live, writable BOOL for the duration of the call.
    let url: Retained<NSURL> = unsafe {
        NSURL::URLByResolvingBookmarkData_options_relativeToURL_bookmarkDataIsStale_error(
            &NSData::with_bytes(data),
            options,
            None,
            &mut stale,
        )
    }
    .ok()?;
    let path = PathBuf::from(url.path()?.to_string());
    // SAFETY: deliberately never balanced; access is held until the app quits.
    let started = unsafe { url.startAccessingSecurityScopedResource() };
    started.then_some((path, stale.as_bool()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bookmarks_follow_the_vault_list() {
        let (a, b) = (PathBuf::from("/v/a.pvlib"), PathBuf::from("/v/b.pvlib"));
        let mut bookmarks = Bookmarks::new();
        let make = |path: &Path| Some(path.to_string_lossy().into_owned().into_bytes());
        assert!(reconcile(&mut bookmarks, &[a.clone(), b.clone()], make));
        assert_eq!(bookmarks.len(), 2);
        // An existing bookmark is kept: a locked vault cannot make a new one.
        assert!(!reconcile(&mut bookmarks, &[a.clone(), b.clone()], |_| None));
        assert!(reconcile(&mut bookmarks, std::slice::from_ref(&b), |_| None));
        assert_eq!(bookmarks.keys().collect::<Vec<_>>(), [&encode_path(&b)]);
        assert!(!reconcile(&mut bookmarks, &[b, a], |_| None));
    }

    #[test]
    fn the_file_survives_a_round_trip_and_bad_data() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("config/vault-access.json");
        assert!(load(&file).is_empty());
        let bookmarks = Bookmarks::from([("a".into(), "b".into())]);
        save(&file, &bookmarks).unwrap();
        assert_eq!(load(&file), bookmarks);
        std::fs::write(&file, "nonsense").unwrap();
        assert!(load(&file).is_empty());
    }
}
