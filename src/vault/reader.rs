use crate::vault::LibraryError;
use crate::vault::catalogue::{Catalogue, Embedding};
use crate::vault::crypto::{Keys, NONCE_LEN, SecretKey, TAG_LEN, open, random_bytes, seal};
use crate::vault::format::{
    Commit, ConceptRecord, EmbedEntryRecord, EntryRecord, HASH_LEN, HEADER_LEN, ItemId, LibraryId,
    PersonDetailsRecord, RECORD_HEADER_LEN, RecordKind, StarRecord, ThumbEntryRecord, advance_tail,
    decode_remove, parse_record_header, record_aad,
};
use crate::vault::platform::read_exact_at;
use std::collections::HashMap;
use std::fs::File;
use std::path::Path;
use std::sync::Mutex;
use zeroize::Zeroizing;

const SIDECAR_KEY_CONTEXT: &str = "pvlib v1 insights sidecar key";
const SIDECAR_NAME_CONTEXT: &str = "pvlib v1 insights sidecar name";

pub(crate) fn replay(
    file: &File,
    library_id: &LibraryId,
    keys: &Keys,
    commit: &Commit,
) -> Result<Catalogue, LibraryError> {
    let mut catalogue = Catalogue::default();
    let mut tail = [0u8; HASH_LEN];
    let mut count: u32 = 0;
    let mut offset = HEADER_LEN as u64;

    while offset < commit.log_len {
        let mut header = [0u8; RECORD_HEADER_LEN];
        read_exact_at(file, &mut header, offset)?;
        let (kind, payload_len, nonce) = parse_record_header(&header)?;

        let payload_at = offset + RECORD_HEADER_LEN as u64;
        let record_end = payload_at
            .checked_add(u64::from(payload_len))
            .ok_or(LibraryError::Corrupt("record length overflowed the file"))?;

        if record_end > commit.log_len {
            return Err(LibraryError::Corrupt("record runs past the commit point"));
        }

        let replayable = kind.filter(|kind| !kind.is_bulk());

        let tag = match replayable {
            None => {
                let mut tag = [0u8; TAG_LEN];
                read_exact_at(file, &mut tag, record_end - TAG_LEN as u64)?;
                tag.to_vec()
            }
            Some(kind) => {
                let mut ciphertext = vec![0u8; payload_len as usize];
                read_exact_at(file, &mut ciphertext, payload_at)?;

                let aad = record_aad(library_id, offset, kind, payload_len);
                let plaintext = open(&keys.meta, &nonce, &aad, &ciphertext)?;
                apply(&mut catalogue, kind, &plaintext)?;

                ciphertext[ciphertext.len() - TAG_LEN..].to_vec()
            }
        };

        tail = advance_tail(&tail, &tag);
        count = count
            .checked_add(1)
            .ok_or(LibraryError::Corrupt("too many records"))?;
        offset = record_end;
    }

    if count != commit.record_count {
        return Err(LibraryError::Corrupt(
            "record count does not match the commit",
        ));
    }

    if tail != commit.tail_hash {
        return Err(LibraryError::Corrupt(
            "records do not match the commit hash",
        ));
    }

    Ok(catalogue)
}

fn apply(
    catalogue: &mut Catalogue,
    kind: RecordKind,
    plaintext: &[u8],
) -> Result<(), LibraryError> {
    match kind {
        RecordKind::Entry => catalogue.insert(EntryRecord::decode(plaintext)?),
        RecordKind::Star => {
            let star = StarRecord::decode(plaintext)?;
            catalogue.set_star(&star.id, star.starred);
        }
        RecordKind::Remove => catalogue.remove(&decode_remove(plaintext)?),
        RecordKind::ThumbEntry => {
            let thumb = ThumbEntryRecord::decode(plaintext)?;
            catalogue.set_thumbnail(&thumb.id, thumb.offset, thumb.len);
        }
        RecordKind::Concept => {
            let concept = ConceptRecord::decode(plaintext)?;
            catalogue.set_concept(&concept.id, &concept.name, concept.member);
        }
        RecordKind::EmbedEntry => {
            let embed = EmbedEntryRecord::decode(plaintext)?;
            catalogue.set_embedding(
                &embed.id,
                Embedding {
                    offset: embed.offset,
                    len: embed.len,
                    model_id: embed.model_id,
                    revision: embed.revision,
                    dim: embed.dim,
                    dtype: embed.dtype,
                    schema: embed.schema,
                },
            );
        }
        RecordKind::PersonDetails => {
            let record = PersonDetailsRecord::decode(plaintext)?;
            catalogue.set_person_details(record.person_id, record.details);
        }
        RecordKind::Blob | RecordKind::Thumb | RecordKind::Embed => {}
    }

    Ok(())
}

pub(crate) fn read_blob(
    file: &File,
    library_id: &LibraryId,
    keys: &Keys,
    offset: u64,
    blob_len: u64,
) -> Result<Vec<u8>, LibraryError> {
    read_bulk(file, library_id, keys, offset, blob_len, RecordKind::Blob)
}

pub(crate) fn read_embed(
    file: &File,
    library_id: &LibraryId,
    keys: &Keys,
    offset: u64,
    len: u64,
) -> Result<Vec<u8>, LibraryError> {
    read_bulk(file, library_id, keys, offset, len, RecordKind::Embed)
}

pub(crate) fn read_thumb(
    file: &File,
    library_id: &LibraryId,
    keys: &Keys,
    offset: u64,
    len: u64,
) -> Result<Vec<u8>, LibraryError> {
    read_bulk(file, library_id, keys, offset, len, RecordKind::Thumb)
}

fn read_bulk(
    file: &File,
    library_id: &LibraryId,
    keys: &Keys,
    offset: u64,
    blob_len: u64,
    expected: RecordKind,
) -> Result<Vec<u8>, LibraryError> {
    let mut header = [0u8; RECORD_HEADER_LEN];
    read_exact_at(file, &mut header, offset)?;
    let (kind, payload_len, nonce) = parse_record_header(&header)?;

    let Some(kind) = kind.filter(|kind| *kind == expected) else {
        return Err(LibraryError::Corrupt("entry does not point at image bytes"));
    };

    if u64::from(payload_len) < blob_len + TAG_LEN as u64 {
        return Err(LibraryError::Corrupt(
            "blob is shorter than the length logged in the library",
        ));
    }

    let mut ciphertext = vec![0u8; payload_len as usize];
    read_exact_at(file, &mut ciphertext, offset + RECORD_HEADER_LEN as u64)?;

    let mut plaintext = open(
        &keys.blob,
        &nonce,
        &record_aad(library_id, offset, kind, payload_len),
        &ciphertext,
    )?;

    plaintext.truncate(blob_len as usize);

    Ok(plaintext)
}

pub(crate) fn content_hash(bytes: &[u8]) -> [u8; HASH_LEN] {
    *blake3::hash(bytes).as_bytes()
}

pub(crate) fn new_item_id() -> ItemId {
    crate::vault::crypto::random_bytes::<16>()
}

/// A read-only view of an unlocked library, held by the decoders.
///
/// Its own file handle and positional reads mean decoding a photo never waits
/// on a star being written.
pub(crate) struct LibraryReader {
    file: File,
    library_id: LibraryId,
    keys: Keys,
    blobs: Mutex<HashMap<ItemId, (u64, u64)>>,
    thumbs: Mutex<HashMap<ItemId, (u64, u64)>>,
    embeds: Mutex<HashMap<ItemId, (u64, u64)>>,
}

impl std::fmt::Debug for LibraryReader {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("LibraryReader")
            .field("items", &self.blobs.lock().map(|blobs| blobs.len()).ok())
            .finish_non_exhaustive()
    }
}

impl LibraryReader {
    pub(crate) fn open(
        path: &Path,
        library_id: LibraryId,
        keys: Keys,
        blobs: HashMap<ItemId, (u64, u64)>,
        thumbs: HashMap<ItemId, (u64, u64)>,
        embeds: HashMap<ItemId, (u64, u64)>,
    ) -> Result<Self, LibraryError> {
        Ok(Self {
            file: File::open(path)?,
            library_id,
            keys,
            blobs: Mutex::new(blobs),
            thumbs: Mutex::new(thumbs),
            embeds: Mutex::new(embeds),
        })
    }

    pub(super) fn remember_blob(&self, id: ItemId, offset: u64, len: u64) {
        self.blobs
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(id, (offset, len));
    }

    pub(crate) fn remember_embeddings(&self, entries: &[super::StoredEmbedding]) {
        let mut embeds = self.embeds.lock().unwrap_or_else(|e| e.into_inner());
        for entry in entries {
            embeds.insert(entry.id, (entry.embedding.offset, entry.embedding.len));
        }
    }

    pub(crate) fn embedding_bytes(&self, id: &ItemId) -> Option<Vec<u8>> {
        let (offset, len) = {
            let embeds = self.embeds.lock().unwrap_or_else(|e| e.into_inner());
            *embeds.get(id)?
        };

        read_embed(&self.file, &self.library_id, &self.keys, offset, len).ok()
    }

    /// Identifies one stored version of an item's embedding without decrypting
    /// it: every write, including compaction, uses a new random nonce.
    pub(crate) fn embedding_nonce(&self, id: &ItemId) -> Option<[u8; NONCE_LEN]> {
        let (offset, _) = *self
            .embeds
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(id)?;
        let mut header = [0u8; RECORD_HEADER_LEN];
        read_exact_at(&self.file, &mut header, offset).ok()?;
        let (kind, _, nonce) = parse_record_header(&header).ok()?;
        (kind == Some(RecordKind::Embed)).then_some(nonce)
    }

    /// File name for data kept outside the vault. It comes from a key, so it
    /// cannot be matched to a vault file without the password.
    pub(crate) fn sidecar_name(&self) -> String {
        let name = blake3::derive_key(SIDECAR_NAME_CONTEXT, self.keys.meta.as_slice());
        blake3::Hash::from_bytes(name).to_hex().to_string()
    }

    fn sidecar_key(&self) -> SecretKey {
        Zeroizing::new(blake3::derive_key(
            SIDECAR_KEY_CONTEXT,
            self.keys.meta.as_slice(),
        ))
    }

    /// Encrypt derived data that is kept outside the vault file.
    pub(crate) fn seal_sidecar(&self, plaintext: &[u8]) -> Result<Vec<u8>, LibraryError> {
        let nonce = random_bytes::<NONCE_LEN>();
        let mut sealed = nonce.to_vec();
        sealed.extend(seal(
            &self.sidecar_key(),
            &nonce,
            &self.library_id,
            plaintext,
        )?);
        Ok(sealed)
    }

    pub(crate) fn open_sidecar(&self, sealed: &[u8]) -> Result<Zeroizing<Vec<u8>>, LibraryError> {
        let (nonce, ciphertext) = sealed
            .split_first_chunk::<NONCE_LEN>()
            .ok_or(LibraryError::Corrupt("sidecar is truncated"))?;
        open(&self.sidecar_key(), nonce, &self.library_id, ciphertext).map(Zeroizing::new)
    }

    pub(crate) fn remember_thumbnail(&self, id: ItemId, offset: u64, len: u64) {
        if let Ok(mut thumbs) = self.thumbs.lock() {
            thumbs.insert(id, (offset, len));
        }
    }

    pub(crate) fn thumbnail_bytes(&self, id: &ItemId) -> Option<Vec<u8>> {
        let (offset, len) = {
            let thumbs = self.thumbs.lock().ok()?;
            *thumbs.get(id)?
        };

        read_bulk(
            &self.file,
            &self.library_id,
            &self.keys,
            offset,
            len,
            RecordKind::Thumb,
        )
        .ok()
    }

    pub(crate) fn bytes(&self, id: &ItemId) -> Result<Vec<u8>, LibraryError> {
        let (offset, len) = *self
            .blobs
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(id)
            .ok_or(LibraryError::NoSuchItem)?;

        read_blob(&self.file, &self.library_id, &self.keys, offset, len)
    }
}
