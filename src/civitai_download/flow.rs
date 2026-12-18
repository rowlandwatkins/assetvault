//! Pagination flow, per-item processing and deep-scan passes.

use crate::civitai_download::cli::Mode;
use crate::civitai_download::downloader::{Downloader, ModeInfo};
use crate::civitai_download::http::DownloadOutcome;
use crate::civitai_download::log;
use crate::civitai_download::util;
use futures::future::join_all;
use futures::Future;
use serde_json::Value;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::pin::Pin;
use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::time::Duration;

fn bang_line(ch: char) -> String {
    ch.to_string().repeat(60)
}

impl Downloader {
    #[allow(clippy::too_many_arguments)]
    pub(crate) async fn run_paginated_download(
        self: &Arc<Self>,
        initial_url: String,
        target_dir: PathBuf,
        mode_specific_info: Option<ModeInfo>,
        parent_result_key: Option<String>,
        model_id: Option<i64>,
        deep_scan_pass: Option<String>,
        continuation_pass: Option<String>,
    ) -> u64 {
        let parent_key = parent_result_key.as_deref();
        let has_entry = self
            .with_result_entry(parent_key, model_id, |_| ())
            .is_some();
        if !has_entry {
            log::error(format!(
                "Result entry missing for {parent_result_key:?}/{model_id:?}"
            ));
            return 0;
        }

        let pass_label = deep_scan_pass.clone().or(continuation_pass.clone());
        let is_continuation_pass = pass_label.is_some();
        let identifier_display = match model_id {
            Some(mid) => format!(
                "{} -> model_{mid}",
                parent_result_key.as_deref().unwrap_or("")
            ),
            None => parent_result_key.clone().unwrap_or_default(),
        };

        if let Some(pass) = &deep_scan_pass {
            println!(
                "\n{}\nDeep scan pass [{pass}]: {identifier_display}\n{}",
                "-".repeat(60),
                "-".repeat(60)
            );
        } else if let Some(pass) = &continuation_pass {
            println!(
                "\n{}\nPass [{pass}]: {identifier_display}\n{}",
                "-".repeat(60),
                "-".repeat(60)
            );
        } else {
            println!(
                "\n{}\nStarting: {identifier_display}\n{}",
                "=".repeat(60),
                "=".repeat(60)
            );
        }

        if !is_continuation_pass && self.cfg.allow_redownload {
            if let Some(key) = &parent_result_key {
                if let Some((target_type, target_value)) = key.split_once(':') {
                    let cleared = self.db.clear_target_history(target_type, target_value);
                    if cleared > 0 {
                        println!(
                            "Cleared {cleared} previous downloads for {target_type}: {target_value}"
                        );
                        log::info(format!(
                            "Cleared {cleared} tracked images before re-downloading {key}"
                        ));
                    }
                }
            }
        }

        let mut identifier_status = "Pending".to_string();
        let mut identifier_reason: Option<String> = None;
        let mut identifier_api_items: u64 = 0;
        let mut page_count: u64 = 0;
        let mut current_url: Option<String> = Some(initial_url);

        while let Some(url) = current_url.clone() {
            page_count += 1;
            let dir_name = target_dir
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_default();
            if let Some(limit) = self.cfg.max_pages {
                if page_count > limit {
                    log::info(format!(
                        "Reached max pages limit ({limit}). Stopping pagination for {dir_name}."
                    ));
                    println!(
                        "\nReached max pages limit of {limit}. Stopping pagination for {dir_name}."
                    );
                    identifier_status = "Completed (Page Limit Reached)".to_string();
                    break;
                }
            }
            if self.is_cancelled() {
                log::info(format!(
                    "Cancellation requested for {identifier_display}. Stopping pagination."
                ));
                identifier_status = "Cancelled".to_string();
                break;
            }
            let pass_suffix = match &pass_label {
                Some(pass) => format!(" [{pass}]"),
                None => String::new(),
            };
            log::info(format!(
                "Requesting API page {page_count} for {dir_name}{pass_suffix}"
            ));
            let page_data = self.fetch_api_page(&url).await;

            // Detect known "not found" payloads returned by the API.
            if page_count == 1 {
                if let Some(data) = &page_data {
                    let error_msg = data
                        .get("error")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .to_lowercase();
                    let message_msg = data
                        .get("message")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .to_lowercase();
                    let reason = if error_msg.contains("user not found") {
                        Some("User not found (API Error)")
                    } else if error_msg.contains("model not found")
                        || message_msg.contains("model not found")
                    {
                        Some("Model not found (API Error)")
                    } else if error_msg.contains("version not found")
                        || message_msg.contains("version not found")
                    {
                        Some("Model Version not found (API Error)")
                    } else {
                        None
                    };
                    if let Some(reason) = reason {
                        log::warn(format!(
                            "Identifier not found for {}: {reason}",
                            parent_result_key.as_deref().unwrap_or("")
                        ));
                        if !is_continuation_pass {
                            self.set_entry_status(parent_key, model_id, "Failed (Not Found)");
                            self.set_entry_reason(parent_key, model_id, reason);
                            println!(
                                "Error for '{}': {reason}. Please check the identifier.",
                                parent_result_key.as_deref().unwrap_or("")
                            );
                        } else {
                            log::info(format!(
                                "Continuation pass [{}]: Not found",
                                pass_label.as_deref().unwrap_or("")
                            ));
                        }
                        return 0;
                    }
                }
            }

            if let Some(data) = page_data {
                let items: &[Value] = data
                    .get("items")
                    .and_then(Value::as_array)
                    .map(|v| v.as_slice())
                    .unwrap_or(&[]);
                let item_count = items.len() as u64;
                identifier_api_items += item_count;
                log::info(format!(
                    "Processing {item_count} items from page {page_count}"
                ));

                if !items.is_empty() {
                    if identifier_status == "Pending" {
                        identifier_status = "Processing".to_string();
                        self.set_entry_status(parent_key, model_id, "Processing");
                    }
                    self.process_api_items(
                        items,
                        &target_dir,
                        mode_specific_info.as_ref(),
                        parent_key,
                        model_id,
                    )
                    .await;
                    self.emit_progress();

                    let (current_downloads, current_skipped) = self
                        .with_result_entry(parent_key, model_id, |e| {
                            (e.success_count, e.skipped_count)
                        })
                        .unwrap_or((0, 0));
                    let display_pass_label = match &pass_label {
                        Some(p) => format!(" [{p}]"),
                        None => String::new(),
                    };
                    println!(
                        "[{identifier_display}{display_pass_label}] Page {page_count}: Downloaded {current_downloads} | Skipped {current_skipped} | API items processed: {identifier_api_items}"
                    );

                    if let Some(limit) = self.cfg.max_images {
                        if self.images_downloaded.load(Ordering::Relaxed) >= limit {
                            log::info(format!(
                                "Global image limit ({limit}) reached. Stopping pagination."
                            ));
                            println!("\nReached image limit of {limit}. Stopping download.");
                            identifier_status = "Completed (Limit Reached)".to_string();
                            break;
                        }
                    }
                } else if page_count == 1 {
                    identifier_status = "Completed (No Items Found)".to_string();
                    log::warn(format!(
                        "No items found for {dir_name} (User/Model/Version may have no images)."
                    ));
                    if deep_scan_pass.is_none() {
                        println!(
                            "Info for '{}': Identifier found, but no images associated with it.",
                            parent_result_key.as_deref().unwrap_or("")
                        );
                    }
                }

                let next = data
                    .get("metadata")
                    .and_then(|m| m.get("nextPage"))
                    .and_then(Value::as_str);
                current_url = util::validate_next_page(next);
                if current_url.is_none() {
                    if identifier_status != "Failed (Not Found)" {
                        if identifier_status == "Processing" {
                            identifier_status = "Completed".to_string();
                        } else if identifier_status == "Pending" {
                            identifier_status = "Completed (No Items Found)".to_string();
                        }
                    }
                    log::debug(format!("No next page found for {dir_name}."));
                    break;
                }
                tokio::time::sleep(Duration::from_secs(1)).await;
            } else {
                let mut fetch_fail_reason =
                    format!("Failed to fetch API page {page_count}");
                if self.failed_urls.lock().unwrap().contains(&url) {
                    fetch_fail_reason.push_str(" (check logs for specific URL error)");
                }
                if page_count == 1 {
                    identifier_status = "Failed".to_string();
                    identifier_reason = Some(fetch_fail_reason.clone());
                } else {
                    identifier_status = "Completed (Fetch Error on Subsequent Page)".to_string();
                    identifier_reason = Some(fetch_fail_reason.clone());
                }
                log::warn(format!(
                    "Stopping pagination for {dir_name}: {fetch_fail_reason}."
                ));
                break;
            }
        }

        if is_continuation_pass {
            self.with_result_entry(parent_key, model_id, |e| {
                e.api_items += identifier_api_items;
            });
            if let (Some(_mid), Some(key)) = (model_id, &parent_result_key) {
                let mut map = self.run_results.lock().unwrap();
                if let Some(parent) = map.get_mut(key) {
                    parent.api_items += identifier_api_items;
                }
            }
        } else if identifier_status != "Failed (Not Found)" {
            self.set_entry_status(parent_key, model_id, &identifier_status);
            if let Some(reason) = &identifier_reason {
                self.with_result_entry(parent_key, model_id, |e| {
                    if e.reason.is_none() {
                        e.reason = Some(reason.clone());
                    }
                });
            }
            self.with_result_entry(parent_key, model_id, |e| {
                e.api_items = identifier_api_items;
            });
            if let (Some(_mid), Some(key)) = (model_id, &parent_result_key) {
                let mut map = self.run_results.lock().unwrap();
                if let Some(parent) = map.get_mut(key) {
                    parent.api_items += identifier_api_items;
                }
            }
        }

        if !is_continuation_pass
            && !self.cfg.no_sort
            && identifier_status.starts_with("Completed")
        {
            log::info(format!("Running sorting for: {}", target_dir.display()));
            self.sort_images_by_model_name(&target_dir);
        }

        let (total_downloads, total_skipped, total_api_items) = self
            .with_result_entry(parent_key, model_id, |e| {
                (e.success_count, e.skipped_count, e.api_items)
            })
            .unwrap_or((0, 0, 0));
        if let Some(pass) = &deep_scan_pass {
            println!(
                "{}\nDeep scan pass [{pass}] done: +{identifier_api_items} API items | Total: {total_downloads} downloaded, {total_skipped} skipped\n{}",
                "-".repeat(60),
                "-".repeat(60)
            );
        } else if let Some(pass) = &continuation_pass {
            println!(
                "{}\nPass [{pass}] done: +{identifier_api_items} API items | Total: {total_downloads} downloaded, {total_skipped} skipped\n{}",
                "-".repeat(60),
                "-".repeat(60)
            );
        } else {
            println!(
                "\n{}\nCompleted: {identifier_display}\nStatus: {identifier_status}\nDownloaded: {total_downloads} | Skipped: {total_skipped} | API items: {total_api_items}\n{}\n",
                "=".repeat(60),
                "=".repeat(60)
            );
        }
        identifier_api_items
    }

    pub(crate) async fn process_api_items(
        self: &Arc<Self>,
        items: &[Value],
        target_dir: &Path,
        mode_specific_info: Option<&ModeInfo>,
        parent_result_key: Option<&str>,
        model_id: Option<i64>,
    ) {
        let mut tasks: Vec<Pin<Box<dyn Future<Output = ()> + '_>>> = Vec::new();
        let mut scheduled_per_model: HashMap<i64, u64> = HashMap::new();
        let tag_to_check = mode_specific_info.and_then(|m| m.tag_to_check.as_deref());
        let disable_prompt_check = mode_specific_info
            .map(|m| m.disable_prompt_check)
            .unwrap_or(false);
        let current_tag = mode_specific_info.and_then(|m| m.current_tag.as_deref());

        for item in items {
            if self.is_cancelled() {
                break;
            }
            if self.cfg.deep_scan {
                if let Some(username) = parent_result_key.and_then(|k| k.strip_prefix("username:"))
                {
                    let mvids = util::json_i64_vec(item.get("modelVersionIds"));
                    if !mvids.is_empty() {
                        let mut discovered = self.discovered_mvids.lock().unwrap();
                        let set = discovered.entry(username.to_string()).or_default();
                        for mvid in mvids {
                            set.insert(mvid);
                        }
                    }
                }
            }

            if let Some(limit) = self.cfg.max_images {
                if self.images_downloaded.load(Ordering::Relaxed) + tasks.len() as u64 >= limit {
                    log::info(format!(
                        "Reached maximum image limit ({limit}). Stopping download."
                    ));
                    break;
                }
            }

            let Some(image_id) = item.get("id").and_then(util::value_to_id_string) else {
                continue;
            };
            let mut should_skip = false;
            let mut skip_reason: Option<String> = None;
            let item_type = item.get("type").and_then(Value::as_str).unwrap_or("");

            if self.cfg.skip_videos && item_type == "video" {
                should_skip = true;
                skip_reason = Some("Video skipped (--no_videos)".to_string());
            }
            if !should_skip && self.cfg.videos_only && item_type != "video" {
                should_skip = true;
                skip_reason = Some("Image skipped (--videos_only)".to_string());
            }
            if !should_skip
                && !self.cfg.allow_redownload
                && self
                    .db
                    .is_downloaded(&image_id, self.cfg.quality.as_str(), parent_result_key)
            {
                should_skip = true;
                skip_reason = Some("Already tracked".to_string());
            }
            if !should_skip {
                if let (Some(limit), Mode::Tag) = (self.cfg.max_per_model, self.cfg.mode) {
                    let ids: Vec<i64> = match model_id {
                        Some(mid) => vec![mid],
                        None => util::json_i64_vec(item.get("modelVersionIds")),
                    };
                    let counts = self.per_model_counts.lock().unwrap();
                    for mv in ids {
                        let current = *counts.get(&mv).unwrap_or(&0)
                            + *scheduled_per_model.get(&mv).unwrap_or(&0);
                        if current >= limit {
                            should_skip = true;
                            skip_reason =
                                Some(format!("Per-model limit reached (model {mv})"));
                            break;
                        }
                    }
                }
            }
            if !should_skip {
                if let Some(tag) = tag_to_check {
                    if !disable_prompt_check {
                        let meta = util::extract_image_meta(item);
                        let prompt = meta
                            .get("prompt")
                            .and_then(Value::as_str)
                            .unwrap_or("")
                            .to_lowercase();
                        let words: Vec<String> = tag
                            .to_lowercase()
                            .split('_')
                            .filter(|w| !w.is_empty())
                            .map(|w| w.to_string())
                            .collect();
                        if !words.iter().all(|w| prompt.contains(w.as_str())) {
                            should_skip = true;
                            skip_reason = Some(format!("Prompt check failed: {tag}"));
                        }
                    }
                }
            }
            if should_skip {
                if let Some(reason) = &skip_reason {
                    self.with_result_entry(parent_result_key, model_id, |e| {
                        e.skipped_count += 1;
                    });
                    let mut reasons = self.skipped_reasons.lock().unwrap();
                    *reasons.entry(reason.clone()).or_insert(0) += 1;
                }
                continue;
            }

            tasks.push(Box::pin(self.handle_single_download(
                item,
                target_dir,
                current_tag,
                parent_result_key,
                model_id,
            )));

            if let (Some(_), Mode::Tag) = (self.cfg.max_per_model, self.cfg.mode) {
                let ids: Vec<i64> = match model_id {
                    Some(mid) => vec![mid],
                    None => util::json_i64_vec(item.get("modelVersionIds")),
                };
                for id in ids {
                    *scheduled_per_model.entry(id).or_insert(0) += 1;
                }
            }
        }
        let _ = join_all(tasks).await;
    }

    async fn handle_single_download(
        self: &Arc<Self>,
        item: &Value,
        target_dir: &Path,
        current_tag: Option<&str>,
        parent_result_key: Option<&str>,
        model_id: Option<i64>,
    ) {
        if self.is_cancelled() {
            return;
        }
        let Some(image_id) = item.get("id").and_then(util::value_to_id_string) else {
            return;
        };
        let base_path_no_ext = target_dir.join(util::clean_path_component(
            &image_id,
            self.cfg.max_path_length,
        ));
        match self.download_image(item, target_dir).await {
            DownloadOutcome::Success(final_path) => {
                let meta = util::extract_image_meta(item);
                let username = item.get("username").and_then(Value::as_str);
                let mut model_name_for_meta: Option<String> = None;
                let mut checkpoint_name: Option<String> = meta
                    .get("Model")
                    .and_then(Value::as_str)
                    .map(|s| s.trim().to_string())
                    .filter(|s| !s.is_empty());
                if let Some(cp) = &checkpoint_name {
                    let lower = cp.to_lowercase();
                    if lower.starts_with("urn") && (lower.contains("civitai") || lower.contains('@'))
                    {
                        log::debug(format!(
                            "Model field contains URN format ({}...), extracting from civitaiResources instead",
                            cp.chars().take(50).collect::<String>()
                        ));
                        checkpoint_name = None;
                    }
                }
                if checkpoint_name.is_none() && !meta.is_empty() {
                    if let Some(Value::Array(resources)) = meta.get("civitaiResources") {
                        for resource in resources {
                            if resource.get("type").and_then(Value::as_str) == Some("checkpoint") {
                                if let Some(name) =
                                    resource.get("modelVersionName").and_then(Value::as_str)
                                {
                                    model_name_for_meta = Some(name.to_string());
                                    checkpoint_name = Some(name.to_string());
                                    break;
                                }
                            }
                        }
                    }
                    if model_name_for_meta.is_none() {
                        if let Some(base_model) = item.get("baseModel").and_then(Value::as_str) {
                            model_name_for_meta = Some(base_model.to_string());
                            checkpoint_name = Some(base_model.to_string());
                        }
                    }
                }

                self.with_result_entry(parent_result_key, model_id, |e| {
                    e.success_count += 1;
                });
                self.images_downloaded.fetch_add(1, Ordering::Relaxed);
                if self.cfg.mode == Mode::Tag {
                    let ids: Vec<i64> = match model_id {
                        Some(mid) => vec![mid],
                        None => util::json_i64_vec(item.get("modelVersionIds")),
                    };
                    let mut counts = self.per_model_counts.lock().unwrap();
                    for id in ids {
                        *counts.entry(id).or_insert(0) += 1;
                    }
                }

                let tags: Vec<String> = current_tag
                    .map(|t| vec![t.to_string()])
                    .unwrap_or_default();
                let url = item.get("url").and_then(Value::as_str);
                let path_str = final_path.to_string_lossy().to_string();
                self.db.mark_downloaded(
                    &image_id,
                    &path_str,
                    self.cfg.quality.as_str(),
                    &tags,
                    url,
                    checkpoint_name.as_deref(),
                    parent_result_key,
                );
                self.write_meta_data(
                    &meta,
                    &base_path_no_ext,
                    &image_id,
                    username,
                    model_name_for_meta.as_deref(),
                );
                let empty_meta = meta.is_empty()
                    || meta
                        .values()
                        .all(|v| util::meta_value_to_text(v).trim().is_empty());
                if empty_meta {
                    self.with_result_entry(parent_result_key, model_id, |e| {
                        e.no_meta_count += 1;
                    });
                }
                self.emit_progress();
            }
            DownloadOutcome::Failed(reason) => {
                if reason != "Cancelled" {
                    log::warn(format!("Download failed for {image_id}: {reason}"));
                    self.record_skip(parent_result_key, model_id, &reason);
                }
                self.emit_progress();
            }
        }
    }

    pub(crate) async fn run_model_id_download(
        self: &Arc<Self>,
        model_id: &str,
        target_dir: PathBuf,
        parent_result_key: String,
    ) -> u64 {
        let has_entry = self
            .with_result_entry(Some(&parent_result_key), None, |_| ())
            .is_some();
        if !has_entry {
            return 0;
        }
        println!(
            "\n{}\nStarting: {parent_result_key}\n{}",
            "=".repeat(60),
            "=".repeat(60)
        );
        if self.cfg.allow_redownload {
            if let Some((target_type, target_value)) = parent_result_key.split_once(':') {
                let cleared = self.db.clear_target_history(target_type, target_value);
                if cleared > 0 {
                    println!(
                        "Cleared {cleared} previous downloads for {target_type}: {target_value}"
                    );
                    log::info(format!(
                        "Cleared {cleared} tracked images before re-downloading {parent_result_key}"
                    ));
                }
            }
        }

        let versions = self.get_model_versions(model_id).await;
        if versions.is_empty() {
            self.set_entry_status(
                Some(&parent_result_key),
                None,
                "Failed (No Model Versions Found)",
            );
            self.set_entry_reason(
                Some(&parent_result_key),
                None,
                "Could not resolve modelId to modelVersionIds",
            );
            println!("Error for '{parent_result_key}': Could not resolve model versions.");
            return 0;
        }
        log::info(format!(
            "Resolved model {model_id} to {} model versions.",
            versions.len()
        ));

        let mut total_api_items = 0u64;
        for (vid, vname) in versions {
            if self.is_cancelled() {
                break;
            }
            if let Some(limit) = self.cfg.max_images {
                if self.images_downloaded.load(Ordering::Relaxed) >= limit {
                    break;
                }
            }
            let url = util::image_api_url(&[
                ("modelVersionId", vid.to_string()),
                ("nsfw", "X".to_string()),
            ]);
            total_api_items += self
                .run_paginated_download(
                    url,
                    target_dir.clone(),
                    None,
                    Some(parent_result_key.clone()),
                    None,
                    None,
                    Some(format!("modelVersion:{vid} ({vname})")),
                )
                .await;
        }

        let status = self
            .entry_status(Some(&parent_result_key), None)
            .unwrap_or_default();
        if self.is_cancelled() {
            self.set_entry_status(Some(&parent_result_key), None, "Cancelled");
        } else if status != "Failed (No Model Versions Found)" && status != "Failed (Not Found)" {
            let max_reached = self
                .cfg
                .max_images
                .map(|limit| self.images_downloaded.load(Ordering::Relaxed) >= limit)
                .unwrap_or(false);
            let final_status = if max_reached {
                "Completed (Limit Reached)"
            } else if self
                .with_result_entry(Some(&parent_result_key), None, |e| e.api_items)
                .unwrap_or(0)
                == 0
            {
                "Completed (No Items Found)"
            } else {
                "Completed"
            };
            self.set_entry_status(Some(&parent_result_key), None, final_status);
        }

        let final_status = self
            .entry_status(Some(&parent_result_key), None)
            .unwrap_or_default();
        if !self.cfg.no_sort && final_status.starts_with("Completed") {
            log::info(format!("Running sorting for: {}", target_dir.display()));
            self.sort_images_by_model_name(&target_dir);
        }
        let (downloaded, skipped, api_items) = self
            .with_result_entry(Some(&parent_result_key), None, |e| {
                (e.success_count, e.skipped_count, e.api_items)
            })
            .unwrap_or((0, 0, 0));
        println!(
            "\n{}\nCompleted: {parent_result_key}\nStatus: {final_status}\nDownloaded: {downloaded} | Skipped: {skipped} | API items: {api_items}\n{}\n",
            "=".repeat(60),
            "=".repeat(60)
        );
        total_api_items
    }

    pub(crate) async fn run_deep_scan(
        self: &Arc<Self>,
        username: &str,
        target_dir: &Path,
        mode_info: Option<&ModeInfo>,
        parent_result_key: &str,
        initial_api_items: u64,
    ) {
        let downloads_before = self
            .with_result_entry(Some(parent_result_key), None, |e| e.success_count)
            .unwrap_or(0);
        let discovered_count = self
            .discovered_mvids
            .lock()
            .unwrap()
            .get(username)
            .map(|s| s.len())
            .unwrap_or(0);
        println!("\n{}", bang_line('#'));
        println!("DEEP SCAN: {username}");
        println!(
            "Initial pass returned {initial_api_items} API items (cap threshold: 49000)"
        );
        println!("Discovered {discovered_count} unique model versions so far");
        println!("{}", bang_line('#'));

        let mut pass_stats: Vec<(String, u64)> = Vec::new();

        if self.is_cancelled() {
            self.set_entry_status(Some(parent_result_key), None, "Cancelled");
            return;
        }
        let before = self
            .with_result_entry(Some(parent_result_key), None, |e| e.success_count)
            .unwrap_or(0);
        let url = util::image_api_url(&[
            ("username", username.to_string()),
            ("nsfw", "X".to_string()),
            ("sort", "Oldest".to_string()),
        ]);
        log::info(format!(
            "Deep scan: Starting sort=Oldest (NSFW) pass for {username}"
        ));
        let oldest_items = self
            .run_paginated_download(
                url,
                target_dir.to_path_buf(),
                mode_info.cloned(),
                Some(parent_result_key.to_string()),
                None,
                Some("sort=Oldest (NSFW)".to_string()),
                None,
            )
            .await;
        let after = self
            .with_result_entry(Some(parent_result_key), None, |e| e.success_count)
            .unwrap_or(0);
        let new_from_oldest = after.saturating_sub(before);
        pass_stats.push(("sort=Oldest (NSFW)".to_string(), new_from_oldest));
        log::info(format!(
            "Deep scan sort=Oldest (NSFW): {oldest_items} API items, {new_from_oldest} new downloads"
        ));

        let before = after;
        let url = util::image_api_url(&[
            ("username", username.to_string()),
            ("sort", "Newest".to_string()),
        ]);
        log::info(format!(
            "Deep scan: Starting sort=Newest (SFW) pass for {username}"
        ));
        let sfw_newest_items = self
            .run_paginated_download(
                url,
                target_dir.to_path_buf(),
                mode_info.cloned(),
                Some(parent_result_key.to_string()),
                None,
                Some("sort=Newest (SFW)".to_string()),
                None,
            )
            .await;
        let after = self
            .with_result_entry(Some(parent_result_key), None, |e| e.success_count)
            .unwrap_or(0);
        let new_from_sfw_newest = after.saturating_sub(before);
        pass_stats.push(("sort=Newest (SFW)".to_string(), new_from_sfw_newest));
        log::info(format!(
            "Deep scan sort=Newest (SFW): {sfw_newest_items} API items, {new_from_sfw_newest} new downloads"
        ));

        let before = after;
        let url = util::image_api_url(&[
            ("username", username.to_string()),
            ("sort", "Oldest".to_string()),
        ]);
        log::info(format!(
            "Deep scan: Starting sort=Oldest (SFW) pass for {username}"
        ));
        let sfw_oldest_items = self
            .run_paginated_download(
                url,
                target_dir.to_path_buf(),
                mode_info.cloned(),
                Some(parent_result_key.to_string()),
                None,
                Some("sort=Oldest (SFW)".to_string()),
                None,
            )
            .await;
        let after = self
            .with_result_entry(Some(parent_result_key), None, |e| e.success_count)
            .unwrap_or(0);
        let new_from_sfw_oldest = after.saturating_sub(before);
        pass_stats.push(("sort=Oldest (SFW)".to_string(), new_from_sfw_oldest));
        log::info(format!(
            "Deep scan sort=Oldest (SFW): {sfw_oldest_items} API items, {new_from_sfw_oldest} new downloads"
        ));

        let discovered_mvids: Vec<i64> = self
            .discovered_mvids
            .lock()
            .unwrap()
            .get(username)
            .map(|set| set.iter().copied().collect())
            .unwrap_or_default();
        if !discovered_mvids.is_empty() {
            println!(
                "\nDeep scan: Querying {} unique model versions for {username}...",
                discovered_mvids.len()
            );
            log::info(format!(
                "Deep scan: Starting modelVersionId fill for {username} ({} versions)",
                discovered_mvids.len()
            ));
            let mut mvid_new_total = 0u64;
            let mut consecutive_zero_new = 0usize;
            const EARLY_STOP_THRESHOLD: usize = 50;
            for (idx, mvid) in discovered_mvids.iter().enumerate() {
                if self.is_cancelled() {
                    break;
                }
                let i = idx + 1;
                let before = self
                    .with_result_entry(Some(parent_result_key), None, |e| e.success_count)
                    .unwrap_or(0);
                let url = util::image_api_url(&[
                    ("username", username.to_string()),
                    ("modelVersionId", mvid.to_string()),
                    ("sort", "Newest".to_string()),
                ]);
                let _mv_items = self
                    .run_paginated_download(
                        url,
                        target_dir.to_path_buf(),
                        mode_info.cloned(),
                        Some(parent_result_key.to_string()),
                        None,
                        Some(format!(
                            "mvid:{mvid} ({i}/{})",
                            discovered_mvids.len()
                        )),
                        None,
                    )
                    .await;
                let after = self
                    .with_result_entry(Some(parent_result_key), None, |e| e.success_count)
                    .unwrap_or(0);
                let new_from_mv = after.saturating_sub(before);
                mvid_new_total += new_from_mv;
                if new_from_mv > 0 {
                    log::info(format!(
                        "Deep scan mvid:{mvid}: {new_from_mv} new downloads"
                    ));
                    consecutive_zero_new = 0;
                } else {
                    consecutive_zero_new += 1;
                }
                if consecutive_zero_new >= EARLY_STOP_THRESHOLD && i > EARLY_STOP_THRESHOLD {
                    let remaining = discovered_mvids.len() - i;
                    println!(
                        "\nDeep scan: No new images in last {EARLY_STOP_THRESHOLD} model version queries. Skipping remaining {remaining} versions."
                    );
                    log::info(format!(
                        "Deep scan: Early termination after {i} mvid queries ({consecutive_zero_new} consecutive zero-new). Skipping {remaining} remaining."
                    ));
                    break;
                }
            }
            pass_stats.push(("modelVersionId_fill".to_string(), mvid_new_total));
            log::info(format!(
                "Deep scan modelVersionId fill complete: {mvid_new_total} new downloads total"
            ));
        }

        {
            let mut stats = self.deep_scan_stats.lock().unwrap();
            stats.insert(username.to_string(), pass_stats.clone());
        }

        if !self.cfg.no_sort {
            log::info(format!(
                "Running sorting after deep scan for: {}",
                target_dir.display()
            ));
            self.sort_images_by_model_name(target_dir);
        }

        let total_downloaded = self
            .with_result_entry(Some(parent_result_key), None, |e| e.success_count)
            .unwrap_or(0);
        let total_api = self
            .with_result_entry(Some(parent_result_key), None, |e| e.api_items)
            .unwrap_or(0);
        let total_new = total_downloaded.saturating_sub(downloads_before);
        println!("\n{}", bang_line('#'));
        println!("DEEP SCAN COMPLETE: {username}");
        println!("New images from deep scan: {total_new}");
        for (pass_name, count) in &pass_stats {
            println!("  {pass_name}: {count} new downloads");
        }
        println!("Total downloaded (all passes): {total_downloaded}");
        println!("Total API items (all passes): {total_api}");
        println!("{}\n", bang_line('#'));
        if self.is_cancelled() {
            self.set_entry_status(Some(parent_result_key), None, "Cancelled");
        } else {
            self.set_entry_status(Some(parent_result_key), None, "Completed (Deep Scan)");
        }
    }
}
