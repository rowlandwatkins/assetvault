//! Downloader state, run orchestration, reporting and statistics.

use crate::civitai_download::cli::{Config, Mode};
use crate::civitai_download::{Event, EventSink, ItemStatus, Summary};
use crate::civitai_download::db::TrackingDb;
use crate::civitai_download::log;
use crate::civitai_download::util;
use anyhow::{Context, Result};
use futures::future::join_all;
use futures::Future;
use rand::Rng;
use reqwest::{header, Client};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::pin::Pin;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio::sync::Semaphore;

#[derive(Debug, Clone)]
pub(crate) struct ResultEntry {
    pub success_count: u64,
    pub skipped_count: u64,
    pub no_meta_count: u64,
    pub api_items: u64,
    pub status: String,
    pub reason: Option<String>,
    pub sub_details: BTreeMap<String, ResultEntry>,
}

impl ResultEntry {
    pub(crate) fn new() -> Self {
        Self {
            success_count: 0,
            skipped_count: 0,
            no_meta_count: 0,
            api_items: 0,
            status: "Pending".to_string(),
            reason: None,
            sub_details: BTreeMap::new(),
        }
    }
}

#[derive(Debug, Clone)]
pub(crate) struct ModeInfo {
    pub tag_to_check: Option<String>,
    pub disable_prompt_check: bool,
    pub current_tag: Option<String>,
}

pub struct Downloader {
    pub(crate) cfg: Config,
    pub(crate) client: Client,
    pub(crate) db: TrackingDb,
    pub(crate) semaphore: Arc<Semaphore>,
    pub(crate) visited_api_urls: Mutex<HashSet<String>>,
    pub(crate) failed_urls: Mutex<Vec<String>>,
    pub(crate) failed_search_requests: Mutex<Vec<String>>,
    pub(crate) run_results: Mutex<BTreeMap<String, ResultEntry>>,
    pub(crate) skipped_reasons: Mutex<HashMap<String, u64>>,
    pub(crate) tag_model_mapping: Mutex<HashMap<String, Vec<(i64, String)>>>,
    pub(crate) images_downloaded: AtomicU64,
    pub(crate) sidecar_conflicts: AtomicU64,
    pub(crate) sidecar_errors: AtomicU64,
    pub(crate) report_errors: AtomicU64,
    pub(crate) sort_pairs: Mutex<HashMap<PathBuf, PathBuf>>,
    pub(crate) per_model_counts: Mutex<HashMap<i64, u64>>,
    pub(crate) discovered_mvids: Mutex<HashMap<String, BTreeSet<i64>>>,
    pub(crate) deep_scan_stats: Mutex<HashMap<String, Vec<(String, u64)>>>,
    pub(crate) observer: Option<EventSink>,
    pub(crate) cancel: Arc<AtomicBool>,
}

impl Downloader {
    pub(crate) fn new_with(
        cfg: Config,
        observer: Option<EventSink>,
        cancel: Arc<AtomicBool>,
    ) -> Result<Self> {
        std::fs::create_dir_all(&cfg.output_dir).with_context(|| {
            format!(
                "failed to create output directory {}",
                cfg.output_dir.display()
            )
        })?;
        let db = TrackingDb::open(&cfg.db_path)?;
        let mut headers = header::HeaderMap::new();
        headers.insert(
            header::CONTENT_TYPE,
            header::HeaderValue::from_static("application/json"),
        );
        let client = Client::builder()
            .timeout(Duration::from_secs(cfg.timeout))
            .user_agent("Mozilla/5.0 (X11; Linux x86_64; rv:124.0) Gecko/20100101 Firefox/124.0")
            .default_headers(headers)
            .build()
            .context("failed to build HTTP client")?;
        let semaphore = Arc::new(Semaphore::new(cfg.semaphore_limit));

        log::info(format!(
            "Output directory: {}",
            cfg.output_dir.display()
        ));
        log::info(format!("Tracking database: {}", cfg.db_path.display()));
        log::info(format!(
            "Semaphore limit: {}, timeout: {}s, download retries: {}, API retries: {}",
            cfg.semaphore_limit, cfg.timeout, cfg.num_retries, cfg.api_retries
        ));
        log::info(format!(
            "Sorting disabled: {}, max path length: {}, deep scan: {}",
            cfg.no_sort, cfg.max_path_length, cfg.deep_scan
        ));

        Ok(Self {
            cfg,
            client,
            db,
            semaphore,
            visited_api_urls: Mutex::new(HashSet::new()),
            failed_urls: Mutex::new(Vec::new()),
            failed_search_requests: Mutex::new(Vec::new()),
            run_results: Mutex::new(BTreeMap::new()),
            skipped_reasons: Mutex::new(HashMap::new()),
            tag_model_mapping: Mutex::new(HashMap::new()),
            images_downloaded: AtomicU64::new(0),
            sidecar_conflicts: AtomicU64::new(0),
            sidecar_errors: AtomicU64::new(0),
            report_errors: AtomicU64::new(0),
            sort_pairs: Mutex::default(),
            per_model_counts: Mutex::new(HashMap::new()),
            discovered_mvids: Mutex::new(HashMap::new()),
            deep_scan_stats: Mutex::new(HashMap::new()),
            observer,
            cancel,
        })
    }

    pub(crate) fn emit(&self, event: Event) {
        if let Some(observer) = &self.observer {
            observer(event);
        }
    }

    pub(crate) fn is_cancelled(&self) -> bool {
        self.cancel.load(Ordering::Relaxed)
    }

    pub(crate) fn aggregate_totals(&self) -> (u64, u64, u64, u64) {
        let results = self.run_results.lock().unwrap();
        let mut api = 0u64;
        let mut downloaded = 0u64;
        let mut skipped = 0u64;
        let mut no_meta = 0u64;
        for (key, data) in results.iter() {
            if key.starts_with("tag:") && !data.sub_details.is_empty() {
                api += data.sub_details.values().map(|s| s.api_items).sum::<u64>();
                downloaded += data.sub_details.values().map(|s| s.success_count).sum::<u64>();
                skipped += data.sub_details.values().map(|s| s.skipped_count).sum::<u64>();
                no_meta += data.sub_details.values().map(|s| s.no_meta_count).sum::<u64>();
            } else {
                api += data.api_items;
                downloaded += data.success_count;
                skipped += data.skipped_count;
                no_meta += data.no_meta_count;
            }
        }
        (api, downloaded, skipped, no_meta)
    }

    pub(crate) fn emit_progress(&self) {
        let (api_items, downloaded, skipped, _no_meta) = self.aggregate_totals();
        self.emit(Event::Progress {
            downloaded,
            skipped,
            api_items,
        });
    }

    pub(crate) fn summary(&self) -> Summary {
        let (api_items, downloaded, skipped, no_meta) = self.aggregate_totals();
        let statuses: Vec<ItemStatus> = self
            .run_results
            .lock()
            .unwrap()
            .iter()
            .map(|(key, entry)| ItemStatus {
                key: key.clone(),
                status: entry.status.clone(),
                reason: entry.reason.clone(),
            })
            .collect();
        let success = statuses
            .iter()
            .all(|s| s.status.starts_with("Completed") || s.status == "Cancelled");
        Summary {
            success,
            downloaded,
            skipped,
            no_meta,
            sidecar_conflicts: self.sidecar_conflicts.load(Ordering::Relaxed),
            sidecar_errors: self.sidecar_errors.load(Ordering::Relaxed),
            report_errors: self.report_errors.load(Ordering::Relaxed),
            api_items,
            statuses,
        }
    }

    pub(crate) async fn wait_retry(
        &self,
        attempt: u32,
        retry_after: Option<f64>,
        msg: &str,
    ) {
        let secs = match retry_after {
            Some(secs) => secs,
            None => {
                let cap = 2f64.powi(attempt.min(10) as i32).min(10.0).max(0.001);
                rand::rng().random_range(0.0..cap)
            }
        };
        log::warn(format!(
            "{msg}; retrying in {secs:.1}s (attempt {attempt})"
        ));
        if self.is_cancelled() {
            return;
        }
        tokio::time::sleep(Duration::from_secs_f64(secs)).await;
    }

    pub(crate) fn with_result_entry<R>(
        &self,
        parent_key: Option<&str>,
        model_id: Option<i64>,
        f: impl FnOnce(&mut ResultEntry) -> R,
    ) -> Option<R> {
        let key = parent_key?;
        let mut map = self.run_results.lock().unwrap();
        let parent = map.get_mut(key)?;
        if let Some(mid) = model_id {
            let sub_key = format!("model:{mid}");
            let sub = parent
                .sub_details
                .entry(sub_key)
                .or_insert_with(ResultEntry::new);
            Some(f(sub))
        } else {
            Some(f(parent))
        }
    }

    pub(crate) fn set_entry_status(
        &self,
        parent_key: Option<&str>,
        model_id: Option<i64>,
        status: &str,
    ) {
        self.with_result_entry(parent_key, model_id, |e| {
            e.status = status.to_string();
        });
        self.emit(Event::Status {
            status: status.to_string(),
        });
    }

    pub(crate) fn set_entry_reason(
        &self,
        parent_key: Option<&str>,
        model_id: Option<i64>,
        reason: &str,
    ) {
        self.with_result_entry(parent_key, model_id, |e| {
            e.reason = Some(reason.to_string());
        });
    }

    pub(crate) fn entry_status(
        &self,
        parent_key: Option<&str>,
        model_id: Option<i64>,
    ) -> Option<String> {
        self.with_result_entry(parent_key, model_id, |e| e.status.clone())
    }

    pub(crate) fn record_skip(
        &self,
        parent_key: Option<&str>,
        model_id: Option<i64>,
        reason: &str,
    ) {
        self.with_result_entry(parent_key, model_id, |e| e.skipped_count += 1);
        let mut reasons = self.skipped_reasons.lock().unwrap();
        *reasons.entry(reason.to_string()).or_insert(0) += 1;
    }

    fn create_option_folder(&self, name: &str) -> PathBuf {
        let dir = self.cfg.output_dir.join(name);
        if let Err(e) = std::fs::create_dir_all(&dir) {
            log::error(format!(
                "Failed to create folder '{}': {e}",
                dir.display()
            ));
            return self.cfg.output_dir.clone();
        }
        log::debug(format!("Ensured folder: {}", dir.display()));
        dir
    }

    pub(crate) fn check_mismatched_arguments(&self) {
        let (mode_num, relevant): (u8, &[&str]) = match self.cfg.mode {
            Mode::Username => (1, &["username", "filter_tags", "disable_prompt_check"]),
            Mode::ModelId => (2, &["model_id"]),
            Mode::Tag => (3, &["tags", "disable_prompt_check"]),
            Mode::ModelVersion => (
                4,
                &["model_version_id", "filter_tags", "disable_prompt_check"],
            ),
        };
        let unused: Vec<String> = self
            .cfg
            .provided_args
            .iter()
            .filter(|arg| !relevant.contains(arg))
            .map(|arg| format!("--{}", arg.replace('_', "-")))
            .collect();
        if !unused.is_empty() {
            let msg = format!(
                "Warning: Arguments potentially unused in mode {mode_num}: {}",
                unused.join(", ")
            );
            log::warn(&msg);
            println!("{msg}");
        }
    }

    pub async fn run(self: Arc<Self>) -> Result<()> {
        let start = Instant::now();
        self.check_mismatched_arguments();

        let mode = self.cfg.mode;
        let id_type = mode.key();
        for ident in &self.cfg.identifiers {
            let key = format!("{id_type}:{ident}");
            self.run_results
                .lock()
                .unwrap()
                .insert(key, ResultEntry::new());
        }

        println!(
            "\n{}\nProcessing {} {}(s): {}\n{}\n",
            "=".repeat(60),
            self.cfg.identifiers.len(),
            id_type,
            self.cfg.identifiers.join(", "),
            "=".repeat(60)
        );

        let option_folder = self.create_option_folder(mode.folder_name());
        let overall_success = match mode {
            Mode::Tag => self.run_tag_mode(&option_folder).await,
            _ => {
                self.run_direct_mode(&option_folder).await;
                true
            }
        };

        if mode == Mode::Tag {
            self.write_tag_summaries(&option_folder);
        }

        self.print_download_statistics();

        let failed_items: Vec<(String, ResultEntry)> = {
            let map = self.run_results.lock().unwrap();
            map.iter()
                .filter(|(_, v)| !v.status.starts_with("Completed") && v.status != "Cancelled")
                .map(|(k, v)| (k.clone(), v.clone()))
                .collect()
        };
        if !failed_items.is_empty() {
            log::warn("Some identifiers failed processing or completed with errors:");
            println!("\nWarning: Some identifiers had issues:");
            for (key, data) in &failed_items {
                let reason = data.reason.as_deref().unwrap_or("N/A");
                log::warn(format!(
                    "- {key}: Status={}, Reason={reason}",
                    data.status
                ));
                println!("- {key}: {} (Reason: {reason})", data.status);
            }
        }

        let failed_urls_count = self.failed_urls.lock().unwrap().iter().cloned().collect::<HashSet<_>>().len();
        if failed_urls_count > 0 {
            let msg = format!(
                "Failed to fetch {failed_urls_count} unique API page URLs after retries."
            );
            log::warn(format!("{msg} Check DEBUG logs for specific URLs."));
            println!("\nWarning: {msg} (see log for details).");
        }
        let failed_search_count = self.failed_search_requests.lock().unwrap().iter().cloned().collect::<HashSet<_>>().len();
        if failed_search_count > 0 {
            let msg = format!(
                "Failed to fetch {failed_search_count} unique model search URLs after retries."
            );
            log::warn(format!("{msg} Check DEBUG logs for specific URLs."));
            println!("Warning: {msg} (see log for details).");
        }

        log::info("--- Starting Run Finalization ---");
        log::info(format!(
            "Total run duration: {:.2} seconds",
            start.elapsed().as_secs_f64()
        ));
        let run_status = if overall_success && failed_items.is_empty() {
            "successfully"
        } else {
            "with errors"
        };
        log::info(format!("Run finished {run_status}."));
        let (api_items, downloaded, skipped, no_meta) = self.aggregate_totals();
        self.emit(Event::Finished {
            downloaded,
            skipped,
            no_meta,
            api_items,
            success: overall_success && failed_items.is_empty(),
        });
        Ok(())
    }

    async fn run_direct_mode(self: &Arc<Self>, option_folder: &Path) {
        let mode = self.cfg.mode;
        let filter_tags = self.cfg.filter_tags.clone();
        let mut username_ctx: Vec<(String, PathBuf, Option<ModeInfo>, String)> = Vec::new();
        let mut tasks: Vec<Pin<Box<dyn Future<Output = ()> + '_>>> = Vec::new();

        for ident in &self.cfg.identifiers {
            let result_key = format!("{}:{ident}", mode.key());
            let valid = match mode {
                Mode::ModelId | Mode::ModelVersion => {
                    ident.chars().all(|c| c.is_ascii_digit())
                        && ident.parse::<u64>().map(|n| n > 0).unwrap_or(false)
                }
                _ => !ident.trim().is_empty(),
            };
            if !valid {
                let reason = match mode {
                    Mode::ModelId | Mode::ModelVersion => format!(
                        "Identifier '{ident}' must be a positive number for type '{}'.",
                        mode.key()
                    ),
                    Mode::Username => "Username cannot be empty.".to_string(),
                    Mode::Tag => "Tag cannot be empty.".to_string(),
                };
                self.set_entry_status(Some(&result_key), None, "Failed (Validation)");
                self.set_entry_reason(Some(&result_key), None, &reason);
                continue;
            }

            let mut url: Option<String> = None;
            let mut mode_info: Option<ModeInfo> = None;
            let target_dir = match mode {
                Mode::Username => {
                    let dir = option_folder.join(util::clean_path_component(
                        ident,
                        self.cfg.max_path_length,
                    ));
                    url = Some(util::image_api_url(&[
                        ("username", ident.clone()),
                        ("nsfw", "X".to_string()),
                        ("sort", "Newest".to_string()),
                    ]));
                    if let Some(tags) = &filter_tags {
                        mode_info = Some(ModeInfo {
                            tag_to_check: Some(tags.join("_")),
                            disable_prompt_check: self.cfg.disable_prompt_check,
                            current_tag: None,
                        });
                    }
                    username_ctx.push((
                        ident.clone(),
                        dir.clone(),
                        mode_info.clone(),
                        result_key.clone(),
                    ));
                    dir
                }
                Mode::ModelId => option_folder.join(format!("model_{ident}")),
                Mode::ModelVersion => {
                    let dir = option_folder.join(format!("modelVersion_{ident}"));
                    url = Some(util::image_api_url(&[
                        ("modelVersionId", ident.clone()),
                        ("nsfw", "X".to_string()),
                    ]));
                    if let Some(tags) = &filter_tags {
                        mode_info = Some(ModeInfo {
                            tag_to_check: Some(tags.join("_")),
                            disable_prompt_check: self.cfg.disable_prompt_check,
                            current_tag: None,
                        });
                    }
                    dir
                }
                Mode::Tag => unreachable!(),
            };
            if let Err(e) = std::fs::create_dir_all(&target_dir) {
                log::error(format!(
                    "Failed to create directory '{}': {e}",
                    target_dir.display()
                ));
                self.set_entry_status(Some(&result_key), None, "Failed");
                self.set_entry_reason(
                    Some(&result_key),
                    None,
                    &format!("Internal setup error: {e}"),
                );
                continue;
            }

            if mode == Mode::ModelId {
                let model_id = ident.clone();
                let rk = result_key.clone();
                let dir = target_dir.clone();
                let this = Arc::clone(self);
                tasks.push(Box::pin(async move {
                    this.run_model_id_download(&model_id, dir, rk).await;
                }));
            } else if let Some(url) = url {
                let rk = result_key.clone();
                let dir = target_dir.clone();
                let info = mode_info.clone();
                let this = Arc::clone(self);
                tasks.push(Box::pin(async move {
                    this.run_paginated_download(
                        url,
                        dir,
                        info,
                        Some(rk),
                        None,
                        None,
                        None,
                    )
                    .await;
                }));
            }
        }

        if !tasks.is_empty() {
            log::info(format!(
                "Executing {} download tasks (Modes 1, 2, 4)...",
                tasks.len()
            ));
            join_all(tasks).await;
            log::info("Finished gathering non-tag download tasks.");
        } else {
            log::info("No download tasks were generated for modes 1, 2, or 4.");
        }

        if mode == Mode::Username && !username_ctx.is_empty() {
            for (username, target_dir, mode_info, result_key) in username_ctx {
                let (api_items, status) = self
                    .with_result_entry(Some(&result_key), None, |e| {
                        (e.api_items, e.status.clone())
                    })
                    .unwrap_or((0, String::new()));
                let fetch_error = status.starts_with("Completed (Fetch Error");
                if api_items >= 49000 || fetch_error {
                    if self.cfg.deep_scan {
                        let reason = if fetch_error {
                            "pagination fetch error"
                        } else {
                            "50K pagination cap"
                        };
                        log::info(format!(
                            "Deep scan recovery for {username}: {reason} detected after {api_items} API items."
                        ));
                        self.run_deep_scan(
                            &username,
                            &target_dir,
                            mode_info.as_ref(),
                            &result_key,
                            api_items,
                        )
                        .await;
                        if fetch_error {
                            self.set_entry_status(
                                Some(&result_key),
                                None,
                                "Completed (Fetch Error; Deep Scan Recovery Run)",
                            );
                        }
                    } else if fetch_error {
                        println!(
                            "\nWARNING: {username} stopped early after an API page fetch error ({api_items} items processed)."
                        );
                        println!(
                            "         Use --deep_scan to run additional recovery passes, or rerun later when the API is stable."
                        );
                        log::warn(format!(
                            "Pagination fetch error for {username} after {api_items} items. Use --deep_scan for recovery passes."
                        ));
                    } else {
                        println!(
                            "\nWARNING: {username} appears to have hit the 50K API pagination cap ({api_items} items)."
                        );
                        println!(
                            "         Use --deep_scan to retrieve additional images beyond this limit."
                        );
                        log::warn(format!(
                            "Pagination cap detected for {username} ({api_items} items). Use --deep_scan to bypass."
                        ));
                    }
                }
                self.run_verification(&username, &result_key);
            }
        }
    }

    async fn run_tag_mode(self: &Arc<Self>, option_folder: &Path) -> bool {
        log::info("--- Starting Tag Search Mode ---");
        let tags = self.cfg.identifiers.clone();
        log::info(format!(
            "Tags: {tags:?}, Prompt check: {}",
            if self.cfg.disable_prompt_check {
                "Disabled"
            } else {
                "Enabled"
            }
        ));

        for tag in tags {
            let result_key = format!("tag:{tag}");
            log::info(format!("--- Processing Tag: {tag} ---"));
            let tag_query = tag.replace('_', " ");
            let sanitized = util::clean_path_component(&tag, self.cfg.max_path_length);
            let tag_dir = option_folder.join(&sanitized);
            if let Err(e) = std::fs::create_dir_all(&tag_dir) {
                log::error(format!(
                    "Failed to create tag directory '{}': {e}",
                    tag_dir.display()
                ));
                self.set_entry_status(Some(&result_key), None, "Failed");
                self.set_entry_reason(Some(&result_key), None, &format!("{e}"));
                continue;
            }

            let found = self.search_models_by_tag(&tag_query).await;
            if found.is_empty() {
                log::warn(format!("No models found or processed for tag '{tag}'."));
                let status = self.entry_status(Some(&result_key), None);
                if status.as_deref() == Some("Pending") {
                    self.set_entry_status(
                        Some(&result_key),
                        None,
                        "Completed (No Models Found or Invalid Tag)",
                    );
                }
                continue;
            }

            {
                let mut mapping = self.tag_model_mapping.lock().unwrap();
                let entry = mapping.entry(tag.clone()).or_default();
                entry.extend(
                    found
                        .iter()
                        .map(|(mid, mname, _, _)| (*mid, mname.clone())),
                );
            }

            self.set_entry_status(Some(&result_key), None, "Processing Models");
            let unique_models: HashSet<i64> = found.iter().map(|(mid, _, _, _)| *mid).collect();
            log::info(format!(
                "Found {} model versions across {} models for '{tag}'. Queueing downloads...",
                found.len(),
                unique_models.len()
            ));

            let tag_to_check = if self.cfg.disable_prompt_check {
                None
            } else {
                Some(tag.clone())
            };

            struct TaskParams {
                model_id: i64,
                url: String,
                model_target_dir: PathBuf,
                mode_info: ModeInfo,
                label: String,
            }
            let mut params = Vec::new();
            for (mid, _mname, vid, vname) in found {
                let model_target_dir = tag_dir.join(format!("model_{mid}"));
                if let Err(e) = std::fs::create_dir_all(&model_target_dir) {
                    log::error(format!(
                        "Failed to create model directory '{}': {e}",
                        model_target_dir.display()
                    ));
                    continue;
                }
                let url = util::image_api_url(&[
                    ("modelVersionId", vid.to_string()),
                    ("nsfw", "X".to_string()),
                ]);
                params.push(TaskParams {
                    model_id: mid,
                    url,
                    model_target_dir,
                    mode_info: ModeInfo {
                        tag_to_check: tag_to_check.clone(),
                        disable_prompt_check: self.cfg.disable_prompt_check,
                        current_tag: Some(tag.clone()),
                    },
                    label: format!("modelVersion:{vid} ({vname})"),
                });
            }

            log::info(format!(
                "Prepared {} download tasks for tag '{tag}'.",
                params.len()
            ));
            if self.cfg.max_images.is_some() || self.cfg.max_per_model.is_some() {
                log::info(format!(
                    "Executing {} tag tasks sequentially because image limits are active (tag '{tag}').",
                    params.len()
                ));
                for task in params {
                    if let Some(limit) = self.cfg.max_images {
                        if self.images_downloaded.load(Ordering::Relaxed) >= limit {
                            log::info(format!(
                                "Stopped remaining tag tasks for '{tag}' after reaching global image limit."
                            ));
                            break;
                        }
                    }
                    self.run_paginated_download(
                        task.url,
                        task.model_target_dir,
                        Some(task.mode_info),
                        Some(result_key.clone()),
                        Some(task.model_id),
                        None,
                        Some(task.label),
                    )
                    .await;
                }
            } else {
                let mut futures: Vec<Pin<Box<dyn Future<Output = u64> + '_>>> = Vec::new();
                for task in params {
                    let rk = result_key.clone();
                    let this = Arc::clone(self);
                    futures.push(Box::pin(async move {
                        this.run_paginated_download(
                            task.url,
                            task.model_target_dir,
                            Some(task.mode_info),
                            Some(rk),
                            Some(task.model_id),
                            None,
                            Some(task.label),
                        )
                        .await
                    }));
                }
                join_all(futures).await;
            }
            log::info(format!("Finished executing tag tasks for '{tag}'."));

            let status = self.entry_status(Some(&result_key), None);
            if status.as_deref() == Some("Processing Models") {
                self.set_entry_status(Some(&result_key), None, "Completed");
            }
        }
        log::info("--- Finished Tag Search Mode ---");
        true
    }

    pub(crate) fn run_verification(&self, username: &str, parent_result_key: &str) {
        let Some(entry) = self
            .with_result_entry(Some(parent_result_key), None, |e| e.clone())
        else {
            return;
        };
        let counts_path = Path::new("website_image_counts.json");
        if !counts_path.exists() {
            log::debug(format!(
                "No website_image_counts.json found at {}, skipping verification",
                counts_path.display()
            ));
            return;
        }
        let data: Value = match std::fs::read_to_string(counts_path)
            .map_err(|e| e.to_string())
            .and_then(|text| serde_json::from_str(&text).map_err(|e| e.to_string()))
        {
            Ok(data) => data,
            Err(e) => {
                log::warn(format!("Could not load website_image_counts.json: {e}"));
                return;
            }
        };
        let Some(user_data) = data.get(username) else {
            return;
        };
        let website_count = user_data
            .get("website_count")
            .and_then(Value::as_i64)
            .unwrap_or(0);
        if website_count <= 0 {
            return;
        }
        let downloaded_count = entry.success_count + entry.skipped_count;
        let api_items = entry.api_items as i64;
        let completeness = (api_items as f64 / website_count as f64) * 100.0;
        let gap = website_count - api_items;
        println!("\n--- Verification Report: {username} ---");
        println!("Website count:  {website_count:>10}");
        println!("API items seen: {api_items:>10} ({completeness:.1}%)");
        println!("Downloaded:     {downloaded_count:>10}");
        println!("Gap:            {gap:>10} images");
        if gap > 0 && completeness < 95.0 {
            println!(
                "WARNING: Significant gap detected ({:.1}% missing).",
                100.0 - completeness
            );
            println!("         Some images may be inaccessible via any API path.");
        } else if gap > 0 {
            println!("NOTE: Small gap remaining - images may have been deleted or are private.");
        } else {
            println!("SUCCESS: API items meet or exceed website count.");
        }
        println!("{}\n", "---".repeat(15));
    }

    fn print_download_statistics(&self) {
        println!("\n--- Download Statistics Summary ---");
        let results = self.run_results.lock().unwrap().clone();
        if results.is_empty() {
            println!("No identifiers processed in this run.");
            println!("---------------------------------\n");
            log::info("Run Stats Aggregated: Success=0, Skipped=0, NoMeta=0, API Items=0");
            return;
        }

        let no_process_statuses = [
            "Completed (No Models Found)",
            "Completed (No Models Found or Invalid Tag)",
            "Completed (No Items Found)",
            "Failed (Validation)",
            "Failed (Not Found)",
        ];
        let mut final_counts: BTreeMap<String, (u64, u64, u64, u64)> = BTreeMap::new();
        let mut no_process: Vec<String> = Vec::new();
        for (key, data) in &results {
            let mut agg_api = data.api_items;
            let mut agg_dl = data.success_count;
            let mut agg_skip = data.skipped_count;
            let mut agg_nometa = data.no_meta_count;
            if key.starts_with("tag:") && !data.sub_details.is_empty() {
                agg_api = data.sub_details.values().map(|s| s.api_items).sum();
                agg_dl = data.sub_details.values().map(|s| s.success_count).sum();
                agg_skip = data.sub_details.values().map(|s| s.skipped_count).sum();
                agg_nometa = data.sub_details.values().map(|s| s.no_meta_count).sum();
            }
            final_counts.insert(key.clone(), (agg_api, agg_dl, agg_skip, agg_nometa));
            let is_no_process = no_process_statuses.contains(&data.status.as_str());
            let all_zero = agg_api == 0 && agg_dl == 0 && agg_skip == 0 && agg_nometa == 0;
            if is_no_process && all_zero {
                no_process.push(key.clone());
            }
        }

        let total_api: u64 = final_counts.values().map(|c| c.0).sum();
        let total_downloaded: u64 = final_counts.values().map(|c| c.1).sum();
        let total_skipped: u64 = final_counts.values().map(|c| c.2).sum();
        let total_no_meta: u64 = final_counts.values().map(|c| c.3).sum();
        println!("Total API items processed (approx): {total_api}");
        println!("Total successful downloads this run: {total_downloaded}");
        println!("Total images without metadata: {total_no_meta}");
        println!("Total skipped/failed items: {total_skipped}");

        let reasons = self.skipped_reasons.lock().unwrap().clone();
        if !reasons.is_empty() {
            println!("\nReasons for skipping/failing items across run:");
            let mut sorted: Vec<(String, u64)> = reasons.into_iter().collect();
            sorted.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
            for (reason, count) in sorted {
                println!("- {reason}: {count} times");
            }
        }

        if self.cfg.max_images.is_some() || self.cfg.max_per_model.is_some() {
            println!("\n--- Image Limits ---");
            if let Some(limit) = self.cfg.max_images {
                let downloaded = self.images_downloaded.load(Ordering::Relaxed);
                let status = if downloaded >= limit {
                    "REACHED"
                } else {
                    "NOT REACHED"
                };
                println!("Global limit: {downloaded}/{limit} images [{status}]");
            }
            if let Some(limit) = self.cfg.max_per_model {
                if self.cfg.mode == Mode::Tag {
                    println!("Per-model limit: {limit} images per model");
                    let counts = self.per_model_counts.lock().unwrap().clone();
                    if !counts.is_empty() {
                        println!("  Per-model breakdown:");
                        let mut sorted: Vec<(i64, u64)> = counts.into_iter().collect();
                        sorted.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
                        for (mv_id, count) in sorted.into_iter().take(10) {
                            let icon = if count >= limit { "!" } else { "ok" };
                            println!("    [{icon}] Model {mv_id}: {count} images");
                        }
                    }
                }
            }
        }

        println!("\n--- Results per Identifier ---");
        for (key, data) in &results {
            let counts = final_counts.get(key).copied().unwrap_or_default();
            let (id_type, identifier) = match key.split_once(':') {
                Some((t, r)) => (t, r),
                None => (key.as_str(), "Unknown"),
            };
            println!("Identifier: {identifier} (Type: {id_type})");
            println!("  Status: {}", data.status);
            if let Some(reason) = &data.reason {
                println!("  Reason: {reason}");
            }
            println!("  API Items: {}", counts.0);
            println!("  Downloaded: {}", counts.1);
            println!("  Skipped/Failed: {}", counts.2);
            println!("  No Metadata: {}", counts.3);
            println!("----------");
        }

        if !no_process.is_empty() {
            println!("\nNOTE: The following identifiers resulted in zero models/images being processed:");
            no_process.sort();
            for key in no_process {
                if let Some(data) = results.get(&key) {
                    let reason_str = match &data.reason {
                        Some(r) => format!(" (Reason: {r})"),
                        None => String::new(),
                    };
                    println!("- {key} (Status: {}{reason_str})", data.status);
                }
            }
        }
        println!("---------------------------------\n");
        log::info(format!(
            "Run Stats Aggregated: Success={total_downloaded}, Skipped={total_skipped}, NoMeta={total_no_meta}, API Items={total_api}"
        ));
    }
}

impl Default for ResultEntry {
    fn default() -> Self {
        Self::new()
    }
}

