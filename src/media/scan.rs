use std::collections::HashSet;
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
        self.extension()
            .is_some_and(|e| e == "heic" || e == "heif")
    }
}

/// Supported image extensions.
pub const IMAGE_EXTS: &[&str] = &[
    "jpg", "jpeg", "png", "gif", "bmp", "tiff", "tif", "webp", "heic", "heif", "avif",
];

/// Supported 3D extensions.
pub const MESH_EXTS: &[&str] = &["stl", "obj", "3mf", "ply"];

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

pub fn modified_seconds(path: &Path) -> i64 {
    fs::metadata(path)
        .ok()
        .and_then(|m| m.modified().ok())
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

/// Scan a single directory (non-recursive) for media files.
pub fn scan_dir_shallow(dir: &Path) -> Vec<MediaFile> {
    let mut files = Vec::new();
    let Ok(entries) = fs::read_dir(dir) else {
        return files;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_file() && is_supported_media(&path) {
            if let Ok(meta) = fs::metadata(&path) {
                files.push(MediaFile {
                    path,
                    size: meta.len(),
                    mtime: meta.modified().unwrap_or(std::time::UNIX_EPOCH),
                });
            }
        }
    }
    files.sort_by(|a, b| b.path.cmp(&a.path));
    files
}

/// Scan directories for media files, using cache if available.
pub fn scan_folders(folders: &[PathBuf]) -> Vec<MediaFile> {
    let mut seen = HashSet::new();
    let mut files = Vec::new();

    for folder in folders {
        let cached = crate::media::cache::load_dir_index(folder);
        let paths: Vec<PathBuf> = if let Some(cached) = cached {
            // Verify cache is still valid (directory mtime unchanged)
            let dir_mtime = modified_seconds(folder);
            if cached.dir_mtime == dir_mtime {
                // Filter to files that still exist
                cached
                    .files
                    .iter()
                    .filter(|f| f.0.exists() && is_supported_media(&f.0))
                    .map(|f| f.0.clone())
                    .collect()
            } else {
                walk_dir(folder, &mut seen)
            }
        } else {
            walk_dir(folder, &mut seen)
        };

        for path in paths {
            if seen.insert(path.clone()) {
                if let Ok(meta) = fs::metadata(&path) {
                    files.push(MediaFile {
                        path,
                        size: meta.len(),
                        mtime: meta.modified().unwrap_or(std::time::UNIX_EPOCH),
                    });
                }
            }
        }
    }

    // Save cache for each folder
    for folder in folders {
        let dir_mtime = modified_seconds(folder);
        let files: Vec<(PathBuf, u64, i64)> = files
            .iter()
            .filter(|f| f.path.starts_with(folder))
            .map(|f| (f.path.clone(), f.size, modified_seconds(&f.path)))
            .collect();
        crate::media::cache::save_dir_index(folder, dir_mtime, &files);
    }

    files
}

fn walk_dir(dir: &Path, seen: &mut HashSet<PathBuf>) -> Vec<PathBuf> {
    let mut results = Vec::new();
    let Ok(entries) = fs::read_dir(dir) else {
        return results;
    };

    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            // Skip hidden dirs and common non-photo dirs
            let name = path
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("");
            if name.starts_with('.') || name == "node_modules" || name == "__MACOSX" {
                continue;
            }
            results.extend(walk_dir(&path, seen));
        } else if is_supported_media(&path) && seen.insert(path.clone()) {
            results.push(path);
        }
    }

    results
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
        assert!(!is_supported_3d(Path::new("/a/b.jpg")));
    }
}
