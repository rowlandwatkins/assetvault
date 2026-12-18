//! Session-only catalogue. Keep searchable summaries, never full records or encoded images.
use super::super::{Record, is_record};
use std::{
    collections::{BTreeSet, HashMap},
    path::{Path, PathBuf},
    sync::atomic::{AtomicBool, Ordering::Relaxed},
};

#[derive(Default)]
pub(super) struct Index {
    pub items: Vec<Item>,
    pub bases: BTreeSet<String>,
    pub skipped: usize,
    pub limited: bool,
}
pub(super) struct Item {
    pub path: PathBuf,
    pub title: String,
    pub version: String,
    pub creator: String,
    pub kind: String,
    pub base: String,
    pub preview: bool,
    identity: (u64, u64),
    saved: i64,
    search: String,
}
impl Item {
    fn from_record(path: PathBuf, record: Record) -> Self {
        let mut search = format!(
            "{} {} {} {} {} {} {}",
            record.title,
            record.creator,
            record.version,
            record.model_type,
            record.base_model.as_deref().unwrap_or_default(),
            record.model_id,
            record.version_id
        );
        for text in record
            .tags
            .iter()
            .chain(&record.triggers)
            .chain(record.files.iter().map(|f| &f.name))
        {
            search.push(' ');
            search.push_str(text);
        }
        let saved = chrono::DateTime::parse_from_rfc3339(&record.saved_at)
            .map(|t| t.timestamp_millis())
            .unwrap_or_default();
        Self {
            path,
            title: record.title,
            version: record.version,
            creator: record.creator,
            kind: record.model_type,
            base: record.base_model.unwrap_or_default(),
            preview: record.preview.is_some(),
            identity: (record.model_id, record.version_id),
            saved,
            search: search.to_lowercase(),
        }
    }
}
#[derive(Default)]
pub(super) struct Filter {
    pub query: String,
    pub base: Option<String>,
    pub previews: bool,
    pub newest: bool,
}
impl Index {
    pub fn scan(root: &Path, cancel: &AtomicBool) -> Self {
        let mut index = Self::default();
        let mut pending = vec![(root.to_owned(), 0)];
        let mut seen = 0;
        let mut budget: usize = 32 * 1024 * 1024;
        'walk: while let Some((folder, depth)) = pending.pop() {
            if cancel.load(Relaxed) {
                break;
            }
            if !folder.symlink_metadata().is_ok_and(|m| m.is_dir()) {
                index.skipped += 1;
                continue;
            }
            let Ok(entries) = folder.read_dir() else {
                index.skipped += 1;
                continue;
            };
            for entry in entries {
                if cancel.load(Relaxed) {
                    break 'walk;
                }
                seen += 1;
                if seen > 100_000 || index.items.len() >= 5000 {
                    index.limited = true;
                    break 'walk;
                }
                let Ok(entry) = entry else {
                    index.skipped += 1;
                    continue;
                };
                if entry.file_name().as_encoded_bytes().starts_with(b".") {
                    continue;
                }
                let Ok(kind) = entry.file_type() else {
                    index.skipped += 1;
                    continue;
                };
                let path = entry.path();
                if kind.is_dir() {
                    if depth >= 32 {
                        index.limited = true;
                    } else {
                        pending.push((path, depth + 1));
                    }
                } else if kind.is_file() && is_record(&path) {
                    let Ok(record) = Record::load(&path) else {
                        index.skipped += 1;
                        continue;
                    };
                    let item = Item::from_record(path, record);
                    let cost = item.search.len()
                        + item.path.as_os_str().len()
                        + item.title.len()
                        + item.version.len()
                        + item.creator.len()
                        + item.kind.len()
                        + item.base.len() * 2;
                    if cost > budget {
                        index.limited = true;
                        break 'walk;
                    }
                    budget -= cost;
                    if !item.base.is_empty() {
                        index.bases.insert(item.base.clone());
                    }
                    index.items.push(item);
                }
            }
        }
        // Each version opens on the newest matching preview, then metadata-only copies.
        index.items.sort_by(|a, b| {
            b.preview
                .cmp(&a.preview)
                .then(b.saved.cmp(&a.saved))
                .then(a.path.cmp(&b.path))
        });
        index
    }
    pub fn groups(&self, filter: &Filter) -> Vec<Vec<usize>> {
        let words: Vec<_> = filter.query.split_whitespace().collect();
        let mut groups: HashMap<_, Vec<_>> = HashMap::new();
        for (index, item) in self.items.iter().enumerate() {
            if filter.previews && !item.preview
                || filter.base.as_ref().is_some_and(|b| b != &item.base)
                || !words.iter().all(|word| item.search.contains(word))
            {
                continue;
            }
            groups.entry(item.identity).or_default().push(index);
        }
        let mut results: Vec<_> = groups.into_values().collect();
        results.sort_by_cached_key(|group| {
            let first = &self.items[group[0]];
            let time = if filter.newest {
                group
                    .iter()
                    .map(|&i| self.items[i].saved)
                    .max()
                    .unwrap_or_default()
            } else {
                0
            };
            (
                std::cmp::Reverse(time),
                first.title.to_lowercase(),
                first.version.to_lowercase(),
                first.identity,
            )
        });
        results
    }
}
