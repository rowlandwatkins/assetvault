//! HTTP operations: API pagination, model lookups, tag search and downloads.

use crate::civitai_download::cli::Quality;
use crate::civitai_download::downloader::Downloader;
use crate::civitai_download::log;
use crate::civitai_download::util;
use futures::StreamExt;
use indicatif::{ProgressBar, ProgressStyle};
use serde_json::Value;
use std::collections::HashSet;
use std::io::IsTerminal;
use std::path::{Path, PathBuf};
use std::time::Duration;

pub enum DownloadOutcome {
    Success(PathBuf),
    Failed(String),
}

fn make_progress(total: u64, label: &str) -> ProgressBar {
    if !std::io::stderr().is_terminal() {
        return ProgressBar::hidden();
    }
    let pb = ProgressBar::new(total);
    if let Ok(style) = ProgressStyle::with_template(
        "{msg} [{bar:30}] {bytes}/{total_bytes} ({bytes_per_sec})",
    ) {
        pb.set_style(style.progress_chars("=>-"));
    }
    pb.set_message(label.to_string());
    pb
}

impl Downloader {
    /// Fetch one page of the image API with retries and error classification.
    pub(crate) async fn fetch_api_page(&self, url: &str) -> Option<Value> {
        if self.visited_api_urls.lock().unwrap().contains(url) {
            return None;
        }
        let attempts = 1 + self.cfg.api_retries;
        for attempt in 1..=attempts {
            let response = {
                let _permit = self.semaphore.acquire().await.ok()?;
                log::debug(format!("Fetching API page: {url}"));
                self.client.get(url).send().await
            };
            let response = match response {
                Ok(response) => response,
                Err(e) => {
                    if attempt < attempts {
                        self.wait_retry(
                            attempt,
                            None,
                            &format!("API fetch error for {url}: {e}"),
                        )
                        .await;
                        continue;
                    }
                    log::error(format!("API fetch failed after retries {url}: {e}"));
                    self.failed_urls.lock().unwrap().push(url.to_string());
                    return None;
                }
            };
            let status = response.status().as_u16();

            if (400..500).contains(&status) && !util::retryable_status(status) {
                self.visited_api_urls.lock().unwrap().insert(url.to_string());
                if status == 404 {
                    log::warn(format!("API request returned 404 Not Found for {url}"));
                    return None;
                }
                log::error(format!("API client error {status} for {url} (no retry)"));
                self.failed_urls.lock().unwrap().push(url.to_string());
                return None;
            }

            if status == 500 {
                if let Ok(data) = response.json::<Value>().await {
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
                    let kind = if error_msg.contains("user not found") {
                        Some("User not found")
                    } else if error_msg.contains("model not found")
                        || message_msg.contains("model not found")
                    {
                        Some("Model not found")
                    } else if error_msg.contains("version not found")
                        || message_msg.contains("version not found")
                    {
                        Some("Version not found")
                    } else {
                        None
                    };
                    if let Some(kind) = kind {
                        log::warn(format!("API reported '{kind}' for {url} (Status 500)"));
                        self.visited_api_urls.lock().unwrap().insert(url.to_string());
                        return Some(data);
                    }
                }
                if attempt < attempts {
                    self.wait_retry(
                        attempt,
                        None,
                        &format!("API returned 500 for {url}"),
                    )
                    .await;
                    continue;
                }
                log::error(format!("API fetch failed after retries {url}"));
                self.failed_urls.lock().unwrap().push(url.to_string());
                return None;
            }

            if status >= 400 {
                if util::retryable_status(status) {
                    let retry_after = if status == 429 {
                        util::parse_retry_after(
                            response
                                .headers()
                                .get("retry-after")
                                .and_then(|v| v.to_str().ok()),
                        )
                    } else {
                        None
                    };
                    if attempt < attempts {
                        self.wait_retry(
                            attempt,
                            retry_after,
                            &format!("API returned {status} for {url}"),
                        )
                        .await;
                        continue;
                    }
                    log::error(format!("HTTP error fetch {url} (status {status})"));
                    self.failed_urls.lock().unwrap().push(url.to_string());
                    return None;
                }
                log::error(format!("HTTP error fetch {url} (status {status})"));
                self.failed_urls.lock().unwrap().push(url.to_string());
                return None;
            }

            match response.json::<Value>().await {
                Ok(data) => {
                    self.visited_api_urls.lock().unwrap().insert(url.to_string());
                    return Some(data);
                }
                Err(e) => {
                    log::error(format!(
                        "JSON decode error {url} (status {status}): {e}"
                    ));
                    self.failed_urls.lock().unwrap().push(url.to_string());
                    return None;
                }
            }
        }
        None
    }

    /// Fetch a model record so a model ID can be resolved to its versions.
    pub(crate) async fn fetch_model_details(&self, model_id: &str) -> Option<Value> {
        let url = format!(
            "{}/{}",
            util::MODELS_API_URL,
            util::percent_encode(model_id)
        );
        let attempts = 1 + self.cfg.api_retries;
        for attempt in 1..=attempts {
            let response = {
                let _permit = self.semaphore.acquire().await.ok()?;
                self.client.get(&url).send().await
            };
            let response = match response {
                Ok(response) => response,
                Err(e) => {
                    if attempt < attempts {
                        self.wait_retry(
                            attempt,
                            None,
                            &format!("Model details error for {url}: {e}"),
                        )
                        .await;
                        continue;
                    }
                    log::error(format!("Network error model details {url}: {e}"));
                    return None;
                }
            };
            let status = response.status().as_u16();
            if (400..500).contains(&status) && !util::retryable_status(status) {
                if status == 404 {
                    log::warn(format!("Model not found: {model_id}"));
                    return Some(serde_json::json!({"error": "model not found"}));
                }
                log::error(format!("Model details client error {status} for {url}"));
                return None;
            }
            if status >= 400 {
                let retry_after = if status == 429 {
                    util::parse_retry_after(
                        response
                            .headers()
                            .get("retry-after")
                            .and_then(|v| v.to_str().ok()),
                    )
                } else {
                    None
                };
                if util::retryable_status(status) && attempt < attempts {
                    self.wait_retry(
                        attempt,
                        retry_after,
                        &format!("Model details returned {status} for {url}"),
                    )
                    .await;
                    continue;
                }
                log::error(format!("HTTP error model details {url}: status {status}"));
                return None;
            }
            return match response.json::<Value>().await {
                Ok(data) => Some(data),
                Err(e) => {
                    log::error(format!("JSON decode error model details {url}: {e}"));
                    None
                }
            };
        }
        None
    }

    /// Resolve a model ID to `(modelVersionId, version name)` pairs.
    pub(crate) async fn get_model_versions(&self, model_id: &str) -> Vec<(i64, String)> {
        let Some(data) = self.fetch_model_details(model_id).await else {
            return Vec::new();
        };
        if data.get("error").is_some() {
            return Vec::new();
        }
        let mut versions = Vec::new();
        if let Some(items) = data.get("modelVersions").and_then(Value::as_array) {
            for version in items {
                if let Some(id) = version.get("id").and_then(Value::as_i64) {
                    let name = version
                        .get("name")
                        .and_then(Value::as_str)
                        .filter(|s| !s.is_empty())
                        .map(|s| s.to_string())
                        .unwrap_or_else(|| format!("version_{id}"));
                    versions.push((id, name));
                }
            }
        }
        versions
    }

    pub(crate) async fn search_models_by_tag_page(&self, url: &str) -> Option<Value> {
        let attempts = 1 + self.cfg.api_retries;
        for attempt in 1..=attempts {
            let response = {
                let _permit = self.semaphore.acquire().await.ok()?;
                log::debug(format!("Fetching models page: {url}"));
                self.client.get(url).send().await
            };
            let response = match response {
                Ok(response) => response,
                Err(e) => {
                    if attempt < attempts {
                        self.wait_retry(
                            attempt,
                            None,
                            &format!("Model search error for {url}: {e}"),
                        )
                        .await;
                        continue;
                    }
                    log::error(format!("Network error model search {url}: {e}"));
                    self.failed_search_requests
                        .lock()
                        .unwrap()
                        .push(url.to_string());
                    return None;
                }
            };
            let status = response.status().as_u16();
            if (400..500).contains(&status) && !util::retryable_status(status) {
                log::error(format!("Model search client error {status} for {url}"));
                self.failed_search_requests
                    .lock()
                    .unwrap()
                    .push(url.to_string());
                return None;
            }
            if status >= 400 {
                let retry_after = if status == 429 {
                    util::parse_retry_after(
                        response
                            .headers()
                            .get("retry-after")
                            .and_then(|v| v.to_str().ok()),
                    )
                } else {
                    None
                };
                if util::retryable_status(status) && attempt < attempts {
                    self.wait_retry(
                        attempt,
                        retry_after,
                        &format!("Model search returned {status} for {url}"),
                    )
                    .await;
                    continue;
                }
                log::error(format!("HTTP error model search {url}: status {status}"));
                self.failed_search_requests
                    .lock()
                    .unwrap()
                    .push(url.to_string());
                return None;
            }
            return match response.json::<Value>().await {
                Ok(data) => Some(data),
                Err(e) => {
                    log::error(format!("JSON decode error model search {url}: {e}"));
                    self.failed_search_requests
                        .lock()
                        .unwrap()
                        .push(url.to_string());
                    None
                }
            };
        }
        None
    }

    /// Search models by tag and return unique `(modelId, modelName, versionId, versionName)`.
    pub(crate) async fn search_models_by_tag(
        &self,
        tag_query: &str,
    ) -> Vec<(i64, String, i64, String)> {
        const MAX_SEARCH_PAGES: usize = 500;
        let initial = format!(
            "{}?tag={}&nsfw=True",
            util::MODELS_API_URL,
            util::percent_encode(tag_query)
        );
        let mut url = Some(initial);
        let mut versions_found: Vec<(i64, String, i64, String)> = Vec::new();
        let mut version_ids_seen: HashSet<i64> = HashSet::new();
        let mut visited: HashSet<String> = HashSet::new();
        let mut page_count = 0usize;

        log::info(format!(
            "Searching for models with tag: '{tag_query}' (Max pages: {MAX_SEARCH_PAGES})"
        ));

        while let Some(current_url) = url.clone() {
            page_count += 1;
            if page_count >= MAX_SEARCH_PAGES {
                log::warn(format!(
                    "Tag search for '{tag_query}' reached maximum page limit ({MAX_SEARCH_PAGES}). Skipping tag."
                ));
                println!("\nWARNING: Tag search for '{tag_query}' reached maximum page limit ({MAX_SEARCH_PAGES}).");
                println!("         Skipping tag '{tag_query}' - likely invalid.");
                return Vec::new();
            }
            if !visited.insert(current_url.clone()) {
                log::warn(format!("Model search loop detected: {current_url}"));
                break;
            }
            let Some(data) = self.search_models_by_tag_page(&current_url).await else {
                log::warn(format!(
                    "Stopping model search pagination for '{tag_query}' due to fetch failure page {page_count}."
                ));
                break;
            };
            let items: Vec<Value> = data
                .get("items")
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default();
            if items.is_empty() && page_count == 1 {
                log::warn(format!("No models found for tag '{tag_query}' on page 1."));
                return Vec::new();
            }
            if !items.is_empty() {
                if page_count == 1 {
                    let wanted = tag_query.to_lowercase();
                    let found = items.iter().any(|model| {
                        model
                            .get("tags")
                            .and_then(Value::as_array)
                            .map(|tags| {
                                tags.iter().any(|t| {
                                    t.as_str()
                                        .map(|s| s.to_lowercase() == wanted)
                                        .unwrap_or(false)
                                })
                            })
                            .unwrap_or(false)
                    });
                    if !found {
                        log::warn(format!(
                            "Tag '{tag_query}' not found in model tags on page 1. Aborting search (likely invalid tag)."
                        ));
                        return Vec::new();
                    }
                    log::debug(format!("Tag '{tag_query}' validated via first page."));
                }
                let mut new_versions = 0usize;
                for model in &items {
                    let Some(mid) = model.get("id").and_then(Value::as_i64) else {
                        continue;
                    };
                    let mname = model
                        .get("name")
                        .and_then(Value::as_str)
                        .filter(|s| !s.is_empty())
                        .map(|s| s.to_string())
                        .unwrap_or_else(|| format!("Unnamed {mid}"));
                    if let Some(versions) = model.get("modelVersions").and_then(Value::as_array) {
                        for version in versions {
                            if let Some(vid) = version.get("id").and_then(Value::as_i64) {
                                if version_ids_seen.insert(vid) {
                                    let vname = version
                                        .get("name")
                                        .and_then(Value::as_str)
                                        .filter(|s| !s.is_empty())
                                        .map(|s| s.to_string())
                                        .unwrap_or_else(|| format!("version_{vid}"));
                                    versions_found.push((mid, mname.clone(), vid, vname));
                                    new_versions += 1;
                                }
                            }
                        }
                    }
                }
                log::debug(format!(
                    "Found {new_versions} new model versions for '{tag_query}' on page {page_count}."
                ));
            }
            let next = data
                .get("metadata")
                .and_then(|m| m.get("nextPage"))
                .and_then(Value::as_str);
            match util::validate_next_page(next) {
                Some(next_url) => {
                    tokio::time::sleep(Duration::from_secs(1)).await;
                    url = Some(next_url);
                }
                None => {
                    url = None;
                }
            }
        }
        log::info(format!(
            "Found {} unique model versions for tag '{tag_query}' after {page_count} pages.",
            versions_found.len()
        ));
        versions_found
    }

    /// Download a single image or video, detecting its extension from content.
    pub(crate) async fn download_image(
        &self,
        item: &Value,
        target_dir: &Path,
    ) -> DownloadOutcome {
        let Some(image_url) = item.get("url").and_then(Value::as_str) else {
            return DownloadOutcome::Failed("Missing URL or ID in API data".to_string());
        };
        let Some(image_id) = item.get("id").and_then(util::value_to_id_string) else {
            return DownloadOutcome::Failed("Missing URL or ID in API data".to_string());
        };
        if !target_dir.is_dir() {
            return DownloadOutcome::Failed(format!(
                "Invalid target directory '{}'",
                target_dir.display()
            ));
        }
        let is_video = item.get("type").and_then(Value::as_str) == Some("video");
        let target_url = if self.cfg.quality == Quality::Hd && !is_video {
            let replaced = util::WIDTH_PARAM_RE
                .replace_all(image_url, "original=true")
                .into_owned();
            if replaced == image_url {
                format!(
                    "{}{}original=true",
                    image_url,
                    if image_url.contains('?') { '&' } else { '?' }
                )
            } else {
                replaced
            }
        } else {
            image_url.to_string()
        };
        if self.cfg.quality == Quality::Hd && !is_video {
            log::debug(format!("HD URL: {target_url}"));
        }

        enum StreamFailure {
            Retryable(String),
            Fatal(String),
        }

        let attempts = 1 + self.cfg.num_retries;
        for attempt in 1..=attempts {
            if self.is_cancelled() {
                return DownloadOutcome::Failed("Cancelled".to_string());
            }
            let permit = self.semaphore.acquire().await.ok();
            let response_res = self.client.get(&target_url).send().await;
            let response = match response_res {
                Ok(response) => response,
                Err(e) => {
                    drop(permit);
                    if attempt < attempts {
                        self.wait_retry(
                            attempt,
                            None,
                            &format!("Download error for {target_url}: {e}"),
                        )
                        .await;
                        continue;
                    }
                    log::error(format!(
                        "Download failed for {target_url} after retries: {e}"
                    ));
                    return DownloadOutcome::Failed(format!("Max retries exceeded: {e}"));
                }
            };
            let status = response.status().as_u16();
            if (400..500).contains(&status) && !util::retryable_status(status) {
                drop(permit);
                return DownloadOutcome::Failed(format!(
                    "HTTP Client Error {status} {}",
                    response.status().canonical_reason().unwrap_or("")
                ));
            }
            if status >= 400 {
                let retry_after = if status == 429 {
                    util::parse_retry_after(
                        response
                            .headers()
                            .get("retry-after")
                            .and_then(|v| v.to_str().ok()),
                    )
                } else {
                    None
                };
                drop(permit);
                if util::retryable_status(status) && attempt < attempts {
                    self.wait_retry(
                        attempt,
                        retry_after,
                        &format!("Download returned {status} for {target_url}"),
                    )
                    .await;
                    continue;
                }
                if util::retryable_status(status) {
                    log::error(format!(
                        "Download failed for {target_url} after retries: HTTP {status}"
                    ));
                    return DownloadOutcome::Failed(format!("Max retries exceeded: HTTP {status}"));
                }
                return DownloadOutcome::Failed(format!("HTTP Error {status}"));
            }

            let total_size: u64 = response
                .headers()
                .get(reqwest::header::CONTENT_LENGTH)
                .and_then(|v| v.to_str().ok())
                .and_then(|s| s.parse().ok())
                .unwrap_or(0);
            let content_type = response
                .headers()
                .get(reqwest::header::CONTENT_TYPE)
                .and_then(|v| v.to_str().ok())
                .unwrap_or("")
                .split(';')
                .next()
                .unwrap_or("")
                .trim()
                .to_lowercase();
            let initial_extension: Option<String> = match content_type.as_str() {
                "image/png" => Some(".png".into()),
                "image/jpeg" | "image/jpg" => Some(".jpeg".into()),
                "image/webp" => Some(".webp".into()),
                "video/mp4" => Some(".mp4".into()),
                "video/webm" => Some(".webm".into()),
                _ => None,
            };

            let outcome: Result<PathBuf, StreamFailure> = async {
                let mut byte_stream = response.bytes_stream();
                let first_chunk = loop {
                    match byte_stream.next().await {
                        Some(Ok(chunk)) if chunk.is_empty() => continue,
                        Some(Ok(chunk)) => break chunk,
                        Some(Err(e)) => {
                            return Err(StreamFailure::Retryable(format!("Network error: {e}")));
                        }
                        None => return Err(StreamFailure::Fatal("Downloaded empty file".into())),
                    }
                };
                let mut extension = initial_extension;
                if extension.is_none() {
                    extension = util::detect_extension(&first_chunk).map(|s| s.to_string());
                }
                let extension = match extension {
                    Some(ext) => ext,
                    None => {
                        let url_lower = target_url
                            .split('?')
                            .next()
                            .unwrap_or("")
                            .to_lowercase();
                        if url_lower.ends_with(".mp4") {
                            ".mp4".to_string()
                        } else if url_lower.ends_with(".webm") {
                            ".webm".to_string()
                        } else if is_video {
                            ".mp4".to_string()
                        } else if self.cfg.quality == Quality::Hd {
                            ".png".to_string()
                        } else {
                            ".jpeg".to_string()
                        }
                    }
                };
                let filename_base =
                    util::clean_path_component(&image_id, self.cfg.max_path_length);
                let potential_final_path =
                    target_dir.join(format!("{filename_base}{extension}"));
                let final_path = if potential_final_path.to_string_lossy().chars().count()
                    > self.cfg.max_path_length
                {
                    let base_len = target_dir.to_string_lossy().chars().count();
                    let allowed_len = self.cfg.max_path_length.saturating_sub(base_len + 1);
                    if allowed_len < 10 {
                        return Err(StreamFailure::Fatal(
                            "Path too long, cannot shorten".into(),
                        ));
                    }
                    let shortened = util::clean_path_component(
                        &format!("{filename_base}{extension}"),
                        allowed_len,
                    );
                    target_dir.join(shortened)
                } else {
                    potential_final_path
                };
                if let Some(parent) = final_path.parent() {
                    if !parent.as_os_str().is_empty() {
                        tokio::fs::create_dir_all(parent)
                            .await
                            .map_err(|e| StreamFailure::Fatal(format!("File system error: {e}")))?;
                    }
                }
                let label = final_path
                    .file_name()
                    .map(|n| n.to_string_lossy().to_string())
                    .unwrap_or_default();
                let progress = make_progress(total_size, &format!("DL {label}"));
                use tokio::io::AsyncWriteExt;
                let mut file = tokio::fs::File::create(&final_path)
                    .await
                    .map_err(|e| StreamFailure::Fatal(format!("File system error: {e}")))?;
                let mut downloaded: u64 = 0;
                if let Err(e) = file.write_all(&first_chunk).await {
                    drop(file);
                    let _ = tokio::fs::remove_file(&final_path).await;
                    progress.finish_and_clear();
                    return Err(StreamFailure::Fatal(format!("File system error: {e}")));
                }
                downloaded += first_chunk.len() as u64;
                progress.inc(first_chunk.len() as u64);
                while let Some(chunk_res) = byte_stream.next().await {
                    match chunk_res {
                        Ok(chunk) => {
                            if let Err(e) = file.write_all(&chunk).await {
                                drop(file);
                                let _ = tokio::fs::remove_file(&final_path).await;
                                progress.finish_and_clear();
                                return Err(StreamFailure::Fatal(format!(
                                    "File system error: {e}"
                                )));
                            }
                            downloaded += chunk.len() as u64;
                            progress.inc(chunk.len() as u64);
                        }
                        Err(e) => {
                            drop(file);
                            let _ = tokio::fs::remove_file(&final_path).await;
                            progress.finish_and_clear();
                            return Err(StreamFailure::Retryable(format!("Network error: {e}")));
                        }
                    }
                }
                drop(file);
                progress.finish_and_clear();
                if total_size != 0 && downloaded < total_size {
                    let _ = tokio::fs::remove_file(&final_path).await;
                    return Err(StreamFailure::Fatal("Incomplete download".into()));
                }
                Ok(final_path)
            }
            .await;
            drop(permit);

            match outcome {
                Ok(path) => {
                    log::debug(format!("Successfully downloaded: {}", path.display()));
                    return DownloadOutcome::Success(path);
                }
                Err(StreamFailure::Retryable(reason)) => {
                    if attempt < attempts {
                        self.wait_retry(
                            attempt,
                            None,
                            &format!("Download retry for {target_url}: {reason}"),
                        )
                        .await;
                        continue;
                    }
                    log::error(format!(
                        "Download failed for {target_url} after retries: {reason}"
                    ));
                    return DownloadOutcome::Failed(reason);
                }
                Err(StreamFailure::Fatal(reason)) => {
                    log::error(format!("Download failed for {target_url}: {reason}"));
                    return DownloadOutcome::Failed(reason);
                }
            }
        }
        DownloadOutcome::Failed("Max retries exceeded".to_string())
    }
}
