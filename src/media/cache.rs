use blake3;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

fn cache_dir() -> PathBuf {
    dirs::cache_dir()
        .unwrap_or_else(|| PathBuf::from("/tmp"))
        .join("assetvault")
}

fn hash_path(path: &Path) -> String {
    // `path_key` canonicalizes and, unlike a lossy conversion, keeps distinct
    // non-UTF-8 names apart. Ordinary paths keep their existing cache entries.
    blake3::hash(crate::fsutil::path_key(path).as_bytes())
        .to_hex()
        .to_string()
}

// ─── EXIF Cache ─────────────────────────────────────────────────────────────

pub fn load_exif(path: &Path) -> Option<Vec<String>> {
    let hash = hash_path(path);
    let file = cache_dir().join(format!("{hash}.exif.json"));

    // Quick mtime check
    let Ok(cache_meta) = fs::metadata(&file) else {
        return None;
    };
    let cache_mtime = cache_meta.modified().ok()?;
    let source_mtime = fs::metadata(path).ok()?.modified().ok()?;
    if cache_mtime < source_mtime {
        return None;
    }

    let data = fs::read_to_string(file).ok()?;
    serde_json::from_str(&data).ok()
}

pub fn save_exif(path: &Path, lines: &[String]) {
    let hash = hash_path(path);
    let file = cache_dir().join(format!("{hash}.exif.json"));
    if let Some(parent) = file.parent() {
        let _ = fs::create_dir_all(parent);
    }
    if let Ok(json) = serde_json::to_string(lines) {
        let tmp = file.with_extension("json.tmp");
        let _ = fs::write(&tmp, json);
        let _ = fs::rename(&tmp, file);
    }
}

// ─── Location (GPS) Cache ───────────────────────────────────────────────────

/// Load a cached GPS location for `path`.
///
/// `Some(None)` = cached result "this file has no location",
/// `Some(Some(point))` = cached coordinate, `None` = not cached / stale.
pub fn load_location(path: &Path) -> Option<Option<crate::media::geo::GeoPoint>> {
    let hash = hash_path(path);
    let file = cache_dir().join(format!("{hash}.geo.json"));
    let cache_meta = fs::metadata(&file).ok()?;
    let cache_mtime = cache_meta.modified().ok()?;
    let source_mtime = fs::metadata(path).ok()?.modified().ok()?;
    if cache_mtime < source_mtime {
        return None;
    }
    let data = fs::read_to_string(file).ok()?;
    let value: serde_json::Value = serde_json::from_str(&data).ok()?;
    match value.get("location") {
        Some(serde_json::Value::Null) | None => Some(None),
        Some(point) => serde_json::from_value(point.clone()).ok().map(Some),
    }
}

/// Store the GPS location (or absence of one) for `path`.
pub fn save_location(path: &Path, location: Option<crate::media::geo::GeoPoint>) {
    let hash = hash_path(path);
    let file = cache_dir().join(format!("{hash}.geo.json"));
    if let Some(parent) = file.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let value = match location {
        Some(point) => serde_json::json!({ "location": point }),
        None => serde_json::json!({ "location": null }),
    };
    if let Ok(json) = serde_json::to_string(&value) {
        let tmp = file.with_extension("json.tmp");
        let _ = fs::write(&tmp, json);
        let _ = fs::rename(&tmp, file);
    }
}

// ─── HEIC/HEIF HDR Cache ─────────────────────────────────────────────────────

#[derive(serde::Deserialize, serde::Serialize)]
enum HdrResult {
    Hdr,
    Sdr,
    Unknown,
}

#[derive(serde::Deserialize, serde::Serialize)]
struct HdrEntry {
    source_mtime: SystemTime,
    source_size: u64,
    result: HdrResult,
}

fn hdr_cache_file(root: &Path, path: &Path) -> PathBuf {
    root.join(format!("{}.hdr.v1.json", hash_path(path)))
}

/// `Some(None)` means the parser found no badge, not that the cache is missing.
pub fn load_hdr(file: &super::scan::MediaFile) -> Option<Option<bool>> {
    load_hdr_in(&cache_dir(), file)
}

fn load_hdr_in(root: &Path, file: &super::scan::MediaFile) -> Option<Option<bool>> {
    let data = fs::read(hdr_cache_file(root, &file.path)).ok()?;
    let entry: HdrEntry = serde_json::from_slice(&data).ok()?;
    if entry.source_mtime != file.mtime || entry.source_size != file.size {
        return None;
    }
    Some(match entry.result {
        HdrResult::Hdr => Some(true),
        HdrResult::Sdr => Some(false),
        HdrResult::Unknown => None,
    })
}

pub fn save_hdr(file: &super::scan::MediaFile, hdr: Option<bool>) {
    let _ = save_hdr_in(&cache_dir(), file, hdr);
}

fn save_hdr_in(
    root: &Path,
    file: &super::scan::MediaFile,
    hdr: Option<bool>,
) -> std::io::Result<()> {
    let entry = HdrEntry {
        source_mtime: file.mtime,
        source_size: file.size,
        result: match hdr {
            Some(true) => HdrResult::Hdr,
            Some(false) => HdrResult::Sdr,
            None => HdrResult::Unknown,
        },
    };
    fs::create_dir_all(root)?;
    let mut tmp = tempfile::NamedTempFile::new_in(root)?;
    serde_json::to_writer(&mut tmp, &entry)?;
    tmp.persist(hdr_cache_file(root, &file.path))?;
    Ok(())
}

// ─── Thumbnail Cache ────────────────────────────────────────────────────────

// Old image-crate thumbnails lost EXIF orientation during JPEG encoding.
// Rebuild those lazily, without reprocessing the unchanged sips / 3D caches.
fn thumbnail_file(path: &Path) -> PathBuf {
    let hash = hash_path(path);
    let suffix = if super::thumb::needs_preview(path) {
        "jpg"
    } else {
        "v2.jpg"
    };
    cache_dir().join("thumbs").join(format!("{hash}.{suffix}"))
}

/// Drop everything derived from the contents of `path`, returning the cached
/// images. A replacement file can be older than the cache, so modification
/// times alone would keep the previous photo's thumbnail.
pub fn forget(path: &Path) -> [PathBuf; 2] {
    let hash = hash_path(path);
    for kind in ["exif", "geo", "ai"] {
        let _ = fs::remove_file(cache_dir().join(format!("{hash}.{kind}.json")));
    }
    let images = [
        thumbnail_file(path),
        preview_dir().join(format!("{hash}.jpg")),
    ];
    for image in &images {
        let _ = fs::remove_file(image);
    }
    images
}

pub fn save_thumb(path: &Path, jpeg: &[u8]) {
    let file = thumbnail_file(path);
    if let Some(parent) = file.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let tmp = file.with_extension("jpg.tmp");
    let _ = fs::write(&tmp, jpeg);
    let _ = fs::rename(&tmp, file);
}

/// Return the cached thumbnail path if it exists and is fresh (not older than
/// the source file).
pub fn thumb_path(path: &Path) -> Option<PathBuf> {
    thumb_path_at(path, fs::metadata(path).ok()?.modified().ok()?)
}

/// Use the metadata already collected by the folder scan.
pub fn scanned_thumb_path(source: &super::scan::MediaFile) -> Option<PathBuf> {
    thumb_path_at(&source.path, source.mtime)
}

fn thumb_path_at(path: &Path, source_mtime: SystemTime) -> Option<PathBuf> {
    let file = thumbnail_file(path);
    let cache_mtime = fs::metadata(&file).ok()?.modified().ok()?;
    (cache_mtime >= source_mtime).then_some(file)
}

// ─── First-screen Folder Snapshot ────────────────────────────────────────────

const STARTUP_SNAPSHOT_LIMIT: usize = 12;

#[derive(serde::Deserialize, serde::Serialize)]
struct StartupFile {
    name: String,
    mtime: SystemTime,
    size: u64,
}

pub struct StartupThumbnail {
    pub file: super::scan::MediaFile,
    pub thumbnail: PathBuf,
}

fn startup_file(root: &Path, folder: &Path) -> PathBuf {
    root.join(format!("{}.startup.v1.json", hash_path(folder)))
}

pub fn save_startup_folder(
    folder: &Path,
    files: &[super::scan::MediaFile],
    is_hidden: impl Fn(&Path) -> bool,
) {
    let _ = save_startup_in(&cache_dir(), folder, files, is_hidden);
}

fn save_startup_in(
    root: &Path,
    folder: &Path,
    files: &[super::scan::MediaFile],
    is_hidden: impl Fn(&Path) -> bool,
) -> std::io::Result<()> {
    let mut sorted: Vec<_> = files.iter().collect();
    sorted.sort_by_cached_key(|file| file.name().to_lowercase());
    let entries: Vec<_> = sorted
        .into_iter()
        // Hidden files are never previewed, so don't let them use up the slots.
        .filter(|file| !is_hidden(&file.path))
        .take(STARTUP_SNAPSHOT_LIMIT)
        .filter_map(|file| {
            let name = file.path.file_name()?.to_str()?.to_owned();
            Some(StartupFile {
                name,
                mtime: file.mtime,
                size: file.size,
            })
        })
        .collect();
    let path = startup_file(root, folder);
    let bytes = serde_json::to_vec(&entries)?;
    if fs::read(&path).ok().as_deref() == Some(bytes.as_slice()) {
        return Ok(());
    }
    fs::create_dir_all(root)?;
    let mut tmp = tempfile::NamedTempFile::new_in(root)?;
    std::io::Write::write_all(&mut tmp, &bytes)?;
    tmp.persist(path)?;
    Ok(())
}

pub fn startup_thumbnails(
    folder: &Path,
    is_hidden: impl Fn(&Path) -> bool,
) -> Vec<StartupThumbnail> {
    load_startup_in(&cache_dir(), folder, is_hidden, scanned_thumb_path).unwrap_or_default()
}

fn load_startup_in(
    root: &Path,
    folder: &Path,
    is_hidden: impl Fn(&Path) -> bool,
    thumb_path: impl Fn(&super::scan::MediaFile) -> Option<PathBuf>,
) -> Option<Vec<StartupThumbnail>> {
    use std::io::Read as _;

    let mut bytes = Vec::new();
    fs::File::open(startup_file(root, folder))
        .ok()?
        .take(64 * 1024)
        .read_to_end(&mut bytes)
        .ok()?;
    let entries: Vec<StartupFile> = serde_json::from_slice(&bytes).ok()?;
    if entries.is_empty() {
        return Some(Vec::new());
    }
    // Require access to the folder without enumerating its contents.
    fs::read_dir(folder).ok()?;
    Some(
        entries
            .into_iter()
            .take(STARTUP_SNAPSHOT_LIMIT)
            .filter_map(|entry| {
                let name = Path::new(&entry.name);
                if name.file_name() != Some(name.as_os_str())
                    || !super::scan::is_supported_media(name)
                {
                    return None;
                }
                let path = folder.join(name);
                // The snapshot is only a hint. Don't show deleted, edited or linked
                // entries, or any path excluded by the current hidden-item settings.
                let meta = fs::symlink_metadata(&path).ok()?;
                if !meta.is_file()
                    || meta.modified().ok()? != entry.mtime
                    || meta.len() != entry.size
                    || is_hidden(&path)
                {
                    return None;
                }
                let file = super::scan::MediaFile {
                    path,
                    mtime: entry.mtime,
                    size: entry.size,
                };
                let thumbnail = thumb_path(&file)?;
                Some(StartupThumbnail { file, thumbnail })
            })
            .collect(),
    )
}

// ─── AI Detection Cache ─────────────────────────────────────────────────────

pub fn load_ai_flag(path: &Path) -> Option<bool> {
    let hash = hash_path(path);
    let file = cache_dir().join(format!("{hash}.ai.json"));
    let cache_meta = fs::metadata(&file).ok()?;
    let cache_mtime = cache_meta.modified().ok()?;
    let source_mtime = fs::metadata(path).ok()?.modified().ok()?;
    if cache_mtime < source_mtime {
        return None;
    }
    let data = fs::read_to_string(file).ok()?;
    let v: serde_json::Value = serde_json::from_str(&data).ok()?;
    v.get("is_ai").and_then(|b| b.as_bool())
}

pub fn save_ai_flag(path: &Path, is_ai: bool) {
    let hash = hash_path(path);
    let file = cache_dir().join(format!("{hash}.ai.json"));
    if let Some(parent) = file.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let tmp = file.with_extension("json.tmp");
    let _ = fs::write(&tmp, serde_json::json!({ "is_ai": is_ai }).to_string());
    let _ = fs::rename(&tmp, file);
}

// ─── Viewer Preview Cache ───────────────────────────────────────────────────

pub fn preview_dir() -> PathBuf {
    let dir = cache_dir().join("previews");
    let _ = fs::create_dir_all(&dir);
    dir
}

/// Return the cached viewer preview path if it exists and is fresh.
pub fn preview_path(path: &Path) -> Option<PathBuf> {
    let hash = hash_path(path);
    let file = preview_dir().join(format!("{hash}.jpg"));
    let cache_meta = fs::metadata(&file).ok()?;
    let cache_mtime = cache_meta.modified().ok()?;
    let source_mtime = fs::metadata(path).ok()?.modified().ok()?;
    if cache_mtime < source_mtime {
        return None;
    }
    Some(file)
}

pub fn save_preview(path: &Path, jpeg: &[u8]) {
    let hash = hash_path(path);
    let file = preview_dir().join(format!("{hash}.jpg"));
    if let Some(parent) = file.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let tmp = file.with_extension("jpg.tmp");
    let _ = fs::write(&tmp, jpeg);
    let _ = fs::rename(&tmp, file);
}

// ─── Added-time Cache ───────────────────────────────────────────────────────

fn added_cache_file(path: &Path) -> PathBuf {
    cache_dir().join(format!("{}.added.json", hash_path(path)))
}

/// First time PrismVault encountered this file during a folder scan.
pub fn added_time(path: &Path) -> Option<SystemTime> {
    let data = fs::read_to_string(added_cache_file(path)).ok()?;
    let value: serde_json::Value = serde_json::from_str(&data).ok()?;
    let ms = value.get("added_ms")?.as_u64()?;
    Some(UNIX_EPOCH + std::time::Duration::from_millis(ms))
}

/// Records and returns the first time this file was seen during scanning.
/// Existing timestamps are preserved across relaunches.
pub fn remember_added(path: &Path) -> Option<SystemTime> {
    if let Some(existing) = added_time(path) {
        return Some(existing);
    }
    let now = SystemTime::now();
    let ms = now
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0);
    let file = added_cache_file(path);
    if let Some(parent) = file.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let tmp = file.with_extension("json.tmp");
    if fs::write(&tmp, serde_json::json!({ "added_ms": ms }).to_string()).is_ok() {
        let _ = fs::rename(&tmp, &file);
    }
    Some(now)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ordinary_paths_keep_their_existing_cache_entries() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("été.jpg");
        fs::write(&path, b"photo").unwrap();
        let canonical = fs::canonicalize(&path).unwrap();
        assert_eq!(
            hash_path(&path),
            blake3::hash(canonical.to_str().unwrap().as_bytes())
                .to_hex()
                .to_string()
        );
    }

    #[cfg(unix)]
    #[test]
    fn distinct_non_utf8_names_do_not_share_cache_entries() {
        use std::ffi::OsStr;
        use std::os::unix::ffi::OsStrExt;

        // Nonexistent paths also cover filesystems that reject these names.
        let folder = Path::new("/assetvault-missing");
        let first = folder.join(OsStr::from_bytes(b"img\xfe.jpg"));
        let second = folder.join(OsStr::from_bytes(b"img\xff.jpg"));
        assert_eq!(first.to_string_lossy(), second.to_string_lossy());
        assert_ne!(hash_path(&first), hash_path(&second));
        assert_ne!(thumbnail_file(&first), thumbnail_file(&second));
    }

    #[test]
    fn startup_snapshot_returns_only_unchanged_visible_files_in_name_order() {
        let temp = tempfile::tempdir().unwrap();
        let folder = temp.path().join("pictures");
        let cache = temp.path().join("cache");
        fs::create_dir(&folder).unwrap();
        for name in ["z.jpg", "a.jpg", "hidden.jpg", "edited.jpg", "deleted.jpg"] {
            fs::write(folder.join(name), b"original").unwrap();
        }
        let files = super::super::scan::scan_dir_shallow(&folder);
        save_startup_in(&cache, &folder, &files, |_| false).unwrap();

        let edited = files
            .iter()
            .find(|file| file.name() == "edited.jpg")
            .unwrap();
        fs::write(&edited.path, b"different length").unwrap();
        fs::File::options()
            .write(true)
            .open(&edited.path)
            .unwrap()
            .set_times(fs::FileTimes::new().set_modified(edited.mtime))
            .unwrap();
        fs::remove_file(folder.join("deleted.jpg")).unwrap();
        let result = load_startup_in(
            &cache,
            &folder,
            |path| path.ends_with("hidden.jpg"),
            |file| Some(file.path.with_extension("thumb.jpg")),
        )
        .unwrap();
        assert_eq!(
            result
                .iter()
                .map(|item| item.file.name())
                .collect::<Vec<_>>(),
            ["a.jpg", "z.jpg"]
        );
        assert_eq!(result[0].thumbnail, folder.join("a.thumb.jpg"));
    }

    #[test]
    fn hidden_files_do_not_use_up_startup_preview_slots() {
        let temp = tempfile::tempdir().unwrap();
        let folder = temp.path().join("pictures");
        let cache = temp.path().join("cache");
        fs::create_dir(&folder).unwrap();
        for index in 0..STARTUP_SNAPSHOT_LIMIT {
            fs::write(folder.join(format!("a-hidden-{index:02}.jpg")), b"x").unwrap();
        }
        fs::write(folder.join("visible.jpg"), b"x").unwrap();
        let files = super::super::scan::scan_dir_shallow(&folder);
        let hidden = |path: &Path| path.to_string_lossy().contains("a-hidden-");
        save_startup_in(&cache, &folder, &files, hidden).unwrap();
        let result =
            load_startup_in(&cache, &folder, hidden, |file| Some(file.path.clone())).unwrap();
        assert_eq!(result.len(), 1);
        assert_eq!(result[0].file.name(), "visible.jpg");
    }

    #[test]
    fn startup_snapshot_rejects_paths_outside_the_folder() {
        let temp = tempfile::tempdir().unwrap();
        let folder = temp.path().join("pictures");
        let cache = temp.path().join("cache");
        fs::create_dir(&folder).unwrap();
        fs::create_dir(&cache).unwrap();
        let outside = temp.path().join("outside.jpg");
        fs::write(&outside, b"outside").unwrap();
        let meta = fs::metadata(&outside).unwrap();
        let forged = StartupFile {
            name: "../outside.jpg".into(),
            mtime: meta.modified().unwrap(),
            size: meta.len(),
        };
        fs::write(
            startup_file(&cache, &folder),
            serde_json::to_vec(&[forged]).unwrap(),
        )
        .unwrap();
        let result = load_startup_in(
            &cache,
            &folder,
            |_| false,
            |_| panic!("must not probe a thumbnail"),
        );
        assert!(result.unwrap().is_empty());
    }

    #[test]
    fn hdr_cache_reuses_known_and_unknown_results_until_source_changes() {
        let temp = tempfile::tempdir().unwrap();
        let cache = temp.path().join("cache");
        let path = temp.path().join("photo.heic");
        fs::write(&path, b"original").unwrap();
        // An mtime ahead of the cache file must not itself force a rescan.
        let future = SystemTime::now() + std::time::Duration::from_secs(3600);
        fs::File::options()
            .write(true)
            .open(&path)
            .unwrap()
            .set_times(fs::FileTimes::new().set_modified(future))
            .unwrap();
        let scan = || super::super::scan::scan_dir_shallow(temp.path()).remove(0);
        let file = scan();
        assert_eq!(load_hdr_in(&cache, &file), None);
        for hdr in [Some(true), Some(false), None] {
            save_hdr_in(&cache, &file, hdr).unwrap();
            assert_eq!(load_hdr_in(&cache, &scan()), Some(hdr));
        }
        let older = file.mtime - std::time::Duration::from_secs(1);
        fs::File::options()
            .write(true)
            .open(&path)
            .unwrap()
            .set_times(fs::FileTimes::new().set_modified(older))
            .unwrap();
        assert_eq!(load_hdr_in(&cache, &scan()), None);
        fs::write(&path, b"new length").unwrap();
        fs::File::options()
            .write(true)
            .open(&path)
            .unwrap()
            .set_times(fs::FileTimes::new().set_modified(file.mtime))
            .unwrap();
        assert_eq!(load_hdr_in(&cache, &scan()), None);
    }
}
