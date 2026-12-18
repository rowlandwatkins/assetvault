//! Metadata sidecars, model-folder sorting and tag summary CSVs.

use crate::civitai_download::downloader::Downloader;
use crate::civitai_download::log;
use crate::civitai_download::util;
use serde_json::{Map, Value};
use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::path::{Path, PathBuf};
use std::time::Duration;

const MEDIA_EXTENSIONS: [&str; 5] = [".jpeg", ".png", ".webp", ".mp4", ".webm"];
const VIDEO_EXTENSIONS: [&str; 2] = [".mp4", ".webm"];

fn csv_escape(field: &str) -> String {
    if field.contains(',') || field.contains('"') || field.contains('\n') || field.contains('\r') {
        format!("\"{}\"", field.replace('"', "\"\""))
    } else {
        field.to_string()
    }
}

fn relative_to(path: &Path, base: &Path) -> String {
    if path.exists() && base.exists() {
        if let Ok(rel) = path.strip_prefix(base) {
            return rel.to_string_lossy().to_string();
        }
    }
    path.to_string_lossy().to_string()
}

/// Move a file with retries and verification, falling back to copy+delete.
fn safe_move(src: &Path, dst: &Path) -> bool {
    let src_basename = src
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_default();
    if let Some(parent) = dst.parent() {
        if !parent.as_os_str().is_empty() {
            if let Err(e) = std::fs::create_dir_all(parent) {
                log::error(format!(
                    "Failed to create destination directory '{}' for move: {e}",
                    parent.display()
                ));
                return false;
            }
        }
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
        match std::fs::rename(src, dst) {
            Ok(()) => {
                if dst.exists() && !src.exists() {
                    log::debug(format!(
                        "Move successful: '{src_basename}' -> {}",
                        dst.display()
                    ));
                    return true;
                }
                if dst.exists() && src.exists() {
                    // A copy-like move left the source behind; remove it.
                    if std::fs::remove_file(src).is_ok() && !src.exists() {
                        return true;
                    }
                    return false;
                }
                log::error(format!(
                    "Move completed for '{src_basename}' but destination '{}' is missing",
                    dst.display()
                ));
                return false;
            }
            Err(rename_err) => {
                if rename_err.kind() == std::io::ErrorKind::CrossesDevices {
                    match std::fs::copy(src, dst) {
                        Ok(_) => {
                            if std::fs::remove_file(src).is_ok() && dst.exists() && !src.exists() {
                                return true;
                            }
                            log::error(format!(
                                "Failed to clean up source '{}' after copy move",
                                src.display()
                            ));
                            return false;
                        }
                        Err(copy_err) => {
                            if attempt < max_retries {
                                log::debug(format!(
                                    "Move attempt {attempt}/{max_retries} failed for '{src_basename}' ({copy_err}), retrying..."
                                ));
                            } else {
                                log::error(format!(
                                    "Failed to move '{src_basename}' after {max_retries} attempts: {copy_err}"
                                ));
                                return false;
                            }
                        }
                    }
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

impl Downloader {
    /// Write the `_meta.txt` or `_no_meta.txt` sidecar next to a downloaded file.
    pub(crate) fn write_meta_data(
        &self,
        meta: &Map<String, Value>,
        base_output_path_no_ext: &Path,
        image_id: &str,
        username: Option<&str>,
        base_model: Option<&str>,
    ) -> Option<PathBuf> {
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
            if let Some(model) = base_model {
                if !meta.contains_key("Model") {
                    lines.push(format!("Model: {model}"));
                }
            }
            for (key, value) in meta {
                lines.push(format!("{key}: {}", util::meta_value_to_text(value)));
            }
            ("_meta.txt", lines)
        };

        let directory = base_output_path_no_ext.parent()?;
        let base_filename = base_output_path_no_ext.file_name()?.to_string_lossy();
        let meta_filename = format!("{base_filename}{suffix}");
        let directory_len = directory.to_string_lossy().chars().count();
        let max_fname_len = self
            .cfg
            .max_path_length
            .saturating_sub(directory_len)
            .saturating_sub(1);
        if max_fname_len < 10 {
            log::error(format!(
                "Error constructing metadata path for {base_filename}: base directory path too long"
            ));
            return None;
        }
        let cleaned_meta_filename = util::clean_path_component(&meta_filename, max_fname_len);
        let output_path_final = directory.join(cleaned_meta_filename);
        if let Err(e) = std::fs::create_dir_all(directory) {
            log::error(format!(
                "Error writing metadata to {}: {e}",
                output_path_final.display()
            ));
            return None;
        }
        match std::fs::write(&output_path_final, lines.join("\n")) {
            Ok(()) => {
                log::debug(format!("Wrote metadata: {}", output_path_final.display()));
                Some(output_path_final)
            }
            Err(e) => {
                log::error(format!(
                    "Error writing metadata to {}: {e}",
                    output_path_final.display()
                ));
                None
            }
        }
    }

    /// Sort downloaded media and sidecars into per-model subfolders.
    pub(crate) fn sort_images_by_model_name(&self, base_dir: &Path) {
        log::info(format!(
            "Starting sort process in: {}",
            base_dir.display()
        ));
        if !base_dir.is_dir() {
            log::warn(format!(
                "Sort directory does not exist: {}",
                base_dir.display()
            ));
            return;
        }
        let no_meta_dir = base_dir.join("no_metadata");
        let invalid_meta_dir = base_dir.join("invalid_metadata");

        let entries = match std::fs::read_dir(base_dir) {
            Ok(entries) => entries,
            Err(e) => {
                log::error(format!(
                    "Cannot list files in sort directory {}: {e}",
                    base_dir.display()
                ));
                return;
            }
        };
        let mut all_files: HashSet<String> = HashSet::new();
        for entry in entries.flatten() {
            if entry.path().is_file() {
                all_files.insert(entry.file_name().to_string_lossy().to_string());
            }
        }

        let mut meta_files: Vec<String> = all_files
            .iter()
            .filter(|f| f.ends_with("_meta.txt") || f.ends_with("_no_meta.txt"))
            .cloned()
            .collect();
        meta_files.sort();
        if meta_files.is_empty() {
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
            meta_files.len(),
            base_dir.display()
        ));

        let mut processed: HashSet<String> = HashSet::new();
        for meta_file in &meta_files {
            if processed.contains(meta_file) {
                log::debug(format!("Skipping already processed file: {meta_file}"));
                continue;
            }
            let base_name = if let Some(stripped) = meta_file.strip_suffix("_no_meta.txt") {
                stripped.to_string()
            } else if let Some(stripped) = meta_file.strip_suffix("_meta.txt") {
                stripped.to_string()
            } else {
                continue;
            };
            if base_name.is_empty() {
                log::warn(format!(
                    "Could not extract base name from meta file: {meta_file}. Skipping."
                ));
                continue;
            }
            let meta_path = base_dir.join(meta_file);
            let is_video_pair = VIDEO_EXTENSIONS
                .iter()
                .any(|ext| all_files.contains(&format!("{base_name}{ext}")));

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
            if safe_move(&meta_path, &target_meta) {
                processed.insert(meta_file.clone());
                for ext in MEDIA_EXTENSIONS {
                    let media_file = format!("{base_name}{ext}");
                    if all_files.contains(&media_file) && !processed.contains(&media_file) {
                        let media_path = base_dir.join(&media_file);
                        let target_media = target_dir.join(&media_file);
                        if safe_move(&media_path, &target_media) {
                            processed.insert(media_file);
                        } else {
                            log::warn(format!(
                                "Failed to move media file {media_file} for meta {meta_file}"
                            ));
                        }
                        break;
                    }
                }
            } else {
                log::warn(format!(
                    "Failed to move meta file {meta_file}, skipping associated media move."
                ));
            }
        }

        // Check for media files left without a sidecar.
        if let Ok(entries) = std::fs::read_dir(base_dir) {
            let mut remaining: Vec<String> = entries
                .flatten()
                .filter(|e| e.path().is_file())
                .map(|e| e.file_name().to_string_lossy().to_string())
                .filter(|f| !processed.contains(f))
                .filter(|f| !f.to_lowercase().ends_with(".csv"))
                .collect();
            remaining.sort();
            let mut orphans = Vec::new();
            for fname in remaining {
                let path = Path::new(&fname);
                let Some(ext) = path.extension().and_then(|e| e.to_str()) else {
                    continue;
                };
                let ext_with_dot = format!(".{}", ext.to_lowercase());
                if !MEDIA_EXTENSIONS.contains(&ext_with_dot.as_str()) {
                    continue;
                }
                let Some(stem) = path.file_stem().and_then(|s| s.to_str()) else {
                    continue;
                };
                if !stem.chars().all(|c| c.is_ascii_digit()) {
                    continue;
                }
                let mut locations: Vec<PathBuf> =
                    vec![base_dir.to_path_buf(), no_meta_dir.clone(), invalid_meta_dir.clone()];
                if let Ok(subdirs) = std::fs::read_dir(base_dir) {
                    for sub in subdirs.flatten() {
                        if sub.path().is_dir() {
                            let name = sub.file_name().to_string_lossy().to_string();
                            if name != "no_metadata" && name != "invalid_metadata" {
                                locations.push(sub.path());
                            }
                        }
                    }
                }
                let mut meta_exists = false;
                'outer: for suffix in ["_meta.txt", "_no_meta.txt"] {
                    let possible = format!("{stem}{suffix}");
                    for loc in &locations {
                        if loc.join(&possible).exists() {
                            meta_exists = true;
                            break 'outer;
                        }
                    }
                }
                if !meta_exists {
                    orphans.push(fname);
                }
            }
            if !orphans.is_empty() {
                log::warn(format!(
                    "Found potential orphaned media files in {}: {orphans:?}",
                    base_dir.display()
                ));
            }
        }
        log::info(format!(
            "Finished sort process in: {}",
            base_dir.display()
        ));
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
            if let Err(e) = std::fs::create_dir_all(&tag_dir) {
                log::error(format!(
                    "Failed to create CSV dir '{}': {e}",
                    tag_dir.display()
                ));
                continue;
            }
            let csv_path = tag_dir.join(format!("summary_{sanitized_tag}_{date}.csv"));
            let rows = self.db.tag_summary_rows(&tag);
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
                if let Some(t) = other_tag {
                    if !t.is_empty() {
                        entry.2.insert(t);
                    }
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
                    csv_lines.push(row.iter().map(|f| csv_escape(f)).collect::<Vec<_>>().join(","));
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
            match std::fs::write(&csv_path, content) {
                Ok(()) => log::info(format!("Wrote summary CSV: {}", csv_path.display())),
                Err(e) => log::error(format!("Failed to write CSV for '{tag}': {e}")),
            }
        }
    }
}
