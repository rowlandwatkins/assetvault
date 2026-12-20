//! Per-installation receipts. A staging folder name alone never authorises cleanup.
use crate::fsutil::{FileId, file_id_of_path};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    fs, io,
    path::{Path, PathBuf},
};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub(super) struct Receipt {
    version: String,
    pub previous: String,
    installed: FileId,
    displaced: FileId,
    pub backup: PathBuf,
    // Only a previously verified candidate can become eligible for Trash.
    candidate: Option<Fingerprint>,
    original: Option<Fingerprint>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct Fingerprint {
    inventory: String,
    contents: String,
}

#[derive(Default, Serialize, Deserialize)]
struct History {
    current: Option<Receipt>,
    pending: Option<Receipt>,
}

fn history_path(target: &Path) -> Option<PathBuf> {
    let key = super::hex_encode(&Sha256::digest(target.as_os_str().as_encoded_bytes()));
    Some(
        dirs::config_dir()?
            .join("assetvault/update-history")
            .join(format!("{key}.json")),
    )
}

fn directory(path: &Path) -> Option<FileId> {
    let meta = path.symlink_metadata().ok()?;
    if !meta.is_dir() || redirected(&meta) {
        return None;
    }
    file_id_of_path(path).ok()
}

fn redirected(meta: &fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        use windows_sys::Win32::Storage::FileSystem::FILE_ATTRIBUTE_REPARSE_POINT;
        meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0
    }
    #[cfg(not(windows))]
    meta.is_symlink()
}

// Never follow links. Check the inventory before reading any old file contents.
// Hashing runs off the UI thread, and failure only disables automatic retirement.
fn inventory(root: &Path) -> Option<(String, Vec<PathBuf>)> {
    directory(root)?;
    let mut dirs = vec![root.to_owned()];
    let mut files = Vec::new();
    let mut hash = Sha256::new();
    let mut count = 0;
    while let Some(dir) = dirs.pop() {
        let mut paths = Vec::new();
        for entry in dir.read_dir().ok()? {
            count += 1;
            if count > 10000 {
                return None;
            }
            paths.push(entry.ok()?.path());
        }
        paths.sort();
        for path in paths {
            let meta = path.symlink_metadata().ok()?;
            if redirected(&meta) {
                return None;
            }
            let name = path.strip_prefix(root).ok()?.as_os_str().as_encoded_bytes();
            hash.update((name.len() as u64).to_le_bytes());
            hash.update(name);
            let (volume, id) = file_id_of_path(&path).ok()?;
            hash.update(volume.to_le_bytes());
            hash.update(id.to_le_bytes());
            hash.update([u8::from(meta.is_dir())]);
            hash.update(meta.len().to_le_bytes());
            hash.update(
                meta.modified()
                    .ok()?
                    .duration_since(std::time::UNIX_EPOCH)
                    .ok()?
                    .as_nanos()
                    .to_le_bytes(),
            );
            if meta.is_dir() {
                dirs.push(path);
            } else if meta.is_file() {
                files.push(path);
            } else {
                return None;
            }
        }
    }
    if files.is_empty() {
        return None;
    }
    Some((super::hex_encode(&hash.finalize()), files))
}

fn fingerprint(root: &Path, expected: Option<&Fingerprint>) -> Option<Fingerprint> {
    let (inventory, files) = inventory(root)?;
    if expected.is_some_and(|old| old.inventory != inventory) {
        return None;
    }
    let mut hash = Sha256::new();
    for path in files {
        hash.update(super::sha256_file(&path).ok()?);
    }
    Some(Fingerprint {
        inventory,
        contents: super::hex_encode(&hash.finalize()),
    })
}

impl Receipt {
    pub fn prepare(target: &Path, staged: &Path, version: &str) -> Result<Self, String> {
        #[cfg(windows)]
        let backup = staged
            .parent()
            .ok_or("Invalid staging location")?
            .join("previous");
        #[cfg(not(windows))]
        let backup = staged.to_owned();
        Ok(Self {
            version: version.trim_start_matches('v').into(),
            previous: env!("CARGO_PKG_VERSION").into(),
            installed: directory(staged).ok_or("Missing staged application")?,
            displaced: directory(target).ok_or("Missing installed application")?,
            backup,
            candidate: if cfg!(windows) {
                None
            } else {
                fingerprint(staged, None)
            },
            original: None,
        })
    }

    pub fn ready(&self, target: &Path, staged: &Path) -> bool {
        directory(target) == Some(self.displaced)
            && directory(staged) == Some(self.installed)
            && self.displaced != self.installed
            && self.candidate.as_ref().is_none_or(|expected| {
                inventory(staged).is_some_and(|(stamp, _)| stamp == expected.inventory)
            })
    }

    pub fn available(&self, target: &Path) -> bool {
        let Some(parent) = target.parent() else {
            return false;
        };
        let Ok(relative) = self.backup.strip_prefix(parent) else {
            return false;
        };
        let mut parts = relative.components();
        let Some(std::path::Component::Normal(name)) = parts.next() else {
            return false;
        };
        if !name
            .to_str()
            .is_some_and(|s| s.starts_with(".assetvault-update-"))
        {
            return false;
        }
        let wrapper = parent.join(name);
        if directory(&wrapper).is_none() {
            return false;
        }
        #[cfg(target_os = "macos")]
        let expected = wrapper.join("AssetVault.app");
        #[cfg(target_os = "linux")]
        let expected = {
            let candidate = wrapper.join("candidate");
            if directory(&candidate).is_none() {
                return false;
            }
            candidate.join("AssetVault-linux-x86_64")
        };
        #[cfg(windows)]
        let expected = wrapper.join("previous");
        self.backup == expected
            && directory(&expected) == Some(self.displaced)
            && self.installed != self.displaced
            && self.backup != target
    }

    pub fn record(&self, target: &Path) {
        let Some(path) = history_path(target) else {
            return;
        };
        let mut history = History::load(&path);
        history.pending = Some(self.clone());
        let _ = history.save(&path);
    }
}

impl History {
    fn load(path: &Path) -> Self {
        fs::read(path)
            .ok()
            .and_then(|data| serde_json::from_slice(&data).ok())
            .unwrap_or_default()
    }

    fn save(&self, path: &Path) -> io::Result<()> {
        let dir = path.parent().ok_or(io::ErrorKind::InvalidInput)?;
        fs::create_dir_all(dir)?;
        let mut file = tempfile::NamedTempFile::new_in(dir)?;
        serde_json::to_writer(&mut file, self)?;
        file.as_file().sync_all()?;
        file.persist(path).map_err(|e| e.error)?;
        Ok(())
    }
}

pub(super) struct Launch {
    pub current: Receipt,
    pub updated: bool,
    older: Option<Receipt>,
    target: PathBuf,
    history: PathBuf,
}

pub(super) fn launch() -> Option<Launch> {
    let target = super::current_install_target().ok()?;
    let path = history_path(&target)?;
    confirm(target, path, env!("CARGO_PKG_VERSION"))
}

fn confirm(target: PathBuf, path: PathBuf, version: &str) -> Option<Launch> {
    let mut history = History::load(&path);
    let running = directory(&target)?;
    let matches =
        |r: &Receipt| r.version == version && r.installed == running && r.available(&target);
    let mut older = None;
    let updated = history.pending.as_ref().is_some_and(matches);
    if updated {
        let mut next = history.pending.take()?;
        if let Some(last) = history.current.take()
            && last.installed == next.displaced
            && last.version == next.previous
        {
            next.original = last.candidate.clone();
            older = Some(last);
        }
        history.current = Some(next);
        history.save(&path).ok()?;
    }
    let current = history.current.filter(matches)?;
    Some(Launch {
        current,
        updated,
        older,
        target,
        history: path,
    })
}

impl Launch {
    pub fn retire(self) {
        self.retire_with(trash);
    }

    fn retire_with(self, send: impl FnOnce(&Path)) {
        let Some(old) = self.older else { return };
        let Some(expected) = old.original.as_ref() else {
            return;
        };
        let Some(retained) = self.current.original.as_ref() else {
            return;
        };
        let Some(running) = self.current.candidate.as_ref() else {
            return;
        };
        let valid = || {
            let history = History::load(&self.history);
            history.pending.is_none()
                && history.current.is_some_and(|r| {
                    r.installed == self.current.installed && r.backup == self.current.backup
                })
                && directory(&self.target) == Some(self.current.installed)
                && self.current.available(&self.target)
                && old.available(&self.target)
                && old.displaced != self.current.installed
                && old.displaced != self.current.displaced
        };
        if valid()
            && inventory(&self.target).is_some_and(|(stamp, _)| stamp == running.inventory)
            && fingerprint(&self.current.backup, Some(retained)).as_ref() == Some(retained)
            && fingerprint(&old.backup, Some(expected)).as_ref() == Some(expected)
            && inventory(&self.current.backup).is_some_and(|(stamp, _)| stamp == retained.inventory)
            && inventory(&old.backup).is_some_and(|(stamp, _)| stamp == expected.inventory)
            && valid()
        {
            send(&old.backup);
        }
    }
}

#[cfg(target_os = "linux")]
fn trash(path: &Path) {
    // No permanent deletion fallback when the desktop Trash is unavailable.
    let _ = std::process::Command::new("/usr/bin/gio")
        .args(["trash", "--"])
        .arg(path)
        .output();
}

#[cfg(target_os = "macos")]
fn trash(path: &Path) {
    use objc2::{
        msg_send,
        runtime::{AnyClass, AnyObject, Bool},
    };
    use std::ffi::CString;
    let (Some(manager), Some(url), Ok(name)) = (
        AnyClass::get(c"NSFileManager"),
        AnyClass::get(c"NSURL"),
        CString::new(path.as_os_str().as_encoded_bytes()),
    ) else {
        return;
    };
    objc2::rc::autoreleasepool(|_| unsafe {
        let fm: *mut AnyObject = msg_send![manager, defaultManager];
        let base: *mut AnyObject = std::ptr::null_mut();
        let item: *mut AnyObject = msg_send![url, fileURLWithFileSystemRepresentation: name.as_ptr(), isDirectory: Bool::YES, relativeToURL: base];
        if !item.is_null() && !fm.is_null() {
            let none: *mut *mut AnyObject = std::ptr::null_mut();
            let _: Bool = msg_send![fm, trashItemAtURL: item, resultingItemURL: none, error: none];
        }
    });
}

#[cfg(windows)]
fn trash(_: &Path) {} // Keep for manual review; no permanent-delete fallback.

#[cfg(test)]
mod tests;
