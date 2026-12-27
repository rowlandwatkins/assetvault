//! Metadata sidecars, model-folder sorting and tag summary CSVs.

use crate::civitai_download::downloader::Downloader;
use crate::civitai_download::log;
use crate::civitai_download::util;
use serde_json::{Map, Value};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::time::Duration;

const VIDEO_EXTENSIONS: [&str; 2] = [".mp4", ".webm"];

fn csv_escape(field: &str) -> String {
    if field.contains(',') || field.contains('"') || field.contains('\n') || field.contains('\r') {
        format!("\"{}\"", field.replace('"', "\"\""))
    } else {
        field.to_string()
    }
}

fn relative_to(path: &Path, base: &Path) -> String {
    if path.exists()
        && base.exists()
        && let Ok(rel) = path.strip_prefix(base)
    {
        return rel.to_string_lossy().to_string();
    }
    path.to_string_lossy().to_string()
}

/// Move without replacing an existing file or copying across volumes.
fn safe_move(src: &Path, dst: &Path) -> bool {
    let src_basename = src
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_default();
    if let Some(parent) = dst.parent()
        && !parent.as_os_str().is_empty()
        && let Err(e) = std::fs::create_dir_all(parent)
    {
        log::error(format!(
            "Failed to create destination directory '{}' for move: {e}",
            parent.display()
        ));
        return false;
    }
    if !src.exists() {
        log::warn(format!(
            "Source file does not exist at start of move: {}",
            src.display()
        ));
        return false;
    }
    let max_retries = 5u32;
    for attempt in 1..=max_retries {
        if !src.exists() {
            log::warn(format!(
                "Source file vanished before move attempt {attempt}: {}",
                src.display()
            ));
            return false;
        }
        match crate::fsutil::rename_noreplace(src, dst) {
            Ok(()) => return true,
            Err(rename_err) => {
                // Never fall back to a destructive copy/delete across volumes.
                if matches!(
                    rename_err.kind(),
                    std::io::ErrorKind::AlreadyExists | std::io::ErrorKind::CrossesDevices
                ) {
                    log::warn(format!("Leaving {src_basename} in place: {rename_err}"));
                    return false;
                } else if attempt < max_retries {
                    log::debug(format!(
                        "Move attempt {attempt}/{max_retries} failed for '{src_basename}' ({rename_err}), retrying..."
                    ));
                } else {
                    log::error(format!(
                        "Failed to move '{src_basename}' after {max_retries} attempts: {rename_err}"
                    ));
                    return false;
                }
            }
        }
        std::thread::sleep(Duration::from_secs_f64(0.5 * attempt as f64));
    }
    false
}

#[test]
fn sorting_does_not_replace_a_destination() {
    let dir = tempfile::tempdir().unwrap();
    let src = dir.path().join("a.jpg");
    let dst = dir.path().join("existing.jpg");
    std::fs::write(&src, b"source").unwrap();
    std::fs::write(&dst, b"mine").unwrap();
    assert!(!safe_move(&src, &dst));
    assert_eq!(std::fs::read(src).unwrap(), b"source");
    assert_eq!(std::fs::read(dst).unwrap(), b"mine");
}

impl Downloader {
    pub(crate) fn record_sidecar(&self, media: PathBuf, result: std::io::Result<PathBuf>) {
        use std::sync::atomic::Ordering;
        match result {
            Ok(path) if !self.cfg.no_sort => {
                self.sort_pairs.lock().unwrap().insert(path, media);
            }
            Ok(_) => {}
            Err(e) => {
                let counter = if e.kind() == std::io::ErrorKind::AlreadyExists {
                    &self.sidecar_conflicts
                } else {
                    &self.sidecar_errors
                };
                counter.fetch_add(1, Ordering::Relaxed);
                log::warn(format!("Media saved but sidecar not written: {e}"));
            }
        }
    }

    /// Write the `_meta.txt` or `_no_meta.txt` sidecar next to a downloaded file.
    pub(crate) fn write_meta_data(
        &self,
        meta: &Map<String, Value>,
        base_output_path_no_ext: &Path,
        image_id: &str,
        username: Option<&str>,
        base_model: Option<&str>,
    ) -> std::io::Result<PathBuf> {
        let username = username.unwrap_or("unknown_user");
        let empty_meta = meta.is_empty()
            || meta
                .values()
                .all(|v| util::meta_value_to_text(v).trim().is_empty());

        let (suffix, lines): (&str, Vec<String>) = if empty_meta {
            (
                "_no_meta.txt",
                vec![
                    "No metadata available.".to_string(),
                    format!(
                        "URL: {}/images/{image_id}?username={username}",
                        util::CIVITAI_WEB_URL
                    ),
                ],
            )
        } else {
            let mut lines = Vec::new();
            if let Some(model) = base_model
                && !meta.contains_key("Model")
            {
                lines.push(format!("Model: {model}"));
            }
            for (key, value) in meta {
                lines.push(format!("{key}: {}", util::meta_value_to_text(value)));
            }
            ("_meta.txt", lines)
        };

        let invalid = || std::io::Error::other("Invalid metadata path");
        let directory = base_output_path_no_ext.parent().ok_or_else(invalid)?;
        let base_filename = base_output_path_no_ext
            .file_name()
            .ok_or_else(invalid)?
            .to_string_lossy();
        let meta_filename = format!("{base_filename}{suffix}");
        let directory_len = directory.to_string_lossy().chars().count();
        let max_fname_len = self
            .cfg
            .max_path_length
            .saturating_sub(directory_len)
            .saturating_sub(1);
        if max_fname_len < meta_filename.chars().count() {
            return Err(std::io::Error::other("Metadata path too long"));
        }
        let path = directory.join(meta_filename);
        super::publication::sidecar(&path, &lines.join("\n"))?;
        Ok(path)
    }

    /// Sort downloaded media and sidecars into per-model subfolders.
    pub(crate) fn sort_images_by_model_name(&self, base_dir: &Path) {
        log::info(format!("Starting sort process in: {}", base_dir.display()));
        if !base_dir.is_dir() {
            log::warn(format!(
                "Sort directory does not exist: {}",
                base_dir.display()
            ));
            return;
        }
        let no_meta_dir = base_dir.join("no_metadata");
        let invalid_meta_dir = base_dir.join("invalid_metadata");

        // Never infer pairs from unrelated or conflicting files in the folder.
        let pairs: BTreeMap<_, _> = self
            .sort_pairs
            .lock()
            .unwrap()
            .extract_if(|path, _| path.parent() == Some(base_dir))
            .collect();
        if pairs.is_empty() {
            log::info(format!(
                "No metadata files found to process in {}",
                base_dir.display()
            ));
            return;
        }
        let _ = std::fs::create_dir_all(&no_meta_dir);
        let _ = std::fs::create_dir_all(&invalid_meta_dir);
        log::debug(format!(
            "Found {} meta files to process in {}",
            pairs.len(),
            base_dir.display()
        ));

        for (meta_path, media_path) in pairs {
            let Some(meta_file) = meta_path.file_name().and_then(|n| n.to_str()) else {
                continue;
            };
            let Some(media_file) = media_path.file_name().and_then(|n| n.to_str()) else {
                continue;
            };
            if !meta_path.symlink_metadata().is_ok_and(|m| m.is_file())
                || !media_path.symlink_metadata().is_ok_and(|m| m.is_file())
            {
                log::warn("Skipping missing or non-regular sort pair");
                continue;
            }
            let is_video_pair = VIDEO_EXTENSIONS.iter().any(|ext| media_file.ends_with(ext));

            let target_dir = if meta_file.ends_with("_no_meta.txt") {
                if is_video_pair {
                    let videos_dir = base_dir.join("videos");
                    let _ = std::fs::create_dir_all(&videos_dir);
                    videos_dir
                } else {
                    no_meta_dir.clone()
                }
            } else {
                let model_name = match std::fs::read_to_string(&meta_path) {
                    Ok(content) => util::MODEL_LINE_RE
                        .captures(&content)
                        .and_then(|c| c.get(1))
                        .map(|m| m.as_str().trim().to_string()),
                    Err(e) => {
                        log::warn(format!(
                            "Failed to read metadata file {}: {e}",
                            meta_path.display()
                        ));
                        None
                    }
                };
                match model_name {
                    Some(name) if !name.is_empty() && name != "unknown" => {
                        let model_subdir = util::clean_path_component(&name, 60);
                        let dir = base_dir.join(model_subdir);
                        let _ = std::fs::create_dir_all(&dir);
                        dir
                    }
                    _ => {
                        if is_video_pair {
                            let videos_dir = base_dir.join("videos");
                            let _ = std::fs::create_dir_all(&videos_dir);
                            videos_dir
                        } else {
                            invalid_meta_dir.clone()
                        }
                    }
                }
            };

            let target_meta = target_dir.join(meta_file);
            log::debug(format!(
                "Attempting move: {} -> {}",
                meta_path.display(),
                target_meta.display()
            ));
            let target_media = target_dir.join(media_file);
            if target_dir.parent() != Some(base_dir)
                || !target_dir.symlink_metadata().is_ok_and(|m| m.is_dir())
                || target_media.symlink_metadata().is_ok()
                || !safe_move(&meta_path, &target_meta)
            {
                log::warn("Skipping conflicting or unsafe sort destination");
                continue;
            }
            if safe_move(&media_path, &target_media) {
                self.db.moved_media(base_dir, &media_path, &target_media);
            } else {
                safe_move(&target_meta, &meta_path);
                log::warn(format!("Could not sort media {media_file}"));
            }
        }

        log::info(format!("Finished sort process in: {}", base_dir.display()));
    }

    /// Write per-tag CSV summaries from the tracking database.
    pub(crate) fn write_tag_summaries(&self, option_folder: &Path) {
        log::info("Generating tag summary CSV files...");
        let tags: Vec<String> = self
            .tag_model_mapping
            .lock()
            .unwrap()
            .keys()
            .cloned()
            .collect();
        if tags.is_empty() {
            log::info("No tags processed, skipping CSV.");
            return;
        }
        let date = chrono::Local::now().format("%Y%m%d").to_string();
        for tag in tags {
            let sanitized_tag = util::clean_path_component(&tag, self.cfg.max_path_length);
            let tag_dir = option_folder.join(&sanitized_tag);
            let rows = match self.db.tag_summary_rows(&tag) {
                Ok(rows) => rows,
                Err(e) => {
                    self.report_error(&tag, e);
                    continue;
                }
            };
            if let Err(e) = std::fs::create_dir_all(&tag_dir) {
                self.report_error(&tag, e);
                continue;
            }
            let mut processed: BTreeMap<String, (String, String, BTreeSet<String>)> =
                BTreeMap::new();
            for (path, url, checkpoint, other_tag) in rows {
                let entry = processed.entry(path).or_insert_with(|| {
                    (
                        checkpoint.unwrap_or_else(|| "Unknown".to_string()),
                        url.unwrap_or_else(|| "N/A".to_string()),
                        BTreeSet::new(),
                    )
                });
                if let Some(t) = other_tag
                    && !t.is_empty()
                {
                    entry.2.insert(t);
                }
            }
            let mut csv_lines: Vec<String> = Vec::new();
            for (img_path, (checkpoint, url, others)) in &processed {
                let rel_path = relative_to(Path::new(img_path), &tag_dir);
                if others.is_empty() {
                    let row = [
                        tag.clone(),
                        String::new(),
                        checkpoint.clone(),
                        rel_path,
                        url.clone(),
                    ];
                    csv_lines.push(
                        row.iter()
                            .map(|f| csv_escape(f))
                            .collect::<Vec<_>>()
                            .join(","),
                    );
                } else {
                    for other in others {
                        let row = [
                            tag.clone(),
                            other.clone(),
                            checkpoint.clone(),
                            rel_path.clone(),
                            url.clone(),
                        ];
                        csv_lines.push(
                            row.iter()
                                .map(|f| csv_escape(f))
                                .collect::<Vec<_>>()
                                .join(","),
                        );
                    }
                }
            }
            if csv_lines.is_empty() {
                log::info(format!("No images found for tag '{tag}' summary."));
                continue;
            }
            let mut content = String::from(
                "Current Tag,Previously Downloaded Tag,Checkpoint Name,Relative Image Path,Download URL\n",
            );
            for line in csv_lines {
                content.push_str(&line);
                content.push('\n');
            }
            let stem = format!("summary_{sanitized_tag}_{date}");
            match super::publication::report(&tag_dir, &stem, &content) {
                Ok(path) => log::info(format!("Wrote summary CSV: {}", path.display())),
                Err(e) => self.report_error(&tag, e),
            }
        }
    }

    fn report_error(&self, tag: &str, error: impl std::fmt::Display) {
        self.report_errors
            .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        log::error(format!("Failed to write CSV for '{tag}': {error}"));
    }
}
