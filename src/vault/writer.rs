use crate::vault::crypto::{random_bytes, seal, Keys, NONCE_LEN, TAG_LEN};
use crate::vault::format::{
    advance_tail, padded_len, record_aad, record_header, Commit, LibraryId, RecordKind,
    COMMIT_BLOCK_AT, MAX_PAYLOAD_LEN, RECORD_HEADER_LEN,
};
use crate::vault::LibraryError;
use crate::vault::platform::write_all_at;
use std::fs::File;

pub(crate) struct PendingRecord {
    pub(crate) kind: RecordKind,
    pub(crate) plaintext: Vec<u8>,
}

/// Appends a group of records and commits them together, so a caller that
/// writes a blob and the entry naming it never leaves one without the other.
pub(crate) fn append_group(
    file: &File,
    library_id: &LibraryId,
    keys: &Keys,
    commit: Commit,
    records: &[PendingRecord],
    pad_blobs: bool,
) -> Result<(Commit, Vec<u64>), LibraryError> {
    let mut offset = commit.log_len;
    let mut tail = commit.tail_hash;
    let mut count = commit.record_count;
    let mut offsets = Vec::with_capacity(records.len());

    for record in records {
        let stored_len = if pad_blobs && record.kind == RecordKind::Blob {
            padded_len(record.plaintext.len())
        } else {
            record.plaintext.len()
        };

        let payload_len = stored_len
            .checked_add(TAG_LEN)
            .and_then(|len| u32::try_from(len).ok())
            .filter(|len| *len <= MAX_PAYLOAD_LEN)
            .ok_or(LibraryError::TooLarge)?;

        let key = if record.kind.is_bulk() {
            &keys.blob
        } else {
            &keys.meta
        };

        let nonce = random_bytes::<NONCE_LEN>();
        let aad = record_aad(library_id, offset, record.kind, payload_len);

        let ciphertext = if stored_len == record.plaintext.len() {
            seal(key, &nonce, &aad, &record.plaintext)?
        } else {
            let mut padded = record.plaintext.clone();
            padded.resize(stored_len, 0);
            seal(key, &nonce, &aad, &padded)?
        };

        let mut framed = record_header(record.kind, payload_len, &nonce);
        framed.extend_from_slice(&ciphertext);
        write_all_at(file, &framed, offset)?;

        tail = advance_tail(&tail, &ciphertext[ciphertext.len() - TAG_LEN..]);
        count = count
            .checked_add(1)
            .ok_or(LibraryError::Corrupt("too many records"))?;

        offsets.push(offset);
        offset += framed.len() as u64;
    }

    file.sync_all()?;

    let committed = Commit {
        log_len: offset,
        record_count: count,
        tail_hash: tail,
    };

    write_commit(file, library_id, keys, &committed)?;

    Ok((committed, offsets))
}

pub(crate) fn record_len(plaintext_len: usize, padded: bool) -> u64 {
    let stored = if padded {
        padded_len(plaintext_len)
    } else {
        plaintext_len
    };

    (RECORD_HEADER_LEN + stored + TAG_LEN) as u64
}

pub(crate) fn commit_aad(library_id: &LibraryId) -> Vec<u8> {
    let mut aad = Vec::with_capacity(15 + library_id.len());
    aad.extend_from_slice(b"pvlib v1 commit");
    aad.extend_from_slice(library_id);
    aad
}

pub(crate) fn write_commit(
    file: &File,
    library_id: &LibraryId,
    keys: &Keys,
    commit: &Commit,
) -> Result<(), LibraryError> {
    let nonce = random_bytes::<NONCE_LEN>();
    let sealed = seal(
        &keys.commit,
        &nonce,
        &commit_aad(library_id),
        &commit.encode(),
    )?;

    let mut block = Vec::with_capacity(NONCE_LEN + sealed.len());
    block.extend_from_slice(&nonce);
    block.extend_from_slice(&sealed);

    write_all_at(file, &block, COMMIT_BLOCK_AT as u64)?;
    file.sync_all()?;

    Ok(())
}
