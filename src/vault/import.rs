//! One import worker per open session. The writer shares the append lock and
//! compaction epoch, but never needs the master key or the UI catalogue.
use super::*;
use std::collections::HashSet;

type Digest = [u8; format::HASH_LEN];

pub(crate) struct ImportWriter {
    writer: ItemWriter,
    known: HashSet<Digest>,
}

/// Only small, committed catalogue changes cross back to the foreground.
pub(crate) struct Imported {
    pub(super) entry: EntryRecord,
    thumb: Option<(u64, u64)>,
}

impl Library {
    pub(crate) fn import_writer(&self) -> Result<ImportWriter, LibraryError> {
        Ok(ImportWriter {
            writer: self.thumbnail_writer()?,
            known: self
                .entries()
                .iter()
                .map(|item| item.content_hash)
                .collect(),
        })
    }

    pub(crate) fn accept_import(&mut self, reader: &LibraryReader, item: Imported) {
        let id = item.entry.id;
        reader.remember_blob(id, item.entry.blob_offset, item.entry.blob_len);
        self.catalogue.insert(item.entry);
        if let Some((offset, len)) = item.thumb {
            self.catalogue.set_thumbnail(&id, offset, len);
            reader.remember_thumbnail(id, offset, len);
        }
    }
}

impl ImportWriter {
    pub(crate) fn import(
        &mut self,
        name: String,
        mtime: u64,
        bytes: Vec<u8>,
        thumbnail: impl FnOnce(&[u8]) -> Option<Vec<u8>>,
        cancel: &std::sync::atomic::AtomicBool,
    ) -> Result<Option<Imported>, LibraryError> {
        use std::sync::atomic::Ordering::Relaxed;
        let hash = content_hash(&bytes);
        if self.known.contains(&hash) || cancel.load(Relaxed) {
            return Ok(None);
        }
        let jpeg = thumbnail(&bytes);
        if cancel.load(Relaxed) {
            return Ok(None);
        }
        let item = self.writer.append_item(name, mtime, bytes, hash, jpeg)?;
        self.known.insert(hash);
        Ok(Some(item))
    }
}

impl ItemWriter {
    /// Publish the original, catalogue entry and optional thumbnail in one
    /// existing-format commit. Cancellation never interrupts an active append.
    pub(super) fn append_item(
        &self,
        name: String,
        original_mtime: u64,
        bytes: Vec<u8>,
        hash: Digest,
        jpeg: Option<Vec<u8>>,
    ) -> Result<Imported, LibraryError> {
        let mut append = self
            .append
            .lock()
            .map_err(|_| LibraryError::Corrupt("the library write state is unavailable"))?;
        if append.epoch != self.epoch {
            return Err(LibraryError::StaleWriter);
        }
        let entry = EntryRecord {
            id: new_item_id(),
            blob_offset: append.commit.log_len,
            blob_len: bytes.len() as u64,
            content_hash: hash,
            added_at: now_seconds(),
            original_mtime,
            name,
        };
        let mut records = vec![
            PendingRecord {
                kind: RecordKind::Blob,
                plaintext: bytes,
            },
            PendingRecord {
                kind: RecordKind::Entry,
                plaintext: entry.encode(),
            },
        ];
        let thumb = jpeg.map(|jpeg| {
            let offset = entry.blob_offset
                + writer::record_len(records[0].plaintext.len(), self.pad_blobs)
                + writer::record_len(records[1].plaintext.len(), false);
            let len = jpeg.len() as u64;
            let meta = ThumbEntryRecord {
                id: entry.id,
                offset,
                len,
                width: 256,
                height: 256,
            };
            records.push(PendingRecord {
                kind: RecordKind::Thumb,
                plaintext: jpeg,
            });
            records.push(PendingRecord {
                kind: RecordKind::ThumbEntry,
                plaintext: meta.encode(),
            });
            (offset, len)
        });
        let (commit, _) = append_group(
            &self.file,
            &self.library_id,
            &self.keys,
            append.commit,
            &records,
            self.pad_blobs,
        )?;
        append.commit = commit;
        Ok(Imported { entry, thumb })
    }
}
