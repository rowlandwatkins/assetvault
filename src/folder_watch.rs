//! Keeps the open folder up to date: files added, changed, renamed or removed
//! on disk appear without re-opening it. Vaults are not watched.
use super::*;
use futures::{FutureExt as _, StreamExt as _, channel::mpsc};
use media::scan::{MediaFile, find_scanned_file};
use notify::Watcher as _;
use std::path::Path;

/// Wait for this much quiet, so copying many files causes few refreshes...
const QUIET: Duration = Duration::from_millis(500);
/// ...but show progress during a long copy.
const MAX_WAIT: Duration = Duration::from_secs(3);

type Changes = mpsc::UnboundedReceiver<()>;

/// The watch ends when the returned watcher is dropped.
fn watch(dir: &Path) -> notify::Result<(notify::RecommendedWatcher, Changes)> {
    let (send, changes) = mpsc::unbounded();
    let mut watcher = notify::recommended_watcher(move |event| {
        if is_relevant(&event) {
            let _ = send.unbounded_send(());
        }
    })?;
    watcher.watch(dir, notify::RecursiveMode::NonRecursive)?;
    Ok((watcher, changes))
}

fn is_relevant(event: &notify::Result<notify::Event>) -> bool {
    match event {
        // Reading photos for thumbnails must not trigger another refresh.
        Ok(event) if event.kind.is_access() => false,
        Ok(event) => {
            event.need_rescan()
                || event
                    .paths
                    .iter()
                    .any(|path| media::scan::is_supported_media(path))
        }
        // Events may have been lost, so look again.
        Err(_) => true,
    }
}

struct Difference {
    /// Files that are new or have different contents.
    changed: Vec<PathBuf>,
    removed: Vec<PathBuf>,
}

/// Both lists are in the order `scan_dir_shallow` returns.
fn difference(old: &[MediaFile], new: &[MediaFile]) -> Difference {
    Difference {
        changed: new
            .iter()
            .filter(|file| {
                find_scanned_file(old, &file.path)
                    .is_none_or(|old| old.size != file.size || old.mtime != file.mtime)
            })
            .map(|file| file.path.clone())
            .collect(),
        removed: old
            .iter()
            .filter(|file| find_scanned_file(new, &file.path).is_none())
            .map(|file| file.path.clone())
            .collect(),
    }
}

impl PhotosApp {
    /// Watch `dir` until another folder is loaded.
    pub(super) fn watch_folder(&mut self, dir: PathBuf, cx: &mut Context<Self>) {
        let generation = self.scan_generation;
        self.folder_watch = Some(cx.spawn(async move |this, cx| {
            let folder = dir.clone();
            // Off the UI thread: a slow network volume may take a while.
            let watch = cx
                .background_executor()
                .spawn(async move { watch(&folder) });
            let (_watcher, mut changes) = match watch.await {
                Ok(watch) => watch,
                Err(error) => {
                    eprintln!("Could not watch the open folder for changes: {error}");
                    return;
                }
            };
            while changes.next().await.is_some() {
                let mut deadline = cx.background_executor().timer(MAX_WAIT).fuse();
                loop {
                    let mut quiet = cx.background_executor().timer(QUIET).fuse();
                    futures::select_biased! {
                        _ = deadline => break,
                        _ = quiet => break,
                        change = changes.next() => if change.is_none() { return },
                    }
                }
                // The first scan may still be running; compare with its result.
                while this
                    .read_with(cx, |app, _| {
                        app.scanning && app.scan_generation == generation
                    })
                    .unwrap_or(false)
                {
                    cx.background_executor().timer(QUIET).await;
                }
                let Ok(Some((old, hidden))) = this.read_with(cx, |app, _| {
                    // Returning from a vault loads the folder again.
                    (app.scan_generation == generation && app.current_vault.is_none()).then(|| {
                        (
                            app.all_files.clone(),
                            app.inspector_preferences.hidden_paths.clone(),
                        )
                    })
                }) else {
                    continue;
                };
                let folder = dir.clone();
                let scan = cx.background_executor().spawn(async move {
                    // An unplugged drive is not the same as an emptied folder.
                    std::fs::read_dir(&folder).ok()?;
                    let files = media::scan::scan_dir_shallow(&folder);
                    let difference = difference(&old, &files);
                    if difference.changed.is_empty() && difference.removed.is_empty() {
                        return None;
                    }
                    let mut stale_images = Vec::new();
                    for path in &difference.changed {
                        stale_images.push(path.clone());
                        stale_images.extend(media::cache::forget(path));
                    }
                    media::cache::save_startup_folder(&folder, &files, |path| {
                        !hidden.is_empty()
                            && inspector_preferences::path_set_contains(&hidden, path)
                    });
                    Some((files, difference, stale_images))
                });
                let Some((files, difference, stale_images)) = scan.await else {
                    continue;
                };
                this.update(cx, |app, cx| {
                    if app.scan_generation == generation && app.current_vault.is_none() {
                        app.refresh_folder(&dir, files, difference, stale_images, cx);
                    }
                })
                .ok();
            }
        }));
    }

    /// Apply a new listing of the open folder, keeping the selection, scroll
    /// position and every thumbnail that is still valid.
    fn refresh_folder(
        &mut self,
        dir: &Path,
        files: Vec<MediaFile>,
        difference: Difference,
        stale_images: Vec<PathBuf>,
        cx: &mut Context<Self>,
    ) {
        for path in stale_images {
            gpui_kit::ImageSource::from(path).remove_asset(cx);
        }
        for path in difference.changed.iter().chain(&difference.removed) {
            self.thumb_ready.remove(path);
            self.startup_images.remove(path);
            self.ai_cache.remove(path);
            self.location_cache.remove(path);
            self.hdr_cache.remove(path);
            self.capture_dates
                .remove(&inspector_preferences::path_key(path));
        }
        let path_at = |index: Option<usize>| {
            index.and_then(|index| Some(self.files.get(index)?.path.clone()))
        };
        let (selected, viewed) = (path_at(self.selected), path_at(self.viewer));
        if selected
            .as_ref()
            .is_some_and(|path| difference.changed.contains(path))
        {
            self.meta_cache = None;
            self.meta_created = None;
        }
        self.folder_overview =
            overview::Overview::from_items(files.iter().map(|file| (file.name(), file.size)));
        self.all_files = files.clone();
        self.apply_filter();
        let index_of = |path: PathBuf| self.files.iter().position(|file| file.path == path);
        let new_selected = selected.and_then(index_of);
        if new_selected.is_none() {
            self.meta_cache = None;
            self.meta_created = None;
        }
        self.selected = new_selected;
        if let Some(path) = viewed {
            match self.files.iter().position(|file| file.path == path) {
                Some(index) => {
                    self.viewer = Some(index);
                    self.ensure_preview(cx);
                }
                None => self.close_viewer(cx),
            }
        }
        self.start_processing(cx);
        self.start_folder_date_scan(dir.to_path_buf(), files, cx);
        self.people.loaded_folder = None;
        self.people.pending_folder = None;
        self.ensure_people_loaded(cx);
        self.rebuild_source_tree(cx);
        cx.notify();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc::RecvTimeoutError;

    fn file(name: &str, size: u64) -> MediaFile {
        MediaFile {
            path: name.into(),
            size,
            mtime: std::time::UNIX_EPOCH,
        }
    }

    #[test]
    fn difference_finds_added_changed_and_removed_files() {
        let old = [file("d.jpg", 1), file("b.jpg", 1), file("a.jpg", 1)];
        let new = [file("c.jpg", 1), file("b.jpg", 2), file("a.jpg", 1)];
        let result = difference(&old, &new);
        assert_eq!(result.changed, [PathBuf::from("c.jpg"), "b.jpg".into()]);
        assert_eq!(result.removed, [PathBuf::from("d.jpg")]);
        let same = difference(&old, &old);
        assert!(same.changed.is_empty() && same.removed.is_empty());
    }

    #[test]
    fn watch_reports_photo_changes_but_not_reads_or_other_files() {
        let dir = tempfile::tempdir().unwrap();
        let photo = dir.path().join("a.jpg");
        let (_watcher, mut changes) = watch(dir.path()).unwrap();
        let (send, seen) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            futures::executor::block_on(async {
                while changes.next().await.is_some() {
                    let _ = send.send(());
                }
            })
        });
        let settle = || while seen.recv_timeout(Duration::from_millis(700)).is_ok() {};
        std::fs::write(&photo, b"one").unwrap();
        seen.recv_timeout(Duration::from_secs(10)).unwrap();
        settle();
        std::fs::read(&photo).unwrap();
        std::fs::write(dir.path().join("notes.txt"), b"x").unwrap();
        assert_eq!(
            seen.recv_timeout(Duration::from_millis(700)),
            Err(RecvTimeoutError::Timeout)
        );
        std::fs::remove_file(&photo).unwrap();
        seen.recv_timeout(Duration::from_secs(10)).unwrap();
    }
}
