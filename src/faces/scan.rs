//! Background face-scan chunk processing for plaintext folders.

use std::path::{Path, PathBuf};

use crate::faces::index::{FaceIndex, path_key};
use crate::faces::{FaceEngine, models_dir};

#[derive(Debug, Default)]
pub struct ScanReport {
    /// Files analysed in this chunk.
    pub analyzed: usize,
    /// Files unchanged since the last scan, or without a decoded preview.
    pub skipped: usize,
    /// Total faces detected in analysed files.
    pub faces: usize,
    /// Faces assigned to identities created for the current photo.
    pub new_faces: usize,
    /// Faces assigned to identities present before the current photo.
    pub known_faces: usize,
    /// Number of files that failed to decode or analyse.
    pub errors: usize,
}

pub(crate) fn file_signature(path: &Path) -> Option<(i64, i64)> {
    let meta = std::fs::metadata(path).ok()?;
    let size = meta.len() as i64;
    let mtime = meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0);
    Some((mtime, size))
}

/// Scans a chunk of files: loads the face engine once, updates the SQLite
/// index transactionally per file, and returns progress counters.
///
/// `models_override` lets the caller pass a resolved models directory; when
/// `None`, [`models_dir`] is used.
pub fn scan_chunk(
    paths: &[PathBuf],
    index_path: &Path,
    models_override: Option<&Path>,
) -> Result<ScanReport, String> {
    let resolved_models = match models_override {
        Some(dir) => dir.to_path_buf(),
        None => models_dir().ok_or_else(|| {
            "Face models not found. Run scripts/fetch-face-models.sh or bundle assets/faces."
                .to_string()
        })?,
    };
    let mut index = FaceIndex::open(index_path)?;
    let mut engine = FaceEngine::load_from_dir(&resolved_models)?;
    let mut report = ScanReport::default();

    for path in paths {
        let Some((mtime, size)) = file_signature(path) else {
            report.skipped += 1;
            continue;
        };
        let key = path_key(path);
        if index.is_file_current(&key, mtime, size)? {
            report.skipped += 1;
            continue;
        }
        let bytes = match std::fs::read(path) {
            Ok(bytes) => bytes,
            Err(_) => {
                report.errors += 1;
                continue;
            }
        };
        let Some(decoded) = crate::media::thumb::decode_path_bytes_for_analysis(
            path,
            &bytes,
            crate::media::thumb::PREVIEW_MAX,
        ) else {
            report.errors += 1;
            continue;
        };
        let rgb = decoded.to_rgb8();
        match engine.analyze(&rgb) {
            Ok(faces) => {
                let assignment = index.store_file_faces_report(&key, mtime, size, &faces)?;
                report.faces += assignment.faces;
                report.new_faces += assignment.new_faces;
                report.known_faces += assignment.known_faces;
                report.analyzed += 1;
            }
            Err(_) => {
                report.errors += 1;
            }
        }
    }
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::faces::index::FaceIndex;

    #[test]
    fn scan_chunk_indexes_and_skips_unchanged_photos() {
        let Ok(image_path) = std::env::var("ASSETVAULT_FACE_TEST_IMAGE") else {
            eprintln!("skipping: set ASSETVAULT_FACE_TEST_IMAGE to a test photo");
            return;
        };
        let Some(models) = models_dir() else {
            eprintln!("skipping: run scripts/fetch-face-models.sh first");
            return;
        };
        let dir = tempfile::tempdir().unwrap();
        let photo = dir.path().join("photo.jpg");
        std::fs::copy(&image_path, &photo).unwrap();
        let index_path = dir.path().join("faces.sqlite");
        let first = match scan_chunk(std::slice::from_ref(&photo), &index_path, Some(&models)) {
            Ok(report) => report,
            Err(e) if e.contains("ONNX Runtime library not found") => {
                eprintln!("skipping: {e}");
                return;
            }
            Err(e) => panic!("scan failed: {e}"),
        };
        assert_eq!(first.analyzed, 1);
        assert!(first.faces >= 1);
        let index = FaceIndex::open(&index_path).unwrap();
        let key = path_key(&photo);
        assert_eq!(index.faces_for_path(&key).unwrap().len(), first.faces);
        assert!(!index.summaries(None).unwrap().is_empty());

        let second = scan_chunk(std::slice::from_ref(&photo), &index_path, Some(&models)).unwrap();
        assert_eq!(second.analyzed, 0);
        assert_eq!(second.skipped, 1);
        assert_eq!(second.faces, 0);

        let cropped = crate::faces::face_crop_rgba(&photo, [0.0, 0.0, 64.0, 64.0], 96);
        assert!(cropped.is_some());
        assert_eq!(cropped.unwrap().dimensions(), (96, 96));
    }
}
