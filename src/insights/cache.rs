//! Saved per-item results, so Insights only reads new or changed items.
//!
//! Each source has one file. Totals are never saved: they are added up from
//! these records on every visit, so favorites, hidden items and removals are
//! always current. A missing, damaged or outdated file only costs a rescan.
//! Vault files are sealed with a key derived from the vault's own, so nothing
//! about a vault's photos is readable while it is locked.
use crate::{faces::vault::CachedFaceCount, media::metadata::LibraryMetadata, vault};
use chrono::DateTime;
use serde::{Deserialize, Serialize};
use std::{
    collections::{HashMap, HashSet},
    io::Write as _,
    path::{Path, PathBuf},
    sync::Arc,
};
use zeroize::Zeroizing;

/// Raise this when `LibraryMetadata` is parsed differently or gains a field.
const VERSION: u32 = 1;

/// Modified time in milliseconds (0 for vault items, which never change) and size.
pub(super) type Signature = (i64, i64);

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct Record {
    signature: Signature,
    capture_ms: Option<i64>,
    camera: Option<String>,
    aperture: Option<f64>,
    iso: Option<u32>,
    focal_length: Option<f64>,
}

#[derive(Default, Serialize, Deserialize)]
struct Data {
    version: u32,
    items: HashMap<String, Record>,
    #[serde(default)]
    faces: HashMap<String, CachedFaceCount>,
}

pub(super) enum Lookup {
    Hit(LibraryMetadata),
    Changed,
    New,
}

#[derive(Default)]
pub(super) struct SourceCache {
    /// `None` keeps results in memory only.
    file: Option<PathBuf>,
    vault: Option<Arc<vault::LibraryReader>>,
    data: Data,
    dirty: bool,
}

pub(super) fn default_root() -> Option<PathBuf> {
    Some(dirs::cache_dir()?.join("assetvault").join("insights"))
}

pub(super) fn item_key(id: &vault::ItemId) -> String {
    crate::faces::vault::hex(id)
}

impl SourceCache {
    pub(super) fn folder(root: Option<&Path>, folder: &Path) -> Self {
        let name = blake3::hash(crate::fsutil::path_key(folder).as_bytes()).to_hex();
        Self::load(root.map(|root| root.join(format!("{name}.json"))), None)
    }

    pub(super) fn vault(root: Option<&Path>, reader: Arc<vault::LibraryReader>) -> Self {
        let name = reader.sidecar_name();
        Self::load(
            root.map(|root| root.join(format!("{name}.sealed"))),
            Some(reader),
        )
    }

    fn load(file: Option<PathBuf>, vault: Option<Arc<vault::LibraryReader>>) -> Self {
        let data = file
            .as_ref()
            .and_then(|file| std::fs::read(file).ok())
            .and_then(|bytes| match &vault {
                Some(reader) => reader.open_sidecar(&bytes).ok(),
                None => Some(Zeroizing::new(bytes)),
            })
            .and_then(|bytes| serde_json::from_slice::<Data>(&bytes).ok())
            .filter(|data| data.version == VERSION)
            .unwrap_or_else(|| Data {
                version: VERSION,
                ..Data::default()
            });
        Self {
            file,
            vault,
            data,
            dirty: false,
        }
    }

    pub(super) fn get(&self, key: &str, signature: Signature) -> Lookup {
        match self.data.items.get(key) {
            None => Lookup::New,
            Some(record) if record.signature != signature => Lookup::Changed,
            Some(record) => Lookup::Hit(LibraryMetadata {
                capture_time: record
                    .capture_ms
                    .and_then(DateTime::from_timestamp_millis)
                    .map(|time| time.naive_utc()),
                camera: record.camera.clone(),
                aperture: record.aperture,
                iso: record.iso,
                focal_length: record.focal_length,
            }),
        }
    }

    pub(super) fn insert(&mut self, key: String, signature: Signature, value: &LibraryMetadata) {
        self.data.items.insert(
            key,
            Record {
                signature,
                capture_ms: value
                    .capture_time
                    .map(|time| time.and_utc().timestamp_millis()),
                camera: value.camera.clone(),
                aperture: value.aperture,
                iso: value.iso,
                focal_length: value.focal_length,
            },
        );
        self.dirty = true;
    }

    /// Saved vault face counts. The caller reports whether it changed them.
    pub(super) fn update_faces<T>(
        &mut self,
        update: impl FnOnce(&mut HashMap<String, CachedFaceCount>) -> (T, bool),
    ) -> T {
        let (value, changed) = update(&mut self.data.faces);
        self.dirty |= changed;
        value
    }

    /// Forget items that have left the source. An empty listing is ignored:
    /// it may be a drive that is not mounted.
    pub(super) fn retain(&mut self, present: &HashSet<String>) {
        if present.is_empty() {
            return;
        }
        let before = self.data.items.len() + self.data.faces.len();
        self.data.items.retain(|key, _| present.contains(key));
        self.data.faces.retain(|key, _| present.contains(key));
        self.dirty |= before != self.data.items.len() + self.data.faces.len();
    }

    /// Best effort: without a saved file the next visit simply scans again.
    pub(super) fn save(&mut self) {
        if std::mem::take(&mut self.dirty) {
            let _ = self.write();
        }
    }

    fn write(&self) -> Option<()> {
        let file = self.file.as_ref()?;
        let plain = Zeroizing::new(serde_json::to_vec(&self.data).ok()?);
        let sealed;
        let bytes = match &self.vault {
            Some(reader) => {
                sealed = reader.seal_sidecar(&plain).ok()?;
                sealed.as_slice()
            }
            None => plain.as_slice(),
        };
        let folder = file.parent()?;
        std::fs::create_dir_all(folder).ok()?;
        let mut temp = tempfile::NamedTempFile::new_in(folder).ok()?;
        temp.write_all(bytes).ok()?;
        temp.persist(file).ok()?;
        Some(())
    }
}
