use std::fs;
use std::path::{Path, PathBuf};

/// A media file: path + size + mtime.
#[derive(Debug, Clone)]
pub struct MediaFile {
    pub path: PathBuf,
    pub size: u64,
    pub mtime: std::time::SystemTime,
}

impl MediaFile {
    pub fn name(&self) -> &str {
        self.path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("?")
    }

    /// Reversible display name for search and folder cards. Unlike `name`,
    /// this never collapses distinct non-UTF-8 filenames to `?`.
    pub fn display_name(&self) -> String {
        crate::fsutil::display_os_str(self.path.file_name().unwrap_or_default())
    }

    pub fn extension(&self) -> Option<String> {
        self.path
            .extension()
            .and_then(|e| e.to_str())
            .map(|e| e.to_ascii_lowercase())
    }

    pub fn is_3d(&self) -> bool {
        is_supported_3d(&self.path)
    }

    pub fn is_gif(&self) -> bool {
        self.extension().is_some_and(|e| e == "gif")
    }

    pub fn is_heic(&self) -> bool {
        crate::media::hdr::is_heic_path(&self.path)
    }
}

/// Supported image extensions.
pub const IMAGE_EXTS: &[&str] = &[
    "jpg", "jpeg", "png", "gif", "bmp", "tiff", "tif", "webp", "heic", "heif", "avif",
];

/// Supported 3D extensions.
pub const MESH_EXTS: &[&str] = &["stl", "obj", "3mf"];

pub fn is_supported_image(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .map(|e| IMAGE_EXTS.contains(&e.to_ascii_lowercase().as_str()))
        .unwrap_or(false)
}

pub fn is_supported_3d(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .map(|e| MESH_EXTS.contains(&e.to_ascii_lowercase().as_str()))
        .unwrap_or(false)
}

pub fn is_supported_media(path: &Path) -> bool {
    is_supported_image(path) || is_supported_3d(path)
}

/// Scan a single directory (non-recursive) for media files, in descending path order.
pub fn scan_dir_shallow(dir: &Path) -> Vec<MediaFile> {
    let mut files = Vec::new();
    let Ok(entries) = fs::read_dir(dir) else {
        return files;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if is_supported_media(&path)
            && let Ok(meta) = fs::metadata(&path)
            && meta.is_file()
        {
            files.push(MediaFile {
                path,
                size: meta.len(),
                mtime: meta.modified().unwrap_or(std::time::UNIX_EPOCH),
            });
        }
    }
    files.sort_by(|a, b| b.path.cmp(&a.path));
    files
}

/// Find a file in the descending path order returned by `scan_dir_shallow`.
pub fn find_scanned_file<'a>(files: &'a [MediaFile], path: &Path) -> Option<&'a MediaFile> {
    let index = files.binary_search_by(|file| path.cmp(&file.path)).ok()?;
    files.get(index)
}

/// Split the first visible cards (in display order) from the background queue.
pub fn prioritize_visible(
    files: &[MediaFile],
    visible: &[MediaFile],
    limit: usize,
) -> (Vec<MediaFile>, Vec<MediaFile>) {
    let first: Vec<_> = visible.iter().take(limit).cloned().collect();
    let first_paths: std::collections::HashSet<_> = first.iter().map(|file| &file.path).collect();
    let rest = files.iter().filter(|file| !first_paths.contains(&file.path)).cloned().collect();
    (first, rest)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recognizes_image_extensions() {
        assert!(is_supported_image(Path::new("/a/b.jpg")));
        assert!(is_supported_image(Path::new("/a/b.PNG")));
        assert!(is_supported_image(Path::new("/a/b.heic")));
        assert!(!is_supported_image(Path::new("/a/b.txt")));
        assert!(!is_supported_image(Path::new("/a/b")));
    }

    #[test]
    fn recognizes_3d_extensions() {
        assert!(is_supported_3d(Path::new("/a/b.stl")));
        assert!(is_supported_3d(Path::new("/a/b.OBJ")));
        assert!(is_supported_3d(Path::new("/a/b.3mf")));
        assert!(!is_supported_3d(Path::new("/a/b.ply")));
        assert!(!is_supported_3d(Path::new("/a/b.jpg")));
    }

    #[test]
    fn finds_startup_entries_in_the_full_scan_including_missing_files() {
        let folder = tempfile::tempdir().unwrap();
        for name in ["a.jpg", "c.png", "z.jpg"] {
            fs::write(folder.path().join(name), name).unwrap();
        }
        let files = scan_dir_shallow(folder.path());
        assert_eq!(files.iter().map(MediaFile::name).collect::<Vec<_>>(), ["z.jpg", "c.png", "a.jpg"]);
        for file in &files {
            assert_eq!(find_scanned_file(&files, &file.path).unwrap().size, file.size);
        }
        assert!(find_scanned_file(&files, &folder.path().join("b.jpg")).is_none());
    }

    #[test]
    fn visible_files_come_first_without_dropping_filtered_files() {
        let file = |name: &str| MediaFile {
            path: PathBuf::from(name),
            size: 0,
            mtime: std::time::UNIX_EPOCH,
        };
        let all = [file("z.jpg"), file("hidden.jpg"), file("a.jpg"), file("b.jpg")];
        let visible = [file("b.jpg"), file("a.jpg"), file("z.jpg")];
        let (first, rest) = prioritize_visible(&all, &visible, 2);
        assert_eq!(first.iter().map(MediaFile::name).collect::<Vec<_>>(), ["b.jpg", "a.jpg"]);
        assert_eq!(rest.iter().map(MediaFile::name).collect::<Vec<_>>(), ["z.jpg", "hidden.jpg"]);
    }

    #[test]
    fn display_names_are_reversible_and_not_question_marks() {
        let file = |name: &str| MediaFile {
            path: PathBuf::from(name),
            size: 0,
            mtime: std::time::UNIX_EPOCH,
        };
        assert_eq!(file("ada.jpg").display_name(), "ada.jpg");
        assert_eq!(file("§xFF;.jpg").display_name(), "§_xFF;.jpg");

        #[cfg(unix)]
        {
            use std::ffi::OsString;
            use std::os::unix::ffi::OsStringExt;

            let raw = MediaFile {
                path: PathBuf::from(OsString::from_vec(b"nonutf8-\xff.jpg".to_vec())),
                size: 0,
                mtime: std::time::UNIX_EPOCH,
            };
            assert_eq!(raw.display_name(), "nonutf8-§xFF;.jpg");
            assert_ne!(raw.display_name(), raw.name());
        }
    }

    #[test]
    fn media_file_helpers_share_the_same_format_checks() {
        let file = |name: &str| MediaFile {
            path: PathBuf::from(name),
            size: 0,
            mtime: std::time::UNIX_EPOCH,
        };
        let gif = file("/a/animation.gif");
        assert!(gif.is_gif());
        assert!(!gif.is_3d());
        assert!(!gif.is_heic());

        let model = file("/a/model.3mf");
        assert!(model.is_3d());
        assert!(crate::media::thumb::is_3d(&model.path));
        assert!(!file("/a/model.ply").is_3d());
        assert!(!crate::media::thumb::is_3d(Path::new("/a/model.ply")));

        let heic = file("/a/photo.HEIC");
        assert!(heic.is_heic());
        assert!(!file("/a/photo.avif").is_heic());
    }
}
