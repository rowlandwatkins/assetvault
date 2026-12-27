//! A session queues paths, never batches of decrypted originals. Each background
//! task finishes one item before the next may start, even across additional drops.
#[cfg(test)]
mod tests;
use super::*;
use crate::activity::MlState;
use std::{
    collections::VecDeque,
    io::Read,
    sync::atomic::{AtomicBool, Ordering::Relaxed},
};

// The existing vault format still encrypts a whole original at a time.
const MAX_ORIGINAL: u64 = 512 * 1024 * 1024;

pub(super) struct Batch {
    pending: VecDeque<PathBuf>,
    cancel: Arc<AtomicBool>,
    pub(super) processed: usize,
    pub(super) total: usize,
}
impl Batch {
    fn extend(&mut self, paths: Vec<PathBuf>) {
        self.pending.extend(paths);
        self.total = self.total.max(self.processed + self.pending.len());
    }

    fn record_progress(&mut self, processed: usize, total: usize) {
        self.processed = processed;
        self.total = total.max(processed + self.pending.len());
    }
}

impl Drop for Batch {
    fn drop(&mut self) {
        self.cancel.store(true, Relaxed);
    }
}

#[derive(Default)]
struct Counts {
    added: usize,
    duplicates: usize,
    unreadable: usize,
    oversized: usize,
    missing_thumb: usize,
    write_error: bool,
}
impl Counts {
    fn processed(&self) -> usize {
        self.added
            + self.duplicates
            + self.unreadable
            + self.oversized
            + usize::from(self.write_error)
    }
    fn detail(&self, total: usize) -> String {
        let mut text = format!("{}/{total} · {} added", self.processed(), self.added);
        for (n, label) in [
            (self.duplicates, "duplicates"),
            (self.unreadable, "unreadable or changed"),
            (self.oversized, "over 512 MiB"),
            (self.missing_thumb, "without thumbnail"),
        ] {
            if n > 0 {
                text.push_str(&format!(" · {n} {label}"));
            }
        }
        if self.write_error {
            text.push_str(" · Write failed; import stopped");
        }
        text
    }
    fn state(&self, stopped: bool) -> MlState {
        if stopped && !self.write_error {
            return MlState::Cancelled;
        }
        if self.write_error || self.unreadable + self.oversized > 0 {
            return if self.added > 0 {
                MlState::Partial
            } else {
                MlState::Failed
            };
        }
        MlState::Completed
    }
}

struct Source {
    name: String,
    mtime: u64,
    bytes: Vec<u8>,
}
#[derive(Debug, PartialEq)]
enum Skip {
    Unreadable,
    Oversized,
    Cancelled,
}
impl From<std::io::Error> for Skip {
    fn from(_: std::io::Error) -> Self {
        Self::Unreadable
    }
}

fn read_source(path: &Path, cancel: &AtomicBool) -> Result<Source, Skip> {
    if cancel.load(Relaxed) {
        return Err(Skip::Cancelled);
    }
    let mut file = fsutil::open_nofollow_read(path)?;
    let before = file.metadata()?;
    if !before.is_file() {
        return Err(Skip::Unreadable);
    }
    if before.len() > MAX_ORIGINAL {
        return Err(Skip::Oversized);
    }
    let id = fsutil::file_id_of_file(&file)?;
    let mut bytes = Vec::with_capacity(before.len() as usize);
    let mut buffer = vec![0; 256 * 1024];
    while (bytes.len() as u64) < before.len() {
        if cancel.load(Relaxed) {
            return Err(Skip::Cancelled);
        }
        let n = file.read(&mut buffer)?;
        if n == 0 || bytes.len() as u64 + n as u64 > before.len() {
            return Err(Skip::Unreadable);
        }
        bytes.extend_from_slice(&buffer[..n]);
    }
    if cancel.load(Relaxed) {
        return Err(Skip::Cancelled);
    }
    if !fsutil::same_file_state(
        &before,
        id,
        &path.symlink_metadata()?,
        fsutil::file_id_of_path(path)?,
    ) {
        return Err(Skip::Unreadable);
    }
    let name = path
        .file_name()
        .ok_or(Skip::Unreadable)?
        .to_string_lossy()
        .into_owned();
    let mtime = before
        .modified()
        .ok()
        .and_then(|v| v.duration_since(std::time::UNIX_EPOCH).ok())
        .map_or(0, |v| v.as_secs());
    Ok(Source { name, mtime, bytes })
}

fn import_one(
    writer: &mut vault::ImportWriter,
    path: &Path,
    cancel: &AtomicBool,
    counts: &mut Counts,
) -> Option<vault::Imported> {
    let source = match read_source(path, cancel) {
        Ok(item) => item,
        Err(reason) => {
            match reason {
                Skip::Unreadable => counts.unreadable += 1,
                Skip::Oversized => counts.oversized += 1,
                Skip::Cancelled => {}
            }
            return None;
        }
    };
    let mut missing = false;
    match writer.import(
        source.name,
        source.mtime,
        source.bytes,
        |bytes| {
            let thumb = media::thumb::import_thumb(path, bytes);
            missing = thumb.is_none();
            thumb
        },
        cancel,
    ) {
        Ok(Some(item)) => {
            counts.added += 1;
            counts.missing_thumb += usize::from(missing);
            Some(item)
        }
        Ok(None) => {
            if !cancel.load(Relaxed) {
                counts.duplicates += 1;
            }
            None
        }
        Err(_) => {
            counts.write_error = true;
            None
        }
    }
}

impl PhotosApp {
    pub(super) fn add_paths_to_vault(
        &mut self,
        index: usize,
        paths: Vec<PathBuf>,
        cx: &mut Context<Self>,
    ) {
        if paths.is_empty() {
            return;
        }
        self.drop_hover = false;
        let Some(session) = self.vaults.get_mut(index).and_then(|s| s.session.as_mut()) else {
            return;
        };
        if let Some(batch) = &mut session.import {
            if batch.cancel.load(Relaxed) {
                let job = self.activity.start_import(paths.len(), Arc::default());
                self.activity.ml_finish(
                    job,
                    MlState::Failed,
                    "Previous import stopping · retry after it finishes",
                );
            } else {
                batch.extend(paths);
            }
            cx.notify();
            return;
        }
        let session_id = session.search.entity_id();
        let cancel = Arc::new(AtomicBool::new(false));
        let job = self.activity.start_import(paths.len(), cancel.clone());
        let Ok(mut writer) = session.library.import_writer() else {
            self.activity
                .ml_finish(job, MlState::Failed, "Cannot initialise vault writer");
            cx.notify();
            return;
        };
        let mut total = paths.len();
        let mut pending = VecDeque::from(paths);
        let mut path = pending.pop_front().expect("non-empty selection");
        session.import = Some(Batch {
            pending,
            cancel: cancel.clone(),
            processed: 0,
            total,
        });
        cx.notify();
        cx.spawn(async move |this, cx| {
            let mut counts = Counts::default();
            let mut refreshed = 0;
            let mut last_refresh = std::time::Instant::now();
            loop {
                let flag = cancel.clone();
                let result = cx
                    .background_executor()
                    .spawn(async move {
                        let committed = import_one(&mut writer, &path, &flag, &mut counts);
                        (writer, counts, committed)
                    })
                    .await;
                writer = result.0;
                counts = result.1;
                let next = this
                    .update(cx, |app, cx| {
                        let Some(index) = app.vault_session_index(session_id) else {
                            app.ml_finish(
                                job,
                                MlState::Cancelled,
                                format!("Vault closed · {} added", counts.added),
                            );
                            cx.notify();
                            return None;
                        };
                        let session = app.vaults[index].session.as_mut()?;
                        if let Some(item) = result.2 {
                            session.library.accept_import(&session.reader, item);
                        }
                        let batch = session.import.as_mut()?;
                        batch.record_progress(counts.processed(), total);
                        total = batch.total;
                        let stopping = cancel.load(Relaxed);
                        if !stopping
                            && !counts.write_error
                            && let Some(next) = batch.pending.pop_front()
                        {
                            // Show the first committed file immediately. Throttle grid sorting
                            // independently from per-item progress on large drops.
                            if counts.added > refreshed
                                && (refreshed == 0 || last_refresh.elapsed().as_millis() >= 500)
                            {
                                app.refresh_imported_vault(index);
                                refreshed = counts.added;
                                last_refresh = std::time::Instant::now();
                            }
                            app.ml_work_start(job, 1);
                            app.ml_progress(
                                job,
                                Some(total as u64),
                                counts.added as u64,
                                (counts.unreadable
                                    + counts.oversized
                                    + usize::from(counts.write_error))
                                    as u64,
                                counts.duplicates as u64,
                            );
                            app.ml_update(job, counts.detail(total));
                            cx.notify();
                            return Some(next);
                        }
                        session.import = None;
                        app.ml_progress(
                            job,
                            Some(total as u64),
                            counts.added as u64,
                            (counts.unreadable + counts.oversized + usize::from(counts.write_error))
                                as u64,
                            counts.duplicates as u64,
                        );
                        let state = counts.state(stopping);
                        app.ml_finish(job, state, counts.detail(total));
                        if counts.added > refreshed {
                            app.refresh_imported_vault(index);
                        }
                        if counts.added > 0 {
                            app.kick_vault_ai_scan(index, cx);
                            app.start_vault_date_scan(index, cx);
                        }
                        cx.notify();
                        None
                    })
                    .ok()
                    .flatten();
                let Some(next) = next else {
                    break;
                };
                path = next;
            }
        })
        .detach();
    }

    fn refresh_imported_vault(&mut self, index: usize) {
        let Some(session) = self.vaults[index].session.as_mut() else {
            return;
        };
        let selected = self
            .selected_vault_item
            .and_then(|i| session.items.get(i))
            .map(|item| item.id);
        session.items.replace(vault_items(&session.library));
        if self.current_vault == Some(index)
            && let Some(id) = selected
            && let Some(i) = session.items.position(id)
        {
            self.selected_vault_item = Some(i);
            if self.vault_viewer.is_some() {
                self.vault_viewer = Some((index, i));
            }
        }
        session.overview = overview::Overview::from_items(
            session
                .items
                .all()
                .iter()
                .map(|i| (i.name.as_str(), i.size)),
        );
        for item in session.items.all() {
            if let (Some(ai), Some(gps)) = (
                session.ai_flags.get(&item.id),
                session.locations.get(&item.id),
            ) {
                session.overview.record(*ai, gps.is_some());
            }
        }
    }
}
