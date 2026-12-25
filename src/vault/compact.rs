use crate::vault::catalogue::{Embedding, Entry};
use crate::vault::format::{PersonDetails, PersonDetailsRecord};
use crate::vault::crypto::Keys;
use crate::vault::format::{
    Commit, ConceptRecord, EmbedEntryRecord, EntryRecord, LibraryId, RecordKind, StarRecord,
    ThumbEntryRecord, CONCEPT_PLAIN_LEN, EMBED_ENTRY_LEN, HEADER_LEN,
};
use crate::vault::reader::{read_blob, read_embed, read_thumb};
use crate::vault::writer::{append_group, write_commit, PendingRecord};
use crate::vault::LibraryError;
use crate::vault::platform::write_all_at;
use std::collections::HashMap;
use std::fs::File;
#[cfg(test)]
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

pub(crate) struct Compacted {
    pub(crate) commit: Commit,
    pub(crate) entries: Vec<Entry>,
    pub(crate) bytes_before: u64,
    pub(crate) bytes_after: u64,
}

#[cfg(test)]
pub(crate) fn scratch_path(path: &Path) -> PathBuf {
    let mut name = path.file_name().unwrap_or_default().to_os_string();
    name.push(".compacting");
    path.with_file_name(name)
}

pub(crate) struct Rewrite<'a> {
    pub(crate) source: &'a File,
    pub(crate) header: &'a [u8; HEADER_LEN],
    pub(crate) library_id: &'a LibraryId,
    pub(crate) keys: &'a Keys,
    pub(crate) entries: &'a [Entry],
    pub(crate) person_details: &'a HashMap<u64, PersonDetails>,
    pub(crate) padded: bool,
    pub(crate) progress: &'a AtomicUsize,
}

pub(crate) fn rewrite(
    plan: Rewrite<'_>,
    target: &File,
) -> Result<(Commit, Vec<Entry>), LibraryError> {
    let Rewrite {
        source,
        header,
        library_id,
        keys,
        entries,
        person_details,
        padded,
        progress,
    } = plan;

    write_all_at(target, header, 0)?;

    let mut commit = Commit::empty();
    let mut rebuilt = Vec::with_capacity(entries.len());
    let mut thumb_entries = Vec::new();
    let mut embeddings = Vec::new();

    for (index, entry) in entries.iter().enumerate() {
        let bytes = read_blob(source, library_id, keys, entry.blob_offset, entry.blob_len)?;

        let record = EntryRecord {
            id: entry.id,
            blob_offset: commit.log_len,
            blob_len: entry.blob_len,
            content_hash: entry.content_hash,
            added_at: entry.added_at,
            original_mtime: entry.original_mtime,
            name: entry.name.clone(),
        };

        let mut group = vec![
            PendingRecord {
                kind: RecordKind::Blob,
                plaintext: bytes,
            },
            PendingRecord {
                kind: RecordKind::Entry,
                plaintext: record.encode(),
            },
        ];

        if entry.starred {
            group.push(PendingRecord {
                kind: RecordKind::Star,
                plaintext: StarRecord {
                    id: entry.id,
                    starred: true,
                }
                .encode(),
            });
        }

        for name in &entry.concepts {
            group.push(PendingRecord {
                kind: RecordKind::Concept,
                plaintext: ConceptRecord {
                    id: entry.id,
                    name: name.clone(),
                    member: true,
                }
                .encode()?,
            });
        }

        let carried_thumb = entry
            .thumb
            .and_then(|(offset, len)| read_thumb(source, library_id, keys, offset, len).ok());

        if let Some(embed) = entry.embed
            && let Ok(bytes) = read_embed(source, library_id, keys, embed.offset, embed.len)
        {
            embeddings.push((index, embed, bytes));
        }

        if let Some(bytes) = &carried_thumb {
            group.push(PendingRecord {
                kind: RecordKind::Thumb,
                plaintext: bytes.clone(),
            });
        }

        let (next, offsets) = append_group(target, library_id, keys, commit, &group, padded)?;
        commit = next;

        let moved_thumb = match (carried_thumb, offsets.last()) {
            (Some(bytes), Some(offset)) => {
                thumb_entries.push(ThumbEntryRecord {
                    id: entry.id,
                    offset: *offset,
                    len: bytes.len() as u64,
                    width: 0,
                    height: 0,
                });

                Some((*offset, bytes.len() as u64))
            }
            _ => None,
        };

        rebuilt.push(Entry {
            blob_offset: record.blob_offset,
            thumb: moved_thumb,
            embed: None,
            ..entry.clone()
        });

        progress.fetch_add(1, Ordering::Relaxed);
    }

    if !thumb_entries.is_empty() {
        let group: Vec<PendingRecord> = thumb_entries
            .iter()
            .map(|record| PendingRecord {
                kind: RecordKind::ThumbEntry,
                plaintext: record.encode(),
            })
            .collect();

        let (next, _) = append_group(target, library_id, keys, commit, &group, padded)?;
        commit = next;
    }

    if !embeddings.is_empty() {
        let vectors: Vec<PendingRecord> = embeddings
            .iter()
            .map(|(_, _, bytes)| PendingRecord {
                kind: RecordKind::Embed,
                plaintext: bytes.clone(),
            })
            .collect();

        let (next, offsets) = append_group(target, library_id, keys, commit, &vectors, padded)?;
        commit = next;

        let mut entry_records = Vec::with_capacity(embeddings.len());

        for ((index, embed, bytes), offset) in embeddings.iter().zip(&offsets) {
            let moved = Embedding {
                offset: *offset,
                len: bytes.len() as u64,
                ..*embed
            };

            entry_records.push(PendingRecord {
                kind: RecordKind::EmbedEntry,
                plaintext: EmbedEntryRecord {
                    id: rebuilt[*index].id,
                    offset: moved.offset,
                    len: moved.len,
                    model_id: moved.model_id,
                    revision: moved.revision,
                    dim: moved.dim,
                    dtype: moved.dtype,
                    schema: moved.schema,
                }
                .encode(),
            });

            rebuilt[*index].embed = Some(moved);
        }

        let (next, _) = append_group(target, library_id, keys, commit, &entry_records, padded)?;
        commit = next;
    }

    if !person_details.is_empty() {
        let mut details: Vec<_> = person_details.iter().collect();
        details.sort_by_key(|(person_id, _)| *person_id);
        let group: Vec<PendingRecord> = details
            .into_iter()
            .map(|(person_id, details)| {
                Ok(PendingRecord {
                    kind: RecordKind::PersonDetails,
                    plaintext: PersonDetailsRecord {
                        person_id: *person_id,
                        details: Some(details.clone()),
                    }
                    .encode()?,
                })
            })
            .collect::<Result<_, LibraryError>>()?;
        let (next, _) = append_group(target, library_id, keys, commit, &group, padded)?;
        commit = next;
    }

    write_commit(target, library_id, keys, &commit)?;

    Ok((commit, rebuilt))
}

pub(crate) fn reclaimable(
    file_len: u64,
    entries: &[Entry],
    person_details: &HashMap<u64, PersonDetails>,
    padded: bool,
) -> u64 {
    let live: u64 = entries
        .iter()
        .map(|entry| {
            crate::vault::writer::record_len(entry.blob_len as usize, padded)
                + crate::vault::writer::record_len(entry_plaintext_len(entry), false)
                + if entry.starred {
                    crate::vault::writer::record_len(17, false)
                } else {
                    0
                }
                + entry
                    .thumb
                    .map(|(_, len)| {
                        crate::vault::writer::record_len(len as usize, false)
                            + crate::vault::writer::record_len(36, false)
                    })
                    .unwrap_or(0)
                + entry.concepts.len() as u64
                    * crate::vault::writer::record_len(CONCEPT_PLAIN_LEN, false)
                + entry
                    .embed
                    .map(|embed| {
                        crate::vault::writer::record_len(embed.len as usize, false)
                            + crate::vault::writer::record_len(EMBED_ENTRY_LEN, false)
                    })
                    .unwrap_or(0)
        })
        .sum();
    let live = live
        + person_details
            .values()
            .map(|details| {
                PersonDetailsRecord {
                    person_id: 0,
                    details: Some(details.clone()),
                }
                .encode()
                .map(|bytes| crate::vault::writer::record_len(bytes.len(), false))
                .unwrap_or(0)
            })
            .sum::<u64>();

    file_len.saturating_sub(HEADER_LEN as u64 + live)
}

fn entry_plaintext_len(entry: &Entry) -> usize {
    90 + entry.name.len()
}
