//! Library-wide statistics for the Image Browser Insights page.
mod cache;

use super::*;
use crate::clock::format_hour;
use chrono::{Datelike as _, Local, NaiveDate, NaiveDateTime, Timelike as _};
use gpui_kit::StatefulInteractiveElement as _;
use std::{
    collections::{BTreeMap, hash_map::DefaultHasher},
    hash::{Hash as _, Hasher as _},
    sync::Arc,
};

pub(super) const TREE_ID: &str = "insights";
/// How much scanning a crash or quit can lose. Leaving the page loses nothing.
const SAVE_INTERVAL: std::time::Duration = std::time::Duration::from_secs(5);
const VIDEO_EXTS: &[&str] = &["mp4", "m4v", "mov", "avi", "mkv", "webm", "mpg", "mpeg"];

#[derive(Default)]
pub(super) struct State {
    pub(super) open: bool,
    pub(super) generation: u64,
    pub(super) loading: bool,
    pub(super) done: usize,
    pub(super) total: usize,
    pub(super) stats: Option<Stats>,
    pub(super) charts: HashMap<String, Entity<ChartView>>,
}

#[derive(Default, Clone)]
pub(super) struct Stats {
    total_items: usize,
    photos: usize,
    videos: usize,
    other: usize,
    favorites: usize,
    hidden: usize,
    bytes: u64,
    sources: usize,
    locked_vaults: usize,
    errors: usize,
    with_capture_time: usize,
    photos_with_capture_time: usize,
    missing_capture_time: usize,
    first_capture: Option<NaiveDateTime>,
    last_capture: Option<NaiveDateTime>,
    hours: [usize; 24],
    weekdays: [usize; 7],
    months: BTreeMap<(i32, u32), usize>,
    years: BTreeMap<i32, usize>,
    photo_month_days: BTreeMap<(u32, u32, i32), usize>,
    apertures: BTreeMap<String, usize>,
    isos: BTreeMap<String, usize>,
    focal_lengths: BTreeMap<String, usize>,
    cameras: BTreeMap<String, usize>,
    faces_scanned: usize,
    faces_with: usize,
    faces_without: usize,
    faces_unscanned: usize,
    faces_stale: usize,
    faces_unavailable: usize,
    faces_max: usize,
    face_counts: BTreeMap<usize, usize>,
    face_errors: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ItemKind {
    Photo,
    Video,
    Other,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum FaceData {
    NotApplicable,
    Unscanned,
    Stale,
    Scanned(usize),
    Unavailable,
}

#[derive(Clone, Debug)]
struct ItemResult {
    kind: ItemKind,
    size: u64,
    favorite: bool,
    hidden: bool,
    capture: Option<NaiveDateTime>,
    camera: Option<String>,
    aperture: Option<f64>,
    iso: Option<u32>,
    focal_length: Option<f64>,
    faces: FaceData,
    error: bool,
}

#[derive(Clone)]
enum InsightsItem {
    Folder {
        source: usize,
        path: PathBuf,
        key: String,
        signature: Option<cache::Signature>,
        /// Saved results exist but describe an earlier version of the file.
        changed: bool,
        size: u64,
        kind: ItemKind,
        favorite: bool,
        hidden: bool,
        faces: FaceData,
    },
    Vault {
        source: usize,
        reader: Arc<vault::LibraryReader>,
        id: vault::ItemId,
        size: u64,
        kind: ItemKind,
        favorite: bool,
        hidden: bool,
        faces: FaceData,
    },
}

/// A result worth saving for the next visit.
struct Update {
    source: usize,
    key: String,
    signature: cache::Signature,
    metadata: media::metadata::LibraryMetadata,
}

impl InsightsItem {
    fn source(&self) -> usize {
        match self {
            Self::Folder { source, .. } | Self::Vault { source, .. } => *source,
        }
    }

    /// Cache key and signature, or `None` when the item cannot be saved.
    fn identity(&self) -> Option<(String, cache::Signature)> {
        match self {
            Self::Folder { key, signature, .. } => signature
                .filter(|(mtime, _)| *mtime != 0)
                .map(|signature| (key.clone(), signature)),
            Self::Vault { id, size, .. } => Some((cache::item_key(id), (0, *size as i64))),
        }
    }

    fn result(&self, metadata: media::metadata::LibraryMetadata, error: bool) -> ItemResult {
        let (Self::Folder {
            kind,
            size,
            favorite,
            hidden,
            faces,
            ..
        }
        | Self::Vault {
            kind,
            size,
            favorite,
            hidden,
            faces,
            ..
        }) = self;
        processed_result(*kind, *size, *favorite, *hidden, *faces, metadata, error)
    }

    /// The finished result if nothing has to be read, otherwise the item back.
    fn finish_from_cache(mut self, caches: &[cache::SourceCache]) -> Result<ItemResult, Self> {
        let (Self::Folder { kind, .. } | Self::Vault { kind, .. }) = &self;
        if *kind == ItemKind::Video {
            // The EXIF reader supports no video container, so reading a whole
            // movie could never find anything.
            return Ok(self.result(Default::default(), false));
        }
        let Some((key, signature)) = self.identity() else {
            return Err(self);
        };
        match caches[self.source()].get(&key, signature) {
            cache::Lookup::Hit(metadata) => Ok(self.result(metadata, false)),
            cache::Lookup::New => Err(self),
            cache::Lookup::Changed => {
                if let Self::Folder { changed, .. } = &mut self {
                    *changed = true;
                }
                Err(self)
            }
        }
    }

    /// Read the item itself. Failed reads are not saved, so they are retried.
    fn process(self) -> (ItemResult, Option<Update>) {
        let (metadata, error) = match &self {
            Self::Folder { path, changed, .. } => (
                media::metadata::library_metadata(path, *changed).ok(),
                false,
            ),
            Self::Vault { reader, id, .. } => match reader.bytes(id) {
                Ok(bytes) => (Some(media::metadata::library_metadata_bytes(&bytes)), false),
                Err(_) => (None, true),
            },
        };
        let update = metadata
            .as_ref()
            .zip(self.identity())
            .map(|(metadata, (key, signature))| Update {
                source: self.source(),
                key,
                signature,
                metadata: metadata.clone(),
            });
        (self.result(metadata.unwrap_or_default(), error), update)
    }
}

fn processed_result(
    kind: ItemKind,
    size: u64,
    favorite: bool,
    hidden: bool,
    faces: FaceData,
    metadata: media::metadata::LibraryMetadata,
    error: bool,
) -> ItemResult {
    let media::metadata::LibraryMetadata {
        capture_time,
        camera,
        aperture,
        iso,
        focal_length,
    } = metadata;
    ItemResult {
        kind,
        size,
        favorite,
        hidden,
        capture: capture_time,
        camera,
        aperture,
        iso,
        focal_length,
        faces,
        error,
    }
}

struct VaultInput {
    reader: Arc<vault::LibraryReader>,
    items: Vec<VaultItem>,
    face_entries: Vec<(vault::ItemId, vault::catalogue::Embedding)>,
}

struct InputBatch {
    items: Vec<InsightsItem>,
    /// Saved results, indexed by each item's `source`.
    caches: Vec<cache::SourceCache>,
    sources: usize,
    locked_vaults: usize,
    errors: usize,
    face_errors: usize,
}

fn is_video(path: &Path) -> bool {
    path.extension()
        .and_then(|extension| extension.to_str())
        .map(|extension| VIDEO_EXTS.contains(&extension.to_ascii_lowercase().as_str()))
        .unwrap_or(false)
}

fn classify(path: &Path) -> Option<ItemKind> {
    if media::scan::is_supported_image(path) {
        Some(ItemKind::Photo)
    } else if is_video(path) {
        Some(ItemKind::Video)
    } else if media::scan::is_supported_3d(path) {
        Some(ItemKind::Other)
    } else {
        None
    }
}

fn build_inputs(
    folders: Vec<PathBuf>,
    favorites: std::collections::BTreeSet<String>,
    hidden: std::collections::BTreeSet<String>,
    vaults: Vec<VaultInput>,
    locked_vaults: usize,
    cache_root: Option<PathBuf>,
) -> InputBatch {
    let cache_root = cache_root.as_deref();
    let mut batch = InputBatch {
        items: Vec::new(),
        caches: Vec::new(),
        sources: 0,
        locked_vaults,
        errors: 0,
        face_errors: 0,
    };
    let mut folder_signatures = std::collections::HashMap::new();
    for folder in folders {
        let Ok(entries) = std::fs::read_dir(&folder) else {
            batch.errors += 1;
            continue;
        };
        batch.sources += 1;
        let source = batch.caches.len();
        let mut saved = cache::SourceCache::folder(cache_root, &folder);
        let mut present = std::collections::HashSet::new();
        for entry in entries.flatten() {
            let path = entry.path();
            if !path.is_file() {
                continue;
            }
            let Some(kind) = classify(&path) else {
                continue;
            };
            let Ok(metadata) = entry.metadata() else {
                batch.errors += 1;
                continue;
            };
            let key = inspector_preferences::path_key(&path);
            let signature = faces::scan::file_signature(&path);
            if kind == ItemKind::Photo
                && let Some(signature) = signature
            {
                folder_signatures.insert(key.clone(), signature);
            }
            present.insert(key.clone());
            let favorite = inspector_preferences::path_set_contains(&favorites, &path);
            let hidden = inspector_preferences::path_set_contains(&hidden, &path);
            batch.items.push(InsightsItem::Folder {
                source,
                path,
                key,
                signature,
                changed: false,
                size: metadata.len(),
                kind,
                favorite,
                hidden,
                faces: if kind == ItemKind::Photo {
                    FaceData::Unscanned
                } else {
                    FaceData::NotApplicable
                },
            });
        }
        saved.retain(&present);
        batch.caches.push(saved);
    }

    let mark_folder_faces_unavailable = |items: &mut Vec<InsightsItem>| {
        for item in items {
            if let InsightsItem::Folder {
                kind: ItemKind::Photo,
                faces,
                ..
            } = item
            {
                *faces = FaceData::Unavailable;
            }
        }
    };
    match faces::index::FaceIndex::open_default_read_only() {
        Ok(Some(index)) => match index.insights_for_paths(&folder_signatures) {
            Ok(folder_faces) => {
                for item in &mut batch.items {
                    if let InsightsItem::Folder {
                        key,
                        kind: ItemKind::Photo,
                        faces,
                        ..
                    } = item
                    {
                        *faces = match folder_faces.get(key) {
                            Some(insight) if insight.current => FaceData::Scanned(insight.faces),
                            Some(_) => FaceData::Stale,
                            None => FaceData::Unscanned,
                        };
                    }
                }
            }
            Err(_) => {
                batch.face_errors += 1;
                mark_folder_faces_unavailable(&mut batch.items);
            }
        },
        Ok(None) => {}
        Err(_) => {
            batch.face_errors += 1;
            mark_folder_faces_unavailable(&mut batch.items);
        }
    }

    for vault in vaults {
        batch.sources += 1;
        let VaultInput {
            reader,
            items,
            face_entries,
        } = vault;
        let source = batch.caches.len();
        let mut saved = cache::SourceCache::vault(cache_root, reader.clone());
        saved.retain(&items.iter().map(|item| cache::item_key(&item.id)).collect());
        let face_counts =
            saved.update_faces(|cached| faces::vault::face_counts(&reader, &face_entries, cached));
        batch.caches.push(saved);
        let face_counts = match face_counts {
            Ok(counts) => Some(counts),
            Err(_) => {
                batch.face_errors += 1;
                None
            }
        };
        for item in items {
            let kind = classify(Path::new(&item.name)).unwrap_or(ItemKind::Other);
            let faces = if kind != ItemKind::Photo {
                FaceData::NotApplicable
            } else {
                match &face_counts {
                    Some(counts) => counts
                        .get(&item.id)
                        .map_or(FaceData::Unscanned, |count| FaceData::Scanned(*count)),
                    None => FaceData::Unavailable,
                }
            };
            batch.items.push(InsightsItem::Vault {
                source,
                reader: reader.clone(),
                id: item.id,
                size: item.size,
                kind,
                favorite: item.starred,
                hidden: item.hidden,
                faces,
            });
        }
    }
    batch
}

/// Finish everything that is already saved, leaving only items to read.
fn split_cached(
    items: Vec<InsightsItem>,
    caches: &[cache::SourceCache],
) -> (Vec<ItemResult>, Vec<InsightsItem>) {
    let mut results = Vec::with_capacity(items.len());
    let mut unread = Vec::new();
    for item in items {
        match item.finish_from_cache(caches) {
            Ok(result) => results.push(result),
            Err(item) => unread.push(item),
        }
    }
    (results, unread)
}

fn save_updates(caches: &mut [cache::SourceCache], updates: Vec<Update>) {
    for update in updates {
        caches[update.source].insert(update.key, update.signature, &update.metadata);
    }
    for cache in caches {
        cache.save();
    }
}

impl Stats {
    fn record(&mut self, result: ItemResult) {
        self.total_items += 1;
        self.bytes = self.bytes.saturating_add(result.size);
        match result.kind {
            ItemKind::Photo => self.photos += 1,
            ItemKind::Video => self.videos += 1,
            ItemKind::Other => self.other += 1,
        }
        self.favorites += usize::from(result.favorite);
        self.hidden += usize::from(result.hidden);
        self.errors += usize::from(result.error);
        if let Some(camera) = result.camera {
            *self.cameras.entry(camera).or_default() += 1;
        }
        if result.kind == ItemKind::Photo {
            if let Some(aperture) = result.aperture {
                *self
                    .apertures
                    .entry(aperture_bucket(aperture).to_string())
                    .or_default() += 1;
            }
            if let Some(iso) = result.iso {
                *self.isos.entry(iso_bucket(iso).to_string()).or_default() += 1;
            }
            if let Some(focal_length) = result.focal_length {
                *self
                    .focal_lengths
                    .entry(focal_length_bucket(focal_length).to_string())
                    .or_default() += 1;
            }
            match result.faces {
                FaceData::Scanned(count) => {
                    self.faces_scanned += 1;
                    self.faces_max = self.faces_max.max(count);
                    *self.face_counts.entry(count).or_default() += 1;
                    if count == 0 {
                        self.faces_without += 1;
                    } else {
                        self.faces_with += 1;
                    }
                }
                FaceData::Unscanned => self.faces_unscanned += 1,
                FaceData::Stale => self.faces_stale += 1,
                FaceData::Unavailable => self.faces_unavailable += 1,
                FaceData::NotApplicable => {}
            }
        }
        let Some(capture) = result.capture else {
            self.missing_capture_time += 1;
            return;
        };
        self.with_capture_time += 1;
        self.first_capture = Some(
            self.first_capture
                .map_or(capture, |current| current.min(capture)),
        );
        self.last_capture = Some(
            self.last_capture
                .map_or(capture, |current| current.max(capture)),
        );
        if result.kind == ItemKind::Photo {
            self.photos_with_capture_time += 1;
            self.hours[capture.hour() as usize] += 1;
            self.weekdays[capture.weekday().num_days_from_monday() as usize] += 1;
            *self
                .months
                .entry((capture.year(), capture.month()))
                .or_default() += 1;
            *self.years.entry(capture.year()).or_default() += 1;
            *self
                .photo_month_days
                .entry((capture.month(), capture.day(), capture.year()))
                .or_default() += 1;
        }
    }
}

fn aperture_bucket(value: f64) -> &'static str {
    if value <= 2.0 {
        "≤f/2.0"
    } else if value <= 2.8 {
        "f/2.1–2.8"
    } else if value <= 4.0 {
        "f/2.9–4.0"
    } else if value <= 5.6 {
        "f/4.1–5.6"
    } else if value <= 8.0 {
        "f/5.7–8.0"
    } else {
        ">f/8.0"
    }
}

fn iso_bucket(value: u32) -> &'static str {
    match value {
        0..=99 => "ISO <100",
        100..=200 => "ISO 100–200",
        201..=400 => "ISO 201–400",
        401..=800 => "ISO 401–800",
        801..=1600 => "ISO 801–1600",
        1601..=3200 => "ISO 1601–3200",
        _ => "ISO >3200",
    }
}

fn focal_length_bucket(value: f64) -> &'static str {
    if value <= 24.0 {
        "Wide (≤24mm)"
    } else if value <= 50.0 {
        "Standard (>24–50mm)"
    } else if value <= 200.0 {
        "Telephoto (>50–200mm)"
    } else {
        "Super telephoto (>200mm)"
    }
}

fn peak_index(values: &[usize]) -> Option<(usize, usize)> {
    let mut best = None;
    for (index, count) in values.iter().enumerate() {
        if *count > 0 && best.is_none_or(|(_, best_count)| *count > best_count) {
            best = Some((index, *count));
        }
    }
    best
}

fn peak_map<K: Ord + Copy>(values: &BTreeMap<K, usize>) -> Option<(K, usize)> {
    let mut best = None;
    for (key, count) in values {
        if best.is_none_or(|(_, best_count)| *count > best_count) {
            best = Some((*key, *count));
        }
    }
    best
}

fn on_this_day(stats: &Stats, today: NaiveDate) -> Vec<(i32, usize)> {
    (today.year() - 4..=today.year())
        .rev()
        .filter_map(|year| {
            let count = stats
                .photo_month_days
                .get(&(today.month(), today.day(), year))
                .copied()
                .unwrap_or(0);
            (count > 0).then_some((year, count))
        })
        .collect()
}

fn is_current(state: &State, generation: u64) -> bool {
    state.open && state.generation == generation
}

impl PhotosApp {
    pub(super) fn select_insights(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.vault_prompt.is_some() {
            return;
        }
        self.prepare_workspace_navigation(window, cx);
        if self.gallery_open() {
            self.close_viewer(cx);
        }
        self.stop_video();
        self.active_section = ai_browser::Section::Images;
        self.insights.open = true;
        self.clear_insights_hover(cx);
        self.source_selection = TREE_ID.into();
        self.selected = None;
        self.selected_vault_item = None;
        self.meta_cache = None;
        self.meta_created = None;
        self.hovered_name = None;
        self.hovered_pin = None;
        self.rebuild_source_tree(cx);
        self.start_insights_load(cx);
    }

    pub(super) fn close_insights(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.insights.open = false;
        self.clear_insights_hover(cx);
        self.insights.generation = self.insights.generation.wrapping_add(1);
        self.insights.loading = false;
        self.select_source_filter(SourceFilter::All, window, cx);
    }

    fn clear_insights_hover(&mut self, cx: &mut Context<Self>) {
        for chart in self.insights.charts.values() {
            chart.update(cx, |view, _| view.hovered = None);
        }
    }

    fn start_insights_load(&mut self, cx: &mut Context<Self>) {
        let generation = self.insights.generation.wrapping_add(1);
        self.insights.generation = generation;
        self.insights.loading = true;
        self.clear_insights_hover(cx);
        self.insights.done = 0;
        self.insights.total = 0;
        let folders = self.folders.clone();
        let favorites = self.inspector_preferences.favorite_paths.clone();
        let hidden = self.inspector_preferences.hidden_paths.clone();
        let vaults: Vec<_> = self
            .vaults
            .iter()
            .filter_map(|slot| {
                let session = slot.session.as_ref()?;
                Some(VaultInput {
                    reader: session.reader.clone(),
                    items: session.items.all().to_vec(),
                    face_entries: session
                        .library
                        .entries()
                        .iter()
                        .filter_map(|entry| entry.embed.map(|embed| (entry.id, embed)))
                        .collect(),
                })
            })
            .collect();
        let locked_vaults = self.vaults.len() - vaults.len();
        cx.notify();
        cx.spawn(async move |this, cx| {
            let (mut batch, mut results, unread) = cx
                .background_executor()
                .spawn(async move {
                    let mut batch = build_inputs(
                        folders,
                        favorites,
                        hidden,
                        vaults,
                        locked_vaults,
                        cache::default_root(),
                    );
                    let items = std::mem::take(&mut batch.items);
                    let (results, unread) = split_cached(items, &batch.caches);
                    save_updates(&mut batch.caches, Vec::new());
                    (batch, results, unread)
                })
                .await;
            let mut done = results.len();
            let total = done + unread.len();
            this.update(cx, |app, cx| {
                if is_current(&app.insights, generation) {
                    app.insights.done = done;
                    app.insights.total = total;
                    cx.notify();
                }
            })
            .ok();
            let mut updates = Vec::new();
            let mut saved_at = std::time::Instant::now();
            for chunk in unread.chunks(8) {
                let chunk = chunk.to_vec();
                let completed: Vec<_> = cx
                    .background_executor()
                    .spawn(async move { chunk.into_iter().map(InsightsItem::process).collect() })
                    .await;
                done += completed.len();
                for (result, update) in completed {
                    results.push(result);
                    updates.extend(update);
                }
                let keep_going = this
                    .update(cx, |app, cx| {
                        if !is_current(&app.insights, generation) {
                            return false;
                        }
                        app.insights.done = done;
                        cx.notify();
                        true
                    })
                    .unwrap_or(false);
                if !keep_going || saved_at.elapsed() >= SAVE_INTERVAL {
                    let updates = std::mem::take(&mut updates);
                    let mut caches = std::mem::take(&mut batch.caches);
                    batch.caches = cx
                        .background_executor()
                        .spawn(async move {
                            save_updates(&mut caches, updates);
                            caches
                        })
                        .await;
                    saved_at = std::time::Instant::now();
                }
                if !keep_going {
                    return;
                }
            }
            let InputBatch {
                mut caches,
                sources,
                locked_vaults,
                errors,
                face_errors,
                ..
            } = batch;
            if !updates.is_empty() {
                cx.background_executor()
                    .spawn(async move { save_updates(&mut caches, updates) })
                    .detach();
            }
            this.update(cx, |app, cx| {
                if !is_current(&app.insights, generation) {
                    return;
                }
                let mut stats = Stats {
                    sources,
                    locked_vaults,
                    errors,
                    face_errors,
                    ..Stats::default()
                };
                for result in results {
                    stats.record(result);
                }
                app.insights.done = total;
                app.insights.loading = false;
                app.insights.stats = Some(stats);
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn render_insights_content(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> gpui_kit::AnyElement {
        let loading = self.insights.loading;
        let done = self.insights.done;
        let total = self.insights.total;
        let stats = self.insights.stats.clone();
        let body = if let Some(stats) = stats {
            self.render_stats(&stats, window, cx)
        } else if loading {
            render_loading(done, total, cx)
        } else {
            div()
                .size_full()
                .flex()
                .items_center()
                .justify_center()
                .child(
                    Label::new(
                        "No library statistics are available. Choose Refresh to scan open sources.",
                    )
                    .text_sm()
                    .text_color(cx.theme().muted_foreground),
                )
                .into_any_element()
        };
        div()
            .id("insights-scroll")
            .size_full()
            .overflow_y_scroll()
            .p_4()
            .child(body)
            .into_any_element()
    }

    fn render_stats(
        &mut self,
        stats: &Stats,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> gpui_kit::AnyElement {
        let clock_24h = self.display.clock_24h;
        let clock_progress = clock::roll_progress("insights-clock", clock_24h, window, cx);
        let coverage = format!(
            "{} open {} · {} locked {} excluded · {} hidden {} included",
            stats.sources,
            plural(stats.sources, "source", "sources"),
            stats.locked_vaults,
            plural(stats.locked_vaults, "vault", "vaults"),
            stats.hidden,
            plural(stats.hidden, "item", "items")
        );
        let date_range = match (stats.first_capture, stats.last_capture) {
            (Some(first), Some(last)) => format!(
                "Capture dates: {} to {} · {} with EXIF dates · {} missing",
                format_date(first),
                format_date(last),
                item_count(stats.with_capture_time),
                item_count(stats.missing_capture_time)
            ),
            _ => format!(
                "No EXIF capture dates found · {} missing capture time",
                item_count(stats.missing_capture_time)
            ),
        };
        let mut highlights = Vec::new();
        let peak_hour = peak_index(&stats.hours);
        if let Some((hour, count)) = peak_hour {
            highlights.push(format!(
                "Most photos taken at {} · {}",
                format_hour(hour, clock_24h),
                photo_count(count)
            ));
        }
        if let Some((weekday, count)) = peak_index(&stats.weekdays) {
            highlights.push(format!(
                "Most active day: {} · {}",
                weekday_name(weekday),
                photo_count(count)
            ));
        }
        if let Some(((year, month), count)) = peak_map(&stats.months) {
            highlights.push(format!(
                "Most photos taken in {} · {}",
                format_month(year, month),
                photo_count(count)
            ));
        }
        if let Some((year, count)) = peak_map(&stats.years) {
            highlights.push(format!("Peak year: {year} · {}", photo_count(count)));
        }
        let hour_labels: Vec<_> = (0..24).map(|hour| format_hour(hour, clock_24h)).collect();
        let weekday_labels: Vec<_> = (0..7).map(weekday_short).collect();
        let month_labels: Vec<_> = (1..=12)
            .map(|month| month_short(month).to_string())
            .collect();
        let month_values = calendar_months(&stats.months);
        let (year_labels, year_values): (Vec<String>, Vec<usize>) = stats
            .years
            .iter()
            .map(|(year, count)| (year.to_string(), *count))
            .unzip();
        let today = Local::now().date_naive();
        v_flex()
            .w_full()
            .min_w_0()
            .gap_4()
            .child(section_title("Library Overview", cx))
            .child(muted_text(coverage, cx))
            .child(
                h_flex()
                    .w_full()
                    .min_w_0()
                    .flex_wrap()
                    .gap_3()
                    .child(stat_card(
                        "Total Items",
                        format_count(stats.total_items),
                        cx,
                    ))
                    .child(stat_card("Photos", format_count(stats.photos), cx))
                    .child(stat_card("Videos", format_count(stats.videos), cx))
                    .child(stat_card("Favorites", format_count(stats.favorites), cx)),
            )
            .child(muted_text(
                format!(
                    "{} · {} other items · {}",
                    format_size(stats.bytes),
                    item_count(stats.other),
                    date_range
                ),
                cx,
            ))
            .child(section_title("When You Capture", cx))
            .child(
                v_flex()
                    .gap_1()
                    .children(highlights.into_iter().enumerate().map(|(index, text)| {
                        let id = text_id("highlight", &text);
                        if index == 0
                            && clock::is_rolling(clock_progress, clock_24h)
                            && let Some((hour, count)) = peak_hour
                        {
                            return h_flex()
                                .id(id)
                                .aria_label(text)
                                .gap_1()
                                .text_sm()
                                .line_height(px(20.))
                                .text_color(cx.theme().secondary_foreground)
                                .child("Most photos taken at")
                                .child(clock::roll(
                                    [false, true].map(|h24| format_hour(hour, h24)),
                                    clock_progress,
                                    14.,
                                    20.,
                                    clock::Align::Left,
                                    window,
                                ))
                                .child(format!("· {}", photo_count(count)))
                                .into_any_element();
                        }
                        Label::new(text)
                            .id(id)
                            .text_sm()
                            .text_color(cx.theme().secondary_foreground)
                            .into_any_element()
                    })),
            )
            .child(bar_chart(
                "insights-hours",
                "By Hour of Day",
                format!(
                    "{} with EXIF capture times",
                    photo_count(stats.photos_with_capture_time)
                ),
                hour_labels,
                stats.hours.to_vec(),
                &mut self.insights,
                cx,
            ))
            .child(bar_chart(
                "insights-weekdays",
                "By Day of Week",
                "Monday to Sunday · photo EXIF capture dates only".into(),
                weekday_labels,
                stats.weekdays.to_vec(),
                &mut self.insights,
                cx,
            ))
            .child(bar_chart(
                "insights-months",
                "By Month",
                "January to December · photo EXIF capture dates only".into(),
                month_labels,
                month_values.to_vec(),
                &mut self.insights,
                cx,
            ))
            .child(bar_chart(
                "insights-years",
                "By Year",
                "Capture year · photo EXIF capture dates only".into(),
                year_labels,
                year_values,
                &mut self.insights,
                cx,
            ))
            .child(render_on_this_day(stats, today, cx))
            .child(render_photography_style(stats, cx))
            .child(render_cameras_used(stats, cx))
            .child(render_faces(stats, cx))
            .child(muted_text(
                format!(
                    "{} unreadable · Atmospheric categories are not estimated without location and sunrise/sunset data.",
                    item_count(stats.errors)
                ),
                cx,
            ))
            .into_any_element()
    }
}

pub(super) fn render_workspace(
    app: &mut PhotosApp,
    sources: impl IntoElement,
    window: &mut Window,
    cx: &mut Context<PhotosApp>,
) -> gpui_kit::AnyElement {
    let loading = app.insights.loading;
    let top_bar = h_flex()
        .w_full()
        .items_center()
        .gap_2()
        .px_3()
        .py_2()
        .border_b_1()
        .border_color(cx.theme().border)
        .child(Icon::new(gpui_kit::assets::IconName::ChartColumnBig).with_size(px(20.)))
        .child(
            Label::new("Insights")
                .flex_1()
                .min_w_0()
                .text_lg()
                .font_weight(gpui_kit::FontWeight::SEMIBOLD),
        )
        .child(
            Button::new("insights-refresh")
                .outline()
                .small()
                .icon(Icon::new(IconName::LoaderCircle))
                .label(if loading { "Refreshing…" } else { "Refresh" })
                .disabled(loading)
                .on_click(cx.listener(|app, _, _, cx| app.start_insights_load(cx))),
        );
    let content = app.render_insights_content(window, cx);
    let main = v_flex().size_full().bg(cx.theme().background);
    #[cfg(target_os = "macos")]
    let main = main.child(app.app_title_bar(window, cx));
    let main = main.child(top_bar).child(
        div().relative().w_full().flex_1().min_h_0().child(
            h_flex().size_full().items_stretch().child(sources).child(
                div()
                    .flex_1()
                    .min_w_0()
                    .min_h_0()
                    .overflow_hidden()
                    .child(content),
            ),
        ),
    );
    app.render_shell(main, window, cx)
}

fn render_loading(done: usize, total: usize, cx: &mut Context<PhotosApp>) -> gpui_kit::AnyElement {
    let fraction = if total == 0 {
        0.
    } else {
        (done as f32 / total as f32).clamp(0., 1.)
    };
    let percent = (fraction * 100.).floor() as u32;
    v_flex()
        .size_full()
        .items_center()
        .justify_center()
        .gap_3()
        .child(Icon::new(IconName::LoaderCircle).with_size(px(28.)))
        .child(
            Label::new("Loading library insights…")
                .text_lg()
                .font_weight(gpui_kit::FontWeight::SEMIBOLD),
        )
        .child(muted_text(
            if total == 0 {
                "Scanning open sources…".into()
            } else {
                format!(
                    "{} / {} · {}%",
                    format_count(done),
                    item_count(total),
                    percent
                )
            },
            cx,
        ))
        .child(
            div()
                .w(px(280.))
                .h(px(6.))
                .rounded(px(3.))
                .bg(cx.theme().border)
                .child(
                    div()
                        .w(px(280. * fraction))
                        .h_full()
                        .rounded(px(3.))
                        .bg(cx.theme().blue),
                ),
        )
        .into_any_element()
}

fn section_title(text: &str, cx: &App) -> gpui_kit::AnyElement {
    Label::new(text)
        .id(text_id("section", text))
        .text_lg()
        .font_weight(gpui_kit::FontWeight::SEMIBOLD)
        .text_color(cx.theme().foreground)
        .into_any_element()
}

fn muted_text(text: String, cx: &App) -> gpui_kit::AnyElement {
    let id = text_id("muted", &text);
    Label::new(text)
        .id(id)
        .text_xs()
        .text_color(cx.theme().muted_foreground)
        .into_any_element()
}

fn stat_card(label: &str, value: String, cx: &mut Context<PhotosApp>) -> gpui_kit::AnyElement {
    v_flex()
        .id(format!("insights-stat-{label}"))
        .aria_label(format!("{label}: {value}"))
        .flex_1()
        .min_w(px(150.))
        .p_4()
        .gap_1()
        .rounded(px(10.))
        .border_1()
        .border_color(cx.theme().border)
        .bg(cx.theme().background)
        .child(
            Label::new(value)
                .text_2xl()
                .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                .text_color(cx.theme().blue),
        )
        .child(
            Label::new(label)
                .text_sm()
                .text_color(cx.theme().muted_foreground),
        )
        .into_any_element()
}

// A separate view entity keeps hover notifications inside one chart instead of
// repainting the whole app and making unrelated bars appear to flicker.
pub(super) struct ChartView {
    id: String,
    title: String,
    subtitle: String,
    labels: Vec<String>,
    values: Vec<usize>,
    hovered: Option<usize>,
}

fn bar_chart(
    id: &str,
    title: &str,
    subtitle: String,
    labels: Vec<String>,
    values: Vec<usize>,
    insights: &mut State,
    cx: &mut Context<PhotosApp>,
) -> Entity<ChartView> {
    if let Some(chart) = insights.charts.get(id) {
        let chart = chart.clone();
        let changed = {
            let view = chart.read(cx);
            view.title != title
                || view.subtitle != subtitle
                || view.labels != labels
                || view.values != values
        };
        if changed {
            chart.update(cx, |view, _| {
                view.title = title.to_string();
                view.subtitle = subtitle;
                view.labels = labels;
                view.values = values;
                view.hovered = None;
            });
        }
        return chart;
    }
    let chart = cx.new(move |_| ChartView {
        id: id.to_string(),
        title: title.to_string(),
        subtitle,
        labels,
        values,
        hovered: None,
    });
    insights.charts.insert(id.to_string(), chart.clone());
    chart
}

impl ChartView {
    fn set_hover(&mut self, index: usize, cx: &mut Context<Self>) {
        if self.hovered != Some(index) {
            self.hovered = Some(index);
            cx.notify();
        }
    }

    fn clear_hover(&mut self, cx: &mut Context<Self>) {
        if self.hovered.take().is_some() {
            cx.notify();
        }
    }
}

impl Render for ChartView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let id = self.id.clone();
        let max = self.values.iter().copied().max().unwrap_or(0);
        let label_step = label_step(&id, self.labels.len());
        // Hour labels roll when the clock format changes; other charts never do.
        let is_hours = id == "insights-hours";
        let clock_24h = is_hours && self.labels.first().is_some_and(|label| label.contains(':'));
        let clock_progress = clock::roll_progress("chart-clock", clock_24h, window, cx);
        let rolling = is_hours && clock::is_rolling(clock_progress, clock_24h);
        let empty = self.labels.is_empty();
        let columns = self
            .labels
            .clone()
            .into_iter()
            .zip(self.values.clone())
            .enumerate()
            .map(|(index, (label, value))| {
                let height = bar_height(value, max);
                let opacity = gpui_kit::base::transition(
                    format!("insights-bar-opacity:{id}:{index}"),
                    bar_opacity(self.hovered, index),
                    gpui_kit::base::Transition::new(Duration::from_millis(120))
                        .ease(ease_in_out_cubic),
                    window,
                    cx,
                );
                // Reserve the bubble's space in every column so showing it never
                // changes bar geometry while the pointer moves between columns.
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .justify_end()
                    .items_center()
                    .gap_1()
                    .id(format!("{id}-{label}"))
                    .aria_label(format!("{label}: {}", photo_count(value)))
                    // Select the new bar directly instead of pairing column exit
                    // and entry events, which can clear and redim in separate frames.
                    .on_mouse_move(
                        cx.listener(move |view, _: &gpui_kit::MouseMoveEvent, _, cx| {
                            view.set_hover(index, cx);
                        }),
                    )
                    .child(
                        div()
                            .px_2()
                            .py_1()
                            .rounded(px(8.))
                            .border_1()
                            .border_color(cx.theme().border)
                            .bg(cx.theme().secondary)
                            .shadow_sm()
                            .whitespace_nowrap()
                            .opacity(if self.hovered == Some(index) { 1. } else { 0. })
                            .child(
                                v_flex()
                                    .items_center()
                                    .gap_0()
                                    .child(
                                        Label::new(label.clone())
                                            .text_size(px(9.))
                                            .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                                            .text_color(cx.theme().secondary_foreground)
                                            .whitespace_nowrap(),
                                    )
                                    .child(
                                        Label::new(photo_count(value))
                                            .text_size(px(8.5))
                                            .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                                            .text_color(cx.theme().blue)
                                            .whitespace_nowrap(),
                                    ),
                            ),
                    )
                    .child(
                        div()
                            .w_full()
                            .max_w(px(38.))
                            .h(px(height))
                            .flex_shrink_0()
                            .rounded(px(3.))
                            .bg(cx.theme().blue)
                            .opacity(opacity),
                    )
                    .child(if rolling && index % label_step == 0 {
                        clock::roll(
                            [false, true].map(|h24| format_hour(index, h24)),
                            clock_progress,
                            9.,
                            20.,
                            clock::Align::Center,
                            window,
                        )
                        .text_color(cx.theme().muted_foreground)
                        .into_any_element()
                    } else if index % label_step == 0 {
                        Label::new(label)
                            .text_size(px(9.))
                            .text_color(cx.theme().muted_foreground)
                            .whitespace_nowrap()
                            .into_any_element()
                    } else {
                        div().h(px(20.)).flex_shrink_0().into_any_element()
                    })
                    .into_any_element()
            })
            .collect::<Vec<_>>();
        v_flex()
            .id(id.clone())
            .w_full()
            .min_w_0()
            .gap_2()
            .child(section_title(&self.title, cx))
            .child(muted_text(self.subtitle.clone(), cx))
            .child(if empty {
                muted_text("No EXIF capture dates available".into(), cx)
            } else {
                v_flex()
                    .id(format!("{id}-plot"))
                    .w_full()
                    .min_w_0()
                    // Fits the hover bubble, the tallest bar and its label.
                    .h(px(236.))
                    .p_3()
                    .rounded(px(8.))
                    .border_1()
                    .border_color(cx.theme().border)
                    .on_hover(cx.listener(|view, hovered: &bool, _, cx| {
                        if !*hovered {
                            view.clear_hover(cx);
                        }
                    }))
                    .child(
                        h_flex()
                            .w_full()
                            .min_w_0()
                            .h_full()
                            .items_end()
                            .gap_1()
                            .children(columns),
                    )
                    .into_any_element()
            })
            .into_any_element()
    }
}

fn render_on_this_day(stats: &Stats, today: NaiveDate, cx: &App) -> gpui_kit::AnyElement {
    let first_year = today.year() - 4;
    let last_year = today.year();
    let month = month_name(today.month() as usize);
    let entries = on_this_day(stats, today);
    let rows = if entries.is_empty() {
        muted_text(
            format!(
                "No photos on {month} {} in {first_year}–{last_year}",
                today.day()
            ),
            cx,
        )
    } else {
        v_flex()
            .gap_1()
            .children(entries.into_iter().map(|(year, count)| {
                h_flex()
                    .id(format!("insights-on-this-day-{year}"))
                    .w_full()
                    .items_center()
                    .justify_start()
                    .gap_1()
                    .aria_label(format!("{year}: {}", photo_count(count)))
                    .child(
                        Label::new(format!("{year}:"))
                            .text_sm()
                            .text_color(cx.theme().secondary_foreground),
                    )
                    .child(
                        Label::new(photo_count(count))
                            .text_sm()
                            .font_weight(gpui_kit::FontWeight::MEDIUM)
                            .text_color(cx.theme().blue),
                    )
                    .into_any_element()
            }))
            .into_any_element()
    };
    v_flex()
        .id("insights-on-this-day")
        .w_full()
        .gap_2()
        .child(
            h_flex()
                .items_center()
                .gap_2()
                .child(Icon::new(gpui_kit::assets::IconName::CalendarDays).with_size(px(18.)))
                .child(section_title(
                    &format!("On This Day ({month} {})", today.day()),
                    cx,
                )),
        )
        .child(muted_text(
            format!("{first_year}–{last_year} · EXIF capture dates only"),
            cx,
        ))
        .child(rows)
        .into_any_element()
}

fn named_section(title: &str, icon: gpui_kit::assets::IconName, cx: &App) -> gpui_kit::AnyElement {
    h_flex()
        .items_center()
        .gap_2()
        .child(Icon::new(icon).with_size(px(18.)))
        .child(section_title(title, cx))
        .into_any_element()
}

fn ranked_entries(map: &BTreeMap<String, usize>) -> Vec<(&str, usize)> {
    let mut entries: Vec<_> = map
        .iter()
        .map(|(label, count)| (label.as_str(), *count))
        .collect();
    entries.sort_by(|(label_a, count_a), (label_b, count_b)| {
        count_b.cmp(count_a).then_with(|| label_a.cmp(label_b))
    });
    entries
}

fn style_row(label: &str, entry: Option<(&str, usize)>, cx: &App) -> gpui_kit::AnyElement {
    let value = entry.map_or_else(
        || "No EXIF data".to_string(),
        |(label, count)| format!("{label} ({})", photo_count(count)),
    );
    h_flex()
        .id(text_id("insights-style-row", label))
        .w_full()
        .min_w_0()
        .items_start()
        .gap_3()
        .child(
            Label::new(label.to_string())
                .w(px(180.))
                .flex_shrink_0()
                .text_sm()
                .text_color(cx.theme().muted_foreground),
        )
        .child(
            Label::new(value)
                .flex_1()
                .min_w_0()
                .text_sm()
                .font_weight(gpui_kit::FontWeight::MEDIUM)
                .text_color(cx.theme().foreground),
        )
        .into_any_element()
}

fn render_photography_style(stats: &Stats, cx: &App) -> gpui_kit::AnyElement {
    let aperture_total: usize = stats.apertures.values().sum();
    let iso_total: usize = stats.isos.values().sum();
    let focal_total: usize = stats.focal_lengths.values().sum();
    let apertures = ranked_entries(&stats.apertures);
    let isos = ranked_entries(&stats.isos);
    let focal_lengths = ranked_entries(&stats.focal_lengths);
    v_flex()
        .id("insights-photography-style")
        .w_full()
        .min_w_0()
        .gap_2()
        .child(named_section(
            "Photography Style",
            gpui_kit::assets::IconName::Aperture,
            cx,
        ))
        .child(muted_text(
            format!(
                "EXIF only · missing: {} aperture · {} ISO · {} focal length",
                format_count(stats.photos.saturating_sub(aperture_total)),
                format_count(stats.photos.saturating_sub(iso_total)),
                format_count(stats.photos.saturating_sub(focal_total))
            ),
            cx,
        ))
        .child(style_row(
            "Favorite Aperture:",
            apertures.first().copied(),
            cx,
        ))
        .child(style_row("Common ISO:", isos.first().copied(), cx))
        .child(style_row(
            "Preferred Focal Length:",
            focal_lengths.first().copied(),
            cx,
        ))
        .into_any_element()
}

fn ranked_row(
    rank: usize,
    label: &str,
    count: String,
    id: String,
    cx: &App,
) -> gpui_kit::AnyElement {
    h_flex()
        .id(id)
        .w_full()
        .min_w_0()
        .items_center()
        .justify_start()
        .gap_2()
        .overflow_hidden()
        .aria_label(format!("#{rank} {label}: {count}"))
        .child(
            Label::new(format!("#{rank}"))
                .w(px(28.))
                .flex_shrink_0()
                .text_sm()
                .text_color(cx.theme().muted_foreground),
        )
        .child(
            Label::new(label.to_string())
                .max_w(px(420.))
                .truncate()
                .text_sm()
                .font_weight(gpui_kit::FontWeight::MEDIUM)
                .text_color(cx.theme().foreground),
        )
        .child(
            Label::new(count)
                .flex_shrink_0()
                .text_sm()
                .text_color(cx.theme().secondary_foreground),
        )
        .into_any_element()
}

fn render_cameras_used(stats: &Stats, cx: &App) -> gpui_kit::AnyElement {
    let entries = ranked_entries(&stats.cameras);
    let known: usize = stats.cameras.values().sum();
    let rows =
        if entries.is_empty() {
            muted_text("No camera EXIF data available".into(), cx)
        } else {
            v_flex()
                .gap_1()
                .children(entries.into_iter().take(5).enumerate().map(
                    |(index, (camera, count))| {
                        ranked_row(
                            index + 1,
                            camera,
                            item_count(count),
                            format!("insights-camera-{}", index + 1),
                            cx,
                        )
                    },
                ))
                .into_any_element()
        };
    v_flex()
        .id("insights-cameras-used")
        .w_full()
        .min_w_0()
        .gap_2()
        .child(named_section(
            "Cameras Used",
            gpui_kit::assets::IconName::Camera,
            cx,
        ))
        .child(muted_text(
            format!(
                "{} with camera EXIF · {} missing · top five by item count",
                item_count(known),
                item_count(stats.total_items.saturating_sub(known))
            ),
            cx,
        ))
        .child(rows)
        .into_any_element()
}

fn face_stat_card(label: &str, value: String, cx: &App) -> gpui_kit::AnyElement {
    let id = match label {
        "Items With Faces" => "insights-face-with",
        "Items Without Faces" => "insights-face-without",
        _ => "insights-face-max",
    };
    v_flex()
        .id(id)
        .flex_1()
        .min_w(px(170.))
        .items_center()
        .p_4()
        .gap_1()
        .rounded(px(10.))
        .border_1()
        .border_color(cx.theme().border)
        .bg(cx.theme().background)
        .child(
            Label::new(value)
                .text_3xl()
                .text_center()
                .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                .text_color(cx.theme().blue),
        )
        .child(
            Label::new(label.to_string())
                .text_sm()
                .text_center()
                .text_color(cx.theme().secondary_foreground),
        )
        .into_any_element()
}

fn render_faces(stats: &Stats, cx: &App) -> gpui_kit::AnyElement {
    let mut common: Vec<(usize, usize)> = stats
        .face_counts
        .iter()
        .filter(|(faces, _)| **faces > 0)
        .map(|(faces, count)| (*faces, *count))
        .collect();
    common.sort_by(|(faces_a, count_a), (faces_b, count_b)| {
        count_b.cmp(count_a).then_with(|| faces_a.cmp(faces_b))
    });
    let rows = if common.is_empty() {
        muted_text(
            if stats.faces_scanned == 0 {
                "No current face scans. Scan open sources in People.".into()
            } else {
                "No faces detected in current scans.".into()
            },
            cx,
        )
    } else {
        v_flex()
            .gap_1()
            .children(
                common
                    .into_iter()
                    .take(5)
                    .enumerate()
                    .map(|(index, (faces, count))| {
                        let label =
                            format!("{} {}", format_count(faces), plural(faces, "face", "faces"));
                        ranked_row(
                            index + 1,
                            &label,
                            item_count(count),
                            format!("insights-face-count-{faces}"),
                            cx,
                        )
                    }),
            )
            .into_any_element()
    };
    v_flex()
        .id("insights-faces")
        .w_full()
        .min_w_0()
        .gap_2()
        .child(named_section(
            "Faces",
            gpui_kit::assets::IconName::ScanFace,
            cx,
        ))
        .child(muted_text(
            format!(
                "{} scanned · {} not scanned · {} stale · {} unavailable · {} index errors",
                item_count(stats.faces_scanned),
                item_count(stats.faces_unscanned),
                item_count(stats.faces_stale),
                item_count(stats.faces_unavailable),
                stats.face_errors
            ),
            cx,
        ))
        .child(muted_text(
            "Cards cover current scans of photos only · scan open sources in People".into(),
            cx,
        ))
        .child(
            h_flex()
                .w_full()
                .min_w_0()
                .flex_wrap()
                .gap_3()
                .child(face_stat_card(
                    "Items With Faces",
                    format_count(stats.faces_with),
                    cx,
                ))
                .child(face_stat_card(
                    "Items Without Faces",
                    format_count(stats.faces_without),
                    cx,
                ))
                .child(face_stat_card(
                    "Maximum Faces in Any Item",
                    format_count(stats.faces_max),
                    cx,
                )),
        )
        .child(
            Label::new("Most Common Face Counts")
                .id("insights-common-face-counts")
                .text_sm()
                .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                .text_color(cx.theme().foreground),
        )
        .child(rows)
        .into_any_element()
}

fn bar_opacity(hovered: Option<usize>, index: usize) -> f32 {
    match hovered {
        Some(active_index) if active_index != index => 0.25,
        _ => 1.0,
    }
}

fn calendar_months(months: &BTreeMap<(i32, u32), usize>) -> [usize; 12] {
    let mut totals = [0; 12];
    for ((_, month), count) in months {
        if (1..=12).contains(month) {
            totals[*month as usize - 1] += count;
        }
    }
    totals
}

fn label_step(id: &str, label_count: usize) -> usize {
    if id == "insights-years" && label_count > 12 {
        label_count.div_ceil(12)
    } else if id == "insights-hours" {
        // "10 AM" or "10:00" is wider than an hour's column in a small window.
        3
    } else {
        1
    }
}

fn bar_height(value: usize, max: usize) -> f32 {
    if max == 0 || value == 0 {
        2.
    } else {
        (value as f32 / max as f32 * 132.).clamp(2., 132.)
    }
}

fn text_id(prefix: &str, text: &str) -> String {
    let mut hasher = DefaultHasher::new();
    text.hash(&mut hasher);
    format!("{prefix}-{:x}", hasher.finish())
}

fn format_count(count: usize) -> String {
    if count < 1000 {
        return count.to_string();
    }
    format!("{},{:03}", format_count(count / 1000), count % 1000)
}

fn item_count(count: usize) -> String {
    format!("{} {}", format_count(count), plural(count, "item", "items"))
}

fn photo_count(count: usize) -> String {
    format!(
        "{} {}",
        format_count(count),
        plural(count, "photo", "photos")
    )
}

fn plural<'a>(count: usize, singular: &'a str, plural: &'a str) -> &'a str {
    if count == 1 { singular } else { plural }
}

fn format_date(date: NaiveDateTime) -> String {
    format!(
        "{} {} {}",
        date.day(),
        month_short(date.month() as usize),
        date.year()
    )
}

fn format_month(year: i32, month: u32) -> String {
    format!("{} {year}", month_name(month as usize))
}

fn weekday_name(weekday: usize) -> &'static str {
    [
        "Monday",
        "Tuesday",
        "Wednesday",
        "Thursday",
        "Friday",
        "Saturday",
        "Sunday",
    ]
    .get(weekday)
    .copied()
    .unwrap_or("Unknown")
}

fn weekday_short(weekday: usize) -> String {
    match weekday {
        0 => "Mon",
        1 => "Tue",
        2 => "Wed",
        3 => "Thu",
        4 => "Fri",
        5 => "Sat",
        6 => "Sun",
        _ => "?",
    }
    .into()
}

fn month_short(month: usize) -> &'static str {
    [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ]
    .get(month.saturating_sub(1))
    .copied()
    .unwrap_or("?")
}

fn month_name(month: usize) -> &'static str {
    [
        "January",
        "February",
        "March",
        "April",
        "May",
        "June",
        "July",
        "August",
        "September",
        "October",
        "November",
        "December",
    ]
    .get(month.saturating_sub(1))
    .copied()
    .unwrap_or("Unknown")
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::NaiveDate;
    use std::sync::atomic::AtomicBool;

    fn capture(year: i32, month: u32, day: u32, hour: u32) -> NaiveDateTime {
        NaiveDate::from_ymd_opt(year, month, day)
            .unwrap()
            .and_hms_opt(hour, 0, 0)
            .unwrap()
    }

    fn result(
        kind: ItemKind,
        date: Option<NaiveDateTime>,
        favorite: bool,
        hidden: bool,
    ) -> ItemResult {
        ItemResult {
            kind,
            size: 100,
            favorite,
            hidden,
            capture: date,
            camera: None,
            aperture: None,
            iso: None,
            focal_length: None,
            faces: FaceData::NotApplicable,
            error: false,
        }
    }

    #[test]
    fn capture_time_reads_real_exif_fixture() {
        let bytes = include_bytes!("../assets/guide/provenance/examples/06-camera-exif.jpg");
        let parsed = media::metadata::library_metadata_bytes(bytes).capture_time;
        assert_eq!(parsed, Some(capture(2026, 12, 16, 10)));
    }

    #[test]
    fn stats_aggregate_counts_favorites_hidden_and_peaks() {
        let mut stats = Stats::default();
        stats.record(result(
            ItemKind::Photo,
            Some(capture(2026, 12, 16, 10)),
            true,
            false,
        ));
        stats.record(result(
            ItemKind::Photo,
            Some(capture(2026, 12, 16, 10)),
            false,
            true,
        ));
        stats.record(result(
            ItemKind::Video,
            Some(capture(2025, 7, 1, 22)),
            true,
            false,
        ));
        stats.record(result(ItemKind::Other, None, false, false));
        assert_eq!(stats.total_items, 4);
        assert_eq!(stats.photos, 2);
        assert_eq!(stats.videos, 1);
        assert_eq!(stats.other, 1);
        assert_eq!(stats.favorites, 2);
        assert_eq!(stats.hidden, 1);
        assert_eq!(stats.bytes, 400);
        assert_eq!(stats.with_capture_time, 3);
        assert_eq!(stats.photos_with_capture_time, 2);
        assert_eq!(stats.missing_capture_time, 1);
        assert_eq!(stats.hours[10], 2);
        assert_eq!(stats.hours[22], 0);
        assert_eq!(stats.weekdays[1], 0);
        assert!(!stats.months.contains_key(&(2025, 7)));
        assert!(!stats.years.contains_key(&2025));
        assert_eq!(peak_index(&stats.hours), Some((10, 2)));
        assert_eq!(peak_index(&stats.weekdays), Some((2, 2)));
        assert_eq!(peak_map(&stats.months), Some(((2026, 12), 2)));
        assert_eq!(peak_map(&stats.years), Some((2026, 2)));
    }

    #[test]
    fn photography_style_and_cameras_use_metadata_before_capture_filtering() {
        let mut stats = Stats::default();
        for (aperture, iso, focal_length, camera) in [
            (2.8, 100, 24.0, "Sample Camera X1"),
            (2.0, 200, 20.0, "Sample Camera X1"),
            (8.0, 400, 85.0, "Other Camera"),
        ] {
            let mut item = result(ItemKind::Photo, None, false, false);
            item.aperture = Some(aperture);
            item.iso = Some(iso);
            item.focal_length = Some(focal_length);
            item.camera = Some(camera.into());
            stats.record(item);
        }
        let mut video = result(ItemKind::Video, None, false, false);
        video.aperture = Some(2.8);
        video.iso = Some(100);
        video.focal_length = Some(24.0);
        video.camera = Some("Video Camera".into());
        video.faces = FaceData::Scanned(99);
        stats.record(video);

        assert_eq!(stats.apertures["f/2.1–2.8"], 1);
        assert_eq!(stats.apertures["≤f/2.0"], 1);
        assert_eq!(stats.apertures["f/5.7–8.0"], 1);
        assert_eq!(stats.apertures.values().sum::<usize>(), 3);
        assert_eq!(stats.isos["ISO 100–200"], 2);
        assert_eq!(stats.isos["ISO 201–400"], 1);
        assert_eq!(stats.focal_lengths["Wide (≤24mm)"], 2);
        assert_eq!(stats.focal_lengths["Telephoto (>50–200mm)"], 1);
        assert_eq!(stats.cameras["Sample Camera X1"], 2);
        assert_eq!(stats.cameras["Video Camera"], 1);
        assert_eq!(
            ranked_entries(&stats.cameras).first(),
            Some(&("Sample Camera X1", 2))
        );
        assert_eq!(
            stats.faces_scanned, 0,
            "video face data is not a photo scan"
        );
        assert_eq!(aperture_bucket(2.0), "≤f/2.0");
        assert_eq!(aperture_bucket(2.8), "f/2.1–2.8");
        assert_eq!(iso_bucket(200), "ISO 100–200");
        assert_eq!(iso_bucket(201), "ISO 201–400");
        assert_eq!(focal_length_bucket(24.0), "Wide (≤24mm)");
        assert_eq!(focal_length_bucket(50.0), "Standard (>24–50mm)");
    }

    #[test]
    fn face_stats_separate_zero_unscanned_stale_and_unavailable() {
        let mut stats = Stats::default();
        for faces in [
            FaceData::Scanned(0),
            FaceData::Scanned(2),
            FaceData::Scanned(2),
            FaceData::Unscanned,
            FaceData::Stale,
            FaceData::Unavailable,
        ] {
            let mut item = result(ItemKind::Photo, None, false, false);
            item.faces = faces;
            stats.record(item);
        }
        let mut video = result(ItemKind::Video, None, false, false);
        video.faces = FaceData::Scanned(99);
        stats.record(video);

        assert_eq!(stats.faces_scanned, 3);
        assert_eq!(stats.faces_with, 2);
        assert_eq!(stats.faces_without, 1);
        assert_eq!(stats.faces_unscanned, 1);
        assert_eq!(stats.faces_stale, 1);
        assert_eq!(stats.faces_unavailable, 1);
        assert_eq!(stats.faces_max, 2);
        assert_eq!(stats.face_counts[&0], 1);
        assert_eq!(stats.face_counts[&2], 2);
        assert_eq!(stats.face_counts.values().sum::<usize>(), 3);
    }

    #[test]
    fn inputs_cover_multiple_folders_and_preferences() {
        let temp = tempfile::tempdir().unwrap();
        let first = temp.path().join("first");
        let second = temp.path().join("second");
        std::fs::create_dir(&first).unwrap();
        std::fs::create_dir(&second).unwrap();
        let photo = first.join("camera.jpg");
        let movie = first.join("movie.mp4");
        let model = second.join("model.3mf");
        std::fs::write(
            &photo,
            include_bytes!("../assets/guide/provenance/examples/06-camera-exif.jpg"),
        )
        .unwrap();
        std::fs::write(&movie, b"video").unwrap();
        std::fs::write(&model, b"model").unwrap();
        std::fs::write(second.join("notes.txt"), b"ignored").unwrap();
        let favorites = std::collections::BTreeSet::from([inspector_preferences::path_key(&photo)]);
        let hidden = std::collections::BTreeSet::from([inspector_preferences::path_key(&movie)]);
        let batch = build_inputs(vec![first, second], favorites, hidden, Vec::new(), 2, None);
        assert_eq!(batch.sources, 2);
        assert_eq!(batch.locked_vaults, 2);
        assert_eq!(batch.errors, 0);
        assert_eq!(batch.items.len(), 3);
        assert!(batch.items.iter().any(|item| matches!(
            item,
            InsightsItem::Folder {
                kind: ItemKind::Photo,
                favorite: true,
                ..
            }
        )));
        assert!(batch.items.iter().any(|item| matches!(
            item,
            InsightsItem::Folder {
                kind: ItemKind::Video,
                hidden: true,
                ..
            }
        )));
        assert!(batch.items.iter().any(|item| matches!(
            item,
            InsightsItem::Folder {
                kind: ItemKind::Other,
                ..
            }
        )));
    }

    #[test]
    fn media_classification_separates_photos_videos_and_other() {
        assert_eq!(classify(Path::new("photo.JPG")), Some(ItemKind::Photo));
        assert_eq!(classify(Path::new("movie.mp4")), Some(ItemKind::Video));
        assert_eq!(classify(Path::new("model.3mf")), Some(ItemKind::Other));
        assert_eq!(classify(Path::new("notes.txt")), None);
    }

    #[test]
    fn on_this_day_filters_photo_anniversaries_to_five_years() {
        let mut stats = Stats::default();
        for (year, kind, count) in [
            (2026, ItemKind::Photo, 2),
            (2025, ItemKind::Video, 4),
            (2024, ItemKind::Photo, 1),
            (2022, ItemKind::Photo, 3),
            (2021, ItemKind::Photo, 5),
        ] {
            for _ in 0..count {
                stats.record(result(kind, Some(capture(year, 12, 24, 10)), false, false));
            }
        }
        for _ in 0..7 {
            stats.record(result(
                ItemKind::Photo,
                Some(capture(2026, 12, 23, 10)),
                false,
                false,
            ));
        }
        let today = NaiveDate::from_ymd_opt(2026, 12, 24).unwrap();
        assert_eq!(
            on_this_day(&stats, today),
            [(2026, 2), (2024, 1), (2022, 3)]
        );
        assert!(on_this_day(&stats, NaiveDate::from_ymd_opt(2026, 12, 25).unwrap()).is_empty());
    }

    #[test]
    fn calendar_months_and_year_labels_are_readable() {
        let months = BTreeMap::from([((2025, 7), 2), ((2026, 7), 3), ((2026, 12), 4)]);
        let totals = calendar_months(&months);
        assert_eq!(totals[6], 5);
        assert_eq!(totals[11], 4);
        assert_eq!(totals.iter().sum::<usize>(), 9);
        assert_eq!(label_step("insights-years", 24), 2);
        assert_eq!(label_step("insights-years", 12), 1);
        assert_eq!(label_step("insights-hours", 24), 3);
    }

    #[test]
    fn hover_focus_dims_only_siblings_in_the_same_chart() {
        let hovered = Some(1);
        assert_eq!(bar_opacity(hovered, 1), 1.0);
        assert_eq!(bar_opacity(hovered, 0), 0.25);
        assert_eq!(bar_opacity(hovered, 2), 0.25);
        assert_eq!(bar_opacity(None, 0), 1.0);
        assert_eq!(photo_count(1), "1 photo");
        assert_eq!(photo_count(3), "3 photos");
    }

    #[test]
    fn chart_heights_are_bounded() {
        assert_eq!(bar_height(0, 0), 2.);
        assert_eq!(bar_height(5, 10), 66.);
        assert_eq!(bar_height(20, 10), 132.);
    }

    #[test]
    fn stale_generations_are_rejected() {
        let state = State {
            open: true,
            generation: 2,
            ..State::default()
        };
        assert!(is_current(&state, 2));
        assert!(!is_current(&state, 1));
        assert!(!is_current(
            &State {
                open: false,
                generation: 2,
                ..State::default()
            },
            2
        ));
    }

    #[test]
    fn vault_items_use_the_unlocked_reader_and_stars() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("insights.pvlib");
        let mut library = vault::Library::create_with(
            &path,
            "test",
            vault::crypto::KdfParams {
                m_cost: 8,
                t_cost: 1,
                ..Default::default()
            },
            false,
        )
        .unwrap();
        let bytes = include_bytes!("../assets/guide/provenance/examples/06-camera-exif.jpg");
        let cancel = AtomicBool::new(false);
        let mut writer = library.import_writer().unwrap();
        let imported = writer
            .import("camera.jpg".into(), 0, bytes.to_vec(), |_| None, &cancel)
            .unwrap()
            .unwrap();
        library.accept_import(&library.reader().unwrap(), imported);
        let id = library
            .entries()
            .iter()
            .find(|entry| entry.name == "camera.jpg")
            .unwrap()
            .id;
        library.set_star(&id, true).unwrap();
        let item = InsightsItem::Vault {
            source: 0,
            reader: Arc::new(library.reader().unwrap()),
            id,
            size: bytes.len() as u64,
            kind: ItemKind::Photo,
            favorite: true,
            hidden: false,
            faces: FaceData::Unscanned,
        };
        let (result, update) = item.process();
        assert!(update.is_some());
        assert!(!result.error);
        assert!(result.favorite);
        assert_eq!(result.capture, Some(capture(2026, 12, 16, 10)));
        assert_eq!(result.camera.as_deref(), Some("Sample Camera X1"));
        assert_eq!(result.aperture, Some(2.8));
        assert_eq!(result.iso, Some(100));
        assert_eq!(result.focal_length, Some(50.0));
    }

    #[test]
    fn vault_face_bundles_and_exif_flow_through_insights() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("insights-faces.pvlib");
        let mut library = vault::Library::create_with(
            &path,
            "test",
            vault::crypto::KdfParams {
                m_cost: 8,
                t_cost: 1,
                ..Default::default()
            },
            false,
        )
        .unwrap();
        let bytes = include_bytes!("../assets/guide/provenance/examples/06-camera-exif.jpg");
        let with_faces = library.add("with-faces.jpg", 0, bytes).unwrap();
        let mut other_bytes = bytes.to_vec();
        other_bytes.push(b'\n');
        let without_faces = library.add("without-faces.jpg", 0, &other_bytes).unwrap();
        let reader = Arc::new(library.reader().unwrap());
        let record = |x| faces::vault::VaultFaceRecord {
            bbox: [x, 0.0, 10.0, 10.0],
            score: 0.9,
            person_id: 7,
            label: None,
            embedding: {
                let mut embedding = vec![0.0; faces::EMBEDDING_DIM];
                embedding[0] = 1.0;
                embedding
            },
            crop_jpeg: Vec::new(),
        };
        faces::vault::persist_item(
            &mut library,
            reader.as_ref(),
            with_faces,
            &[record(1.0), record(20.0)],
        )
        .unwrap();
        faces::vault::persist_item(&mut library, reader.as_ref(), without_faces, &[]).unwrap();
        let face_entries: Vec<_> = library
            .entries()
            .iter()
            .filter_map(|entry| entry.embed.map(|embed| (entry.id, embed)))
            .collect();
        let batch = build_inputs(
            Vec::new(),
            Default::default(),
            Default::default(),
            vec![VaultInput {
                reader: reader.clone(),
                items: vault_items(&library),
                face_entries,
            }],
            0,
            None,
        );
        assert_eq!(batch.face_errors, 0);
        assert_eq!(batch.sources, 1);
        assert_eq!(batch.items.len(), 2);
        let mut stats = Stats {
            sources: batch.sources,
            ..Stats::default()
        };
        for item in batch.items {
            stats.record(item.process().0);
        }
        assert_eq!(stats.total_items, 2);
        assert_eq!(stats.faces_scanned, 2);
        assert_eq!(stats.faces_with, 1);
        assert_eq!(stats.faces_without, 1);
        assert_eq!(stats.faces_unscanned, 0);
        assert_eq!(stats.faces_max, 2);
        assert_eq!(stats.face_counts[&0], 1);
        assert_eq!(stats.face_counts[&2], 1);
        assert_eq!(stats.cameras["Sample Camera X1"], 2);
        assert_eq!(stats.apertures["f/2.1–2.8"], 2);
        assert_eq!(stats.isos["ISO 100–200"], 2);
        assert_eq!(stats.focal_lengths["Standard (>24–50mm)"], 2);
    }

    const CAMERA_JPEG: &[u8] =
        include_bytes!("../assets/guide/provenance/examples/06-camera-exif.jpg");

    fn camera(name: &str) -> media::metadata::LibraryMetadata {
        media::metadata::LibraryMetadata {
            capture_time: Some(capture(2024, 2, 29, 23)),
            camera: Some(name.into()),
            aperture: Some(2.8),
            iso: Some(400),
            focal_length: Some(23.45),
        }
    }

    fn folder_visit(
        root: &Path,
        folder: &Path,
    ) -> (Vec<ItemResult>, Vec<InsightsItem>, Vec<cache::SourceCache>) {
        let mut batch = build_inputs(
            vec![folder.to_path_buf()],
            Default::default(),
            Default::default(),
            Vec::new(),
            0,
            Some(root.to_path_buf()),
        );
        let (results, unread) = split_cached(std::mem::take(&mut batch.items), &batch.caches);
        save_updates(&mut batch.caches, Vec::new());
        (results, unread, batch.caches)
    }

    /// Save made-up results, so a later match proves the file was not read.
    fn save_as(caches: &mut [cache::SourceCache], unread: &[InsightsItem], name: &str) {
        let updates = unread
            .iter()
            .map(|item| {
                let (key, signature) = item.identity().unwrap();
                Update {
                    source: item.source(),
                    key,
                    signature,
                    metadata: camera(name),
                }
            })
            .collect();
        save_updates(caches, updates);
    }

    #[test]
    fn folder_visits_read_only_new_and_changed_files() {
        let temp = tempfile::tempdir().unwrap();
        let (root, folder) = (temp.path().join("cache"), temp.path().join("photos"));
        std::fs::create_dir(&folder).unwrap();
        for name in ["a.jpg", "b.jpg", "movie.mp4"] {
            std::fs::write(folder.join(name), b"first").unwrap();
        }
        // Movies are finished without being read at all.
        let (results, unread, mut caches) = folder_visit(&root, &folder);
        assert_eq!((results.len(), unread.len()), (1, 2));
        assert_eq!(results[0].kind, ItemKind::Video);
        save_as(&mut caches, &unread, "First");

        let (results, unread, _) = folder_visit(&root, &folder);
        assert_eq!((results.len(), unread.len()), (3, 0));
        let photo = results
            .iter()
            .find(|result| result.kind == ItemKind::Photo)
            .unwrap();
        assert_eq!(photo.camera.as_deref(), Some("First"));
        assert_eq!(photo.capture, Some(capture(2024, 2, 29, 23)));
        assert_eq!((photo.aperture, photo.iso), (Some(2.8), Some(400)));
        assert_eq!(photo.focal_length, Some(23.45));

        // An older replacement counts as a change, and a new file is read.
        std::fs::write(folder.join("a.jpg"), b"second version").unwrap();
        std::fs::File::options()
            .write(true)
            .open(folder.join("a.jpg"))
            .unwrap()
            .set_modified(std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_000_000_000))
            .unwrap();
        std::fs::write(folder.join("c.jpg"), b"new").unwrap();
        let (_, unread, mut caches) = folder_visit(&root, &folder);
        let mut reads: Vec<_> = unread
            .iter()
            .map(|item| match item {
                InsightsItem::Folder { path, changed, .. } => (
                    path.file_name().unwrap().to_str().unwrap().to_string(),
                    *changed,
                ),
                InsightsItem::Vault { .. } => unreachable!(),
            })
            .collect();
        reads.sort();
        assert_eq!(reads, [("a.jpg".into(), true), ("c.jpg".into(), false)]);
        save_as(&mut caches, &unread, "Second");

        // A removed file leaves the totals and the saved results.
        std::fs::remove_file(folder.join("b.jpg")).unwrap();
        let (results, unread, _) = folder_visit(&root, &folder);
        assert_eq!((results.len(), unread.len()), (3, 0));
        assert!(!results.iter().any(|r| r.camera.as_deref() == Some("First")));
        std::fs::write(folder.join("b.jpg"), b"first").unwrap();
        assert_eq!(folder_visit(&root, &folder).1.len(), 1);
    }

    #[test]
    fn an_unmounted_folder_or_damaged_cache_is_harmless() {
        let temp = tempfile::tempdir().unwrap();
        let (root, folder) = (temp.path().join("cache"), temp.path().join("photos"));
        std::fs::create_dir(&folder).unwrap();
        std::fs::write(folder.join("a.jpg"), b"first").unwrap();
        let (_, unread, mut caches) = folder_visit(&root, &folder);
        save_as(&mut caches, &unread, "First");
        let away = temp.path().join("away");
        std::fs::rename(&folder, &away).unwrap();
        std::fs::create_dir(&folder).unwrap();
        assert!(folder_visit(&root, &folder).0.is_empty());
        std::fs::remove_dir(&folder).unwrap();
        std::fs::rename(&away, &folder).unwrap();
        assert!(folder_visit(&root, &folder).1.is_empty());

        let file = std::fs::read_dir(&root).unwrap().next().unwrap().unwrap();
        std::fs::write(file.path(), b"{ damaged").unwrap();
        assert_eq!(folder_visit(&root, &folder).1.len(), 1);
    }

    fn face_record() -> faces::vault::VaultFaceRecord {
        let mut embedding = vec![0.0; faces::EMBEDDING_DIM];
        embedding[0] = 1.0;
        faces::vault::VaultFaceRecord {
            bbox: [0.0, 0.0, 10.0, 10.0],
            score: 0.9,
            person_id: 7,
            label: None,
            embedding,
            crop_jpeg: Vec::new(),
        }
    }

    #[test]
    fn vault_results_are_reused_and_unreadable_without_the_vault() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().join("cache");
        let create = |name: &str| {
            vault::Library::create_with(
                &temp.path().join(name),
                "test",
                vault::crypto::KdfParams {
                    m_cost: 8,
                    t_cost: 1,
                    ..Default::default()
                },
                false,
            )
            .unwrap()
        };
        let mut library = create("one.pvlib");
        let first = library.add("first.jpg", 0, CAMERA_JPEG).unwrap();
        let mut other = CAMERA_JPEG.to_vec();
        other.push(b'\n');
        library.add("second.jpg", 0, &other).unwrap();
        let reader = library.reader().unwrap();
        faces::vault::persist_item(&mut library, &reader, first, &[face_record()]).unwrap();

        // Returns the number of items read and the finished statistics.
        let visit = |library: &vault::Library| {
            let mut batch = build_inputs(
                Vec::new(),
                Default::default(),
                Default::default(),
                vec![VaultInput {
                    reader: Arc::new(library.reader().unwrap()),
                    items: vault_items(library),
                    face_entries: library
                        .entries()
                        .iter()
                        .filter_map(|entry| entry.embed.map(|embed| (entry.id, embed)))
                        .collect(),
                }],
                0,
                Some(root.clone()),
            );
            assert_eq!(batch.face_errors, 0);
            let (results, unread) = split_cached(std::mem::take(&mut batch.items), &batch.caches);
            let read = unread.len();
            let mut stats = Stats::default();
            let mut updates = Vec::new();
            for result in results {
                stats.record(result);
            }
            for (result, update) in unread.into_iter().map(InsightsItem::process) {
                stats.record(result);
                updates.extend(update);
            }
            save_updates(&mut batch.caches, updates);
            (read, stats)
        };
        let summary = |stats: &Stats| {
            (
                (stats.total_items, stats.bytes, stats.favorites),
                (stats.first_capture, stats.hours, stats.months.clone()),
                (stats.cameras.clone(), stats.apertures.clone()),
                (stats.isos.clone(), stats.focal_lengths.clone()),
                (stats.faces_with, stats.faces_unscanned, stats.faces_max),
            )
        };

        let (read, fresh) = visit(&library);
        assert_eq!((read, fresh.faces_max, fresh.faces_unscanned), (2, 1, 1));
        let (read, cached) = visit(&library);
        assert_eq!(read, 0);
        assert_eq!(summary(&cached), summary(&fresh));

        // Nothing identifying is on disk, in the contents or the file name.
        let file = std::fs::read_dir(&root).unwrap().next().unwrap().unwrap();
        let sealed = std::fs::read(file.path()).unwrap();
        for text in ["Sample Camera", "camera", "items", "version"] {
            assert!(!sealed.windows(text.len()).any(|w| w == text.as_bytes()));
        }
        let stranger = create("two.pvlib").reader().unwrap();
        assert!(stranger.open_sidecar(&sealed).is_err());
        assert_ne!(stranger.sidecar_name(), reader.sidecar_name());

        // Favorites and faces are current even though no photo is reread.
        library.set_star(&first, true).unwrap();
        let two = [face_record(), face_record()];
        faces::vault::persist_item(&mut library, &reader, first, &two).unwrap();
        let (read, stats) = visit(&library);
        assert_eq!((read, stats.favorites, stats.faces_max), (0, 1, 2));

        // Password changes and compaction keep the saved photo details.
        library.change_password("new password").unwrap();
        library.compact().unwrap();
        let (read, stats) = visit(&library);
        assert_eq!((read, stats.favorites, stats.faces_max), (0, 1, 2));

        // Only a new photo is read; a damaged file costs one full rescan.
        other.push(b'\n');
        library.add("third.jpg", 0, &other).unwrap();
        assert_eq!(visit(&library).0, 1);
        let mut damaged = std::fs::read(file.path()).unwrap();
        *damaged.last_mut().unwrap() ^= 1;
        std::fs::write(file.path(), damaged).unwrap();
        assert_eq!(visit(&library).0, 3);
        assert_eq!(visit(&library).0, 0);
    }
}
