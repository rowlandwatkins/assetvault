//! The `.pvlib` container: an append-only log of encrypted records, sealed
//! under a password-derived key.
//!
//! Nothing here touches the UI. A library is created, unlocked, appended to and
//! locked; what the viewer does with the entries is the caller's business.

#![allow(dead_code)]

pub(crate) mod catalogue;
pub(crate) mod compact;
mod compaction_stage;
pub(crate) mod crypto;
pub(crate) mod format;
mod import;
pub mod platform;
pub(crate) use import::{ImportWriter, Imported};
pub(crate) mod reader;
pub(crate) mod writer;

use catalogue::{Catalogue, Embedding, Entry};
use crypto::{
    KEY_LEN, KdfParams, Keys, NONCE_LEN, SALT_LEN, SecretKey, derive_kek, open, random_bytes,
    random_master_key, seal,
};
pub(crate) use format::ItemId;
use format::{
    COMMIT_BLOCK_AT, COMMIT_BLOCK_LEN, Commit, ConceptRecord, EmbedEntryRecord, EntryRecord,
    FLAG_PAD_BLOBS, FORMAT_VERSION, HEADER_AAD_LEN, HEADER_LEN, KDF_AT, LIBRARY_ID_AT,
    LIBRARY_ID_LEN, LibraryId, MAGIC, MIN_READABLE_VERSION, PersonDetails, PersonDetailsRecord,
    REVISION_LEN, RecordKind, SALT_AT, StarRecord, ThumbEntryRecord, VERSION_AT, WRAP_NONCE_AT,
    WRAPPED_KEY_AT, WRAPPED_KEY_LEN, blank_header, decode_kdf_params, encode_kdf_params,
    read_flags,
};
pub(crate) use reader::LibraryReader;
use reader::{content_hash, new_item_id, read_blob, replay};
use writer::{PendingRecord, append_group};

use crate::vault::platform::{read_exact_at, write_all_at};
use std::fs::{File, OpenOptions};
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicUsize;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Debug)]
pub(crate) enum LibraryError {
    Io(std::io::Error),
    NotALibrary,
    UnsupportedVersion(u16),
    UnsupportedKdf(u32),
    WrongPassword,
    Corrupt(&'static str),
    Truncated { expected: u64, found: u64 },
    Kdf(String),
    TooLarge,
    NoSuchItem,
    StaleWriter,
    TagTooLong { limit: usize },
    EmptyTag,
}

impl std::fmt::Display for LibraryError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Io(error) => write!(formatter, "{error}"),
            Self::NotALibrary => formatter.write_str("This file is not a photo library."),
            Self::TagTooLong { limit } => {
                write!(formatter, "A tag can be at most {limit} characters long.")
            }
            Self::EmptyTag => formatter.write_str("A tag needs a name."),
            Self::UnsupportedVersion(version) => write!(
                formatter,
                "This library was written by a newer version of the app (format {version})."
            ),
            Self::UnsupportedKdf(algorithm) => {
                write!(
                    formatter,
                    "Unsupported key derivation algorithm {algorithm}."
                )
            }
            Self::WrongPassword => formatter.write_str("Incorrect password."),
            Self::Corrupt(detail) => write!(formatter, "This library is damaged: {detail}."),
            Self::Truncated { expected, found } => write!(
                formatter,
                "This library is incomplete: it should be {expected} bytes but is {found}."
            ),
            Self::Kdf(detail) => write!(formatter, "Could not derive a key: {detail}."),
            Self::TooLarge => formatter.write_str("That file is too large for a library."),
            Self::NoSuchItem => formatter.write_str("That item is not in this library."),
            Self::StaleWriter => {
                formatter.write_str("The library changed before the thumbnails were saved.")
            }
        }
    }
}

impl std::error::Error for LibraryError {}

impl From<std::io::Error> for LibraryError {
    fn from(error: std::io::Error) -> Self {
        Self::Io(error)
    }
}

#[derive(Debug, Clone)]
pub(crate) struct ThumbnailWrite {
    pub(crate) id: ItemId,
    pub(crate) width: u16,
    pub(crate) height: u16,
    pub(crate) jpeg: Vec<u8>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct StoredThumbnail {
    pub(crate) id: ItemId,
    pub(crate) offset: u64,
    pub(crate) len: u64,
}

#[derive(Debug, Clone)]
pub(crate) struct EmbeddingWrite {
    pub(crate) id: ItemId,
    pub(crate) model_id: u16,
    pub(crate) revision: [u8; REVISION_LEN],
    pub(crate) dim: u16,
    pub(crate) dtype: u8,
    pub(crate) schema: u8,
    pub(crate) vector: Vec<u8>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct StoredEmbedding {
    pub(crate) id: ItemId,
    pub(crate) embedding: Embedding,
}

#[derive(Debug)]
struct AppendState {
    commit: Commit,
    epoch: u64,
}

pub(crate) struct ItemWriter {
    file: File,
    library_id: LibraryId,
    keys: Keys,
    append: Arc<Mutex<AppendState>>,
    epoch: u64,
    pad_blobs: bool,
}

pub(crate) struct EmbeddingWriter {
    file: File,
    library_id: LibraryId,
    keys: Keys,
    append: Arc<Mutex<AppendState>>,
    epoch: u64,
    pad_blobs: bool,
}

pub(crate) struct Library {
    path: PathBuf,
    file: File,
    library_id: LibraryId,
    master: SecretKey,
    keys: Keys,
    append: Arc<Mutex<AppendState>>,
    catalogue: Catalogue,
    pad_blobs: bool,
}

impl std::fmt::Debug for Library {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("Library")
            .field("path", &self.path)
            .field("entries", &self.catalogue.len())
            .finish_non_exhaustive()
    }
}

/// Keep the writer lease on the physical file, including through cloned writer handles.
/// Read-only LibraryReader snapshots use independent handles and never take a lease.
fn has_extension(path: &Path) -> bool {
    path.extension()
        .is_some_and(|extension| extension.eq_ignore_ascii_case("pvlib"))
}

/// The Windows save dialog can return a name without its extension.
pub(crate) fn with_extension(path: PathBuf) -> PathBuf {
    if has_extension(&path) {
        return path;
    }
    let mut name = path.into_os_string();
    name.push(".pvlib");
    name.into()
}

/// A vault by name, or by content if it was saved without the extension.
pub(crate) fn is_vault_file(path: &Path) -> bool {
    has_extension(path) || {
        let mut magic = [0u8; MAGIC.len()];
        path.is_file()
            && File::open(path)
                .and_then(|file| read_exact_at(&file, &mut magic, 0))
                .is_ok()
            && magic == MAGIC
    }
}

fn open_writer(path: &Path, create: bool) -> Result<File, LibraryError> {
    let mut options = OpenOptions::new();
    options.read(true).write(true).create_new(create);
    let busy = || {
        std::io::Error::new(
            std::io::ErrorKind::WouldBlock,
            "This vault is already open for writing. Close it in the other window or application first.",
        )
    };
    // Windows byte-range locks also block reads via separate decoder handles.
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        options.share_mode(1 | 4); // FILE_SHARE_READ | FILE_SHARE_DELETE (compaction)
    }
    #[cfg(not(windows))]
    {
        // A concurrent fork can briefly inherit the final writer descriptor
        // until exec closes it. Retry only contention, never bypass the lease.
        // Reopen the path on each retry in case compaction exchanged the file.
        for delay in [0, 1, 2, 4, 8, 16] {
            if delay != 0 {
                std::thread::sleep(std::time::Duration::from_millis(delay));
            }
            let file = options.open(path)?;
            match file.try_lock() {
                Ok(()) => return Ok(file),
                Err(std::fs::TryLockError::WouldBlock) if !create => continue,
                Err(std::fs::TryLockError::WouldBlock) => return Err(busy().into()),
                Err(std::fs::TryLockError::Error(error)) => return Err(error.into()),
            }
        }
        Err(busy().into())
    }
    #[cfg(windows)]
    {
        Ok(options.open(path).map_err(|error| {
            if error.raw_os_error() == Some(32) {
                return busy();
            } // ERROR_SHARING_VIOLATION
            error
        })?)
    }
}

impl Library {
    pub(crate) fn create(
        path: &Path,
        password: &str,
        pad_blobs: bool,
    ) -> Result<Self, LibraryError> {
        Self::create_with(path, password, KdfParams::default(), pad_blobs)
    }

    pub(crate) fn create_with(
        path: &Path,
        password: &str,
        params: KdfParams,
        pad_blobs: bool,
    ) -> Result<Self, LibraryError> {
        Self::create_at_version(path, password, params, pad_blobs, FORMAT_VERSION)
    }

    fn create_at_version(
        path: &Path,
        password: &str,
        params: KdfParams,
        pad_blobs: bool,
        version: u16,
    ) -> Result<Self, LibraryError> {
        let library_id = random_bytes::<LIBRARY_ID_LEN>();
        let salt = random_bytes::<SALT_LEN>();
        let master = random_master_key();
        let flags = if pad_blobs { FLAG_PAD_BLOBS } else { 0 };

        let mut header = blank_header(&library_id, params, &salt, flags, version);

        let kek = derive_kek(password, &salt, params)?;
        let wrap_nonce = random_bytes::<NONCE_LEN>();
        let wrapped = seal(
            &kek,
            &wrap_nonce,
            &header[..HEADER_AAD_LEN],
            master.as_slice(),
        )?;

        header[WRAP_NONCE_AT..WRAP_NONCE_AT + NONCE_LEN].copy_from_slice(&wrap_nonce);
        header[WRAPPED_KEY_AT..WRAPPED_KEY_AT + WRAPPED_KEY_LEN].copy_from_slice(&wrapped);

        let file = open_writer(path, true)?;

        write_all_at(&file, &header, 0)?;

        let keys = Keys::from_master(&master);
        let commit = Commit::empty();
        writer::write_commit(&file, &library_id, &keys, &commit)?;

        Ok(Self {
            path: path.to_path_buf(),
            file,
            library_id,
            master,
            keys,
            append: Arc::new(Mutex::new(AppendState { commit, epoch: 0 })),
            catalogue: Catalogue::default(),
            pad_blobs,
        })
    }

    pub(crate) fn unlock(path: &Path, password: &str) -> Result<Self, LibraryError> {
        let file = open_writer(path, false)?;

        let mut header = [0u8; HEADER_LEN];
        read_exact_at(&file, &mut header, 0).map_err(|_| LibraryError::NotALibrary)?;

        if header[..MAGIC.len()] != MAGIC {
            return Err(LibraryError::NotALibrary);
        }

        let version = u16::from_le_bytes([header[VERSION_AT], header[VERSION_AT + 1]]);
        if !(MIN_READABLE_VERSION..=FORMAT_VERSION).contains(&version) {
            return Err(LibraryError::UnsupportedVersion(version));
        }

        let mut library_id = [0u8; LIBRARY_ID_LEN];
        library_id.copy_from_slice(&header[LIBRARY_ID_AT..LIBRARY_ID_AT + LIBRARY_ID_LEN]);

        let params = decode_kdf_params(&header[KDF_AT..KDF_AT + 16])?;
        let mut salt = [0u8; SALT_LEN];
        salt.copy_from_slice(&header[SALT_AT..SALT_AT + SALT_LEN]);

        let kek = derive_kek(password, &salt, params)?;
        let mut wrap_nonce = [0u8; NONCE_LEN];
        wrap_nonce.copy_from_slice(&header[WRAP_NONCE_AT..WRAP_NONCE_AT + NONCE_LEN]);

        let master = open(
            &kek,
            &wrap_nonce,
            &header[..HEADER_AAD_LEN],
            &header[WRAPPED_KEY_AT..WRAPPED_KEY_AT + WRAPPED_KEY_LEN],
        )
        .map_err(|_| LibraryError::WrongPassword)?;

        let master: SecretKey = zeroize::Zeroizing::new(
            <[u8; KEY_LEN]>::try_from(master.as_slice())
                .map_err(|_| LibraryError::Corrupt("master key is the wrong length"))?,
        );

        let keys = Keys::from_master(&master);
        let commit = read_commit(&header, &library_id, &keys)?;

        let on_disk = file.metadata()?.len();
        if on_disk < commit.log_len {
            return Err(LibraryError::Truncated {
                expected: commit.log_len,
                found: on_disk,
            });
        }

        let catalogue = replay(&file, &library_id, &keys, &commit)?;

        Ok(Self {
            path: path.to_path_buf(),
            file,
            library_id,
            master,
            keys,
            append: Arc::new(Mutex::new(AppendState { commit, epoch: 0 })),
            catalogue,
            pad_blobs: read_flags(&header) & FLAG_PAD_BLOBS != 0,
        })
    }

    pub(crate) fn path(&self) -> &Path {
        &self.path
    }

    pub(crate) fn name(&self) -> String {
        self.path
            .file_stem()
            .map(|stem| stem.to_string_lossy().into_owned())
            .unwrap_or_else(|| String::from("Library"))
    }

    /// A snapshot the decoders can read from without waiting on writes.
    pub(crate) fn reader(&self) -> Result<LibraryReader, LibraryError> {
        let blobs = self
            .catalogue
            .entries()
            .iter()
            .map(|entry| (entry.id, (entry.blob_offset, entry.blob_len)))
            .collect();

        let thumbs = self
            .catalogue
            .entries()
            .iter()
            .filter_map(|entry| entry.thumb.map(|thumb| (entry.id, thumb)))
            .collect();

        let embeds = self
            .catalogue
            .entries()
            .iter()
            .filter_map(|entry| {
                entry
                    .embed
                    .map(|embed| (entry.id, (embed.offset, embed.len)))
            })
            .collect();

        LibraryReader::open(
            &self.path,
            self.library_id,
            self.keys.clone(),
            blobs,
            thumbs,
            embeds,
        )
    }

    pub(crate) fn thumbnail_count(&self) -> usize {
        self.catalogue
            .entries()
            .iter()
            .filter(|entry| entry.thumb.is_some())
            .count()
    }

    pub(crate) fn set_thumbnail(
        &mut self,
        id: &ItemId,
        width: u16,
        height: u16,
        jpeg: &[u8],
    ) -> Result<(u64, u64), LibraryError> {
        if self.catalogue.find(id).is_none() {
            return Err(LibraryError::NoSuchItem);
        }

        let stored = self
            .thumbnail_writer()?
            .store(vec![ThumbnailWrite {
                id: *id,
                width,
                height,
                jpeg: jpeg.to_vec(),
            }])?
            .into_iter()
            .next()
            .ok_or(LibraryError::Corrupt(
                "thumbnail write returned no location",
            ))?;

        self.remember_thumbnail(stored);

        Ok((stored.offset, stored.len))
    }

    pub(crate) fn set_concept(
        &mut self,
        id: &ItemId,
        name: &str,
        member: bool,
    ) -> Result<(), LibraryError> {
        self.set_concepts(id, &[(name.to_string(), member)])
    }

    /// Applies a group of concept additions/removals with one encrypted commit.
    pub(crate) fn set_concepts(
        &mut self,
        id: &ItemId,
        changes: &[(String, bool)],
    ) -> Result<(), LibraryError> {
        if self.catalogue.find(id).is_none() {
            return Err(LibraryError::NoSuchItem);
        }
        if changes.is_empty() {
            return Ok(());
        }
        let records = changes
            .iter()
            .map(|(name, member)| {
                let record = ConceptRecord {
                    id: *id,
                    name: name.trim().to_string(),
                    member: *member,
                };
                Ok(PendingRecord {
                    kind: RecordKind::Concept,
                    plaintext: record.encode()?,
                })
            })
            .collect::<Result<Vec<_>, LibraryError>>()?;
        self.append(&records)?;
        for (name, member) in changes {
            self.catalogue.set_concept(id, name.trim(), *member);
        }
        Ok(())
    }

    pub(crate) fn concepts(&self) -> Vec<(String, usize)> {
        let mut counts: Vec<(String, usize)> = Vec::new();

        for entry in self.catalogue.entries() {
            for name in &entry.concepts {
                match counts.iter_mut().find(|(known, _)| known == name) {
                    Some((_, count)) => *count += 1,
                    None => counts.push((name.clone(), 1)),
                }
            }
        }

        counts.sort_by(|left, right| left.0.cmp(&right.0));
        counts
    }

    pub(crate) fn members_of(&self, name: &str) -> Vec<ItemId> {
        self.catalogue
            .entries()
            .iter()
            .filter(|entry| entry.concepts.iter().any(|concept| concept == name))
            .map(|entry| entry.id)
            .collect()
    }

    pub(crate) fn set_person_details(
        &mut self,
        person_id: u64,
        details: PersonDetails,
    ) -> Result<(), LibraryError> {
        let record = PersonDetailsRecord {
            person_id,
            details: Some(details),
        };
        self.append(&[PendingRecord {
            kind: RecordKind::PersonDetails,
            plaintext: record.encode()?,
        }])?;
        self.catalogue.set_person_details(person_id, record.details);
        Ok(())
    }

    pub(crate) fn remove_person_details(&mut self, person_id: u64) -> Result<(), LibraryError> {
        let record = PersonDetailsRecord {
            person_id,
            details: None,
        };
        self.append(&[PendingRecord {
            kind: RecordKind::PersonDetails,
            plaintext: record.encode()?,
        }])?;
        self.catalogue.set_person_details(person_id, None);
        Ok(())
    }

    pub(crate) fn person_details(&self) -> &std::collections::HashMap<u64, PersonDetails> {
        self.catalogue.person_details()
    }

    #[cfg(test)]
    pub(crate) fn set_embedding(
        &mut self,
        write: EmbeddingWrite,
    ) -> Result<(u64, u64), LibraryError> {
        let stored =
            self.set_embeddings(vec![write])?
                .into_iter()
                .next()
                .ok_or(LibraryError::Corrupt(
                    "embedding write returned no location",
                ))?;

        Ok((stored.embedding.offset, stored.embedding.len))
    }

    /// Validate the entire edit before writing. The writer appends all pairs
    /// under one lock and publishes one commit before we change the catalogue.
    pub(crate) fn set_embeddings(
        &mut self,
        writes: Vec<EmbeddingWrite>,
    ) -> Result<Vec<StoredEmbedding>, LibraryError> {
        let writer = self.embedding_writer()?;
        if let [write] = writes.as_slice() {
            if self.catalogue.find(&write.id).is_none() {
                return Err(LibraryError::NoSuchItem);
            }
            let stored = writer.store(writes)?;
            self.remember_embedding(stored[0]);
            return Ok(stored);
        }
        // Avoid scanning the entire catalogue for each photo in a large merge.
        let mut pending: std::collections::HashMap<_, _> = writes
            .iter()
            .enumerate()
            .map(|(i, write)| (write.id, i))
            .collect();
        let mut slots = Vec::with_capacity(writes.len());
        for (id, slot) in self.catalogue.embedding_slots() {
            if let Some(i) = pending.remove(&id) {
                slots.push((i, slot));
            }
        }
        if slots.len() != writes.len() {
            return Err(LibraryError::NoSuchItem);
        }
        let stored = writer.store(writes)?;
        for (i, slot) in slots {
            *slot = Some(stored[i].embedding);
        }
        Ok(stored)
    }

    pub(crate) fn embedding_writer(&self) -> Result<EmbeddingWriter, LibraryError> {
        let epoch = self.append_state()?.epoch;

        Ok(EmbeddingWriter {
            file: self.file.try_clone()?,
            library_id: self.library_id,
            keys: self.keys.clone(),
            append: Arc::clone(&self.append),
            epoch,
            pad_blobs: self.pad_blobs,
        })
    }

    pub(crate) fn remember_embedding(&mut self, stored: StoredEmbedding) {
        self.catalogue.set_embedding(&stored.id, stored.embedding);
    }

    pub(crate) fn embedding_count(&self) -> usize {
        self.catalogue
            .entries()
            .iter()
            .filter(|entry| entry.embed.is_some())
            .count()
    }

    pub(crate) fn thumbnail_writer(&self) -> Result<ItemWriter, LibraryError> {
        let epoch = self.append_state()?.epoch;

        Ok(ItemWriter {
            file: self.file.try_clone()?,
            library_id: self.library_id,
            keys: self.keys.clone(),
            append: Arc::clone(&self.append),
            epoch,
            pad_blobs: self.pad_blobs,
        })
    }

    pub(crate) fn remember_thumbnail(&mut self, stored: StoredThumbnail) {
        self.catalogue
            .set_thumbnail(&stored.id, stored.offset, stored.len);
    }

    pub(crate) fn entries(&self) -> &[Entry] {
        self.catalogue.entries()
    }

    pub(crate) fn len(&self) -> usize {
        self.catalogue.len()
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.catalogue.is_empty()
    }

    pub(crate) fn starred_count(&self) -> usize {
        self.catalogue.starred_count()
    }

    pub(crate) fn find(&self, id: &ItemId) -> Option<&Entry> {
        self.catalogue.find(id)
    }

    /// Appends an image and the entry naming it, under one commit. An image
    /// whose bytes are already in the library is left alone and its existing
    /// id returned.
    pub(crate) fn add(
        &mut self,
        name: &str,
        original_mtime: u64,
        bytes: &[u8],
    ) -> Result<ItemId, LibraryError> {
        let hash = content_hash(bytes);

        if let Some(existing) = self.catalogue.find_by_content(&hash) {
            return Ok(existing.id);
        }

        let imported = self.thumbnail_writer()?.append_item(
            name.to_owned(),
            original_mtime,
            bytes.to_vec(),
            hash,
            None,
        )?;
        let id = imported.entry.id;
        self.catalogue.insert(imported.entry);
        Ok(id)
    }

    pub(crate) fn set_star(&mut self, id: &ItemId, starred: bool) -> Result<(), LibraryError> {
        if self.catalogue.find(id).is_none() {
            return Err(LibraryError::NoSuchItem);
        }

        let star = StarRecord { id: *id, starred };
        self.append(&[PendingRecord {
            kind: RecordKind::Star,
            plaintext: star.encode(),
        }])?;

        self.catalogue.set_star(id, starred);

        Ok(())
    }

    pub(crate) fn remove(&mut self, id: &ItemId) -> Result<(), LibraryError> {
        if self.catalogue.find(id).is_none() {
            return Err(LibraryError::NoSuchItem);
        }

        self.append(&[PendingRecord {
            kind: RecordKind::Remove,
            plaintext: id.to_vec(),
        }])?;

        self.catalogue.remove(id);

        Ok(())
    }

    pub(crate) fn pads_blobs(&self) -> bool {
        self.pad_blobs
    }

    pub(crate) fn file_len(&self) -> u64 {
        self.file.metadata().map(|meta| meta.len()).unwrap_or(0)
    }

    pub(crate) fn reclaimable_bytes(&self) -> u64 {
        compact::reclaimable(
            self.file_len(),
            self.catalogue.entries(),
            self.catalogue.person_details(),
            self.pad_blobs,
        )
    }

    pub(crate) fn change_password(&mut self, password: &str) -> Result<(), LibraryError> {
        let mut header = [0u8; HEADER_LEN];
        read_exact_at(&self.file, &mut header, 0)?;

        let params = KdfParams::default();
        let salt = random_bytes::<SALT_LEN>();

        header[KDF_AT..KDF_AT + 16].copy_from_slice(&encode_kdf_params(params));
        header[SALT_AT..SALT_AT + SALT_LEN].copy_from_slice(&salt);

        let kek = derive_kek(password, &salt, params)?;
        let wrap_nonce = random_bytes::<NONCE_LEN>();
        let wrapped = seal(
            &kek,
            &wrap_nonce,
            &header[..HEADER_AAD_LEN],
            self.master.as_slice(),
        )?;

        header[WRAP_NONCE_AT..WRAP_NONCE_AT + NONCE_LEN].copy_from_slice(&wrap_nonce);
        header[WRAPPED_KEY_AT..WRAPPED_KEY_AT + WRAPPED_KEY_LEN].copy_from_slice(&wrapped);

        write_all_at(&self.file, &header[..COMMIT_BLOCK_AT], 0)?;
        self.file.sync_all()?;

        Ok(())
    }

    pub(crate) fn compact(&mut self) -> Result<compact::Compacted, LibraryError> {
        self.compact_with_progress(&AtomicUsize::new(0))
    }

    pub(crate) fn compact_with_progress(
        &mut self,
        progress: &AtomicUsize,
    ) -> Result<compact::Compacted, LibraryError> {
        let append_state = Arc::clone(&self.append);
        let mut append = append_state
            .lock()
            .map_err(|_| LibraryError::Corrupt("the library write state is unavailable"))?;
        compaction_stage::check_file(&self.path, &self.file)?;
        let bytes_before = self.file_len();

        let mut header = [0u8; HEADER_LEN];
        read_exact_at(&self.file, &mut header, 0)?;
        // A worker can release the append lock before the foreground receives
        // its catalogue changes. Never rewrite from that older snapshot.
        let pending = || -> LibraryError {
            std::io::Error::new(
                std::io::ErrorKind::WouldBlock,
                "Vault changes are pending. Finish background work or reopen before compacting.",
            )
            .into()
        };
        if read_commit(&header, &self.library_id, &self.keys)? != append.commit {
            return Err(pending());
        }
        let replayed = replay(&self.file, &self.library_id, &self.keys, &append.commit)?;
        if replayed.entries() != self.catalogue.entries()
            || replayed.person_details() != self.catalogue.person_details()
        {
            return Err(pending());
        }
        header[COMMIT_BLOCK_AT..].fill(0);
        header[format::FLAGS_AT..format::FLAGS_AT + 4]
            .copy_from_slice(&(if self.pad_blobs { FLAG_PAD_BLOBS } else { 0 }).to_le_bytes());

        let (stage, replacement) = compaction_stage::Stage::new(&self.path)?;
        let (commit, entries) = compact::rewrite(
            compact::Rewrite {
                source: &self.file,
                header: &header,
                library_id: &self.library_id,
                keys: &self.keys,
                entries: self.catalogue.entries(),
                person_details: self.catalogue.person_details(),
                padded: self.pad_blobs,
                progress,
            },
            &replacement,
        )?;
        stage.install(&self.file, &replacement)?;

        // The replacement was leased before publication; never reopen by name.
        self.file = replacement;
        append.commit = commit;
        append.epoch = append.epoch.wrapping_add(1);
        drop(append);
        self.catalogue.replace_all(entries.clone());

        Ok(compact::Compacted {
            commit,
            entries,
            bytes_before,
            bytes_after: self.file_len(),
        })
    }

    pub(crate) fn blob(&self, id: &ItemId) -> Result<Vec<u8>, LibraryError> {
        let entry = self.catalogue.find(id).ok_or(LibraryError::NoSuchItem)?;

        read_blob(
            &self.file,
            &self.library_id,
            &self.keys,
            entry.blob_offset,
            entry.blob_len,
        )
    }

    fn append(&mut self, records: &[PendingRecord]) -> Result<(), LibraryError> {
        let mut append = self.append_state()?;
        let (commit, _) = append_group(
            &self.file,
            &self.library_id,
            &self.keys,
            append.commit,
            records,
            self.pad_blobs,
        )?;

        append.commit = commit;

        Ok(())
    }

    fn append_state(&self) -> Result<MutexGuard<'_, AppendState>, LibraryError> {
        self.append
            .lock()
            .map_err(|_| LibraryError::Corrupt("the library write state is unavailable"))
    }
}

impl ItemWriter {
    pub(crate) fn store(
        self,
        thumbnails: Vec<ThumbnailWrite>,
    ) -> Result<Vec<StoredThumbnail>, LibraryError> {
        if thumbnails.is_empty() {
            return Ok(Vec::new());
        }

        let mut append = self
            .append
            .lock()
            .map_err(|_| LibraryError::Corrupt("the library write state is unavailable"))?;

        if append.epoch != self.epoch {
            return Err(LibraryError::StaleWriter);
        }

        let mut offset = append.commit.log_len;
        let mut records = Vec::with_capacity(thumbnails.len() * 2);
        let mut stored = Vec::with_capacity(thumbnails.len());

        for thumbnail in thumbnails {
            let len = thumbnail.jpeg.len() as u64;
            let thumb_offset = offset;
            offset += writer::record_len(thumbnail.jpeg.len(), false);

            let entry = ThumbEntryRecord {
                id: thumbnail.id,
                offset: thumb_offset,
                len,
                width: thumbnail.width,
                height: thumbnail.height,
            };
            let encoded_entry = entry.encode();
            offset += writer::record_len(encoded_entry.len(), false);

            records.push(PendingRecord {
                kind: RecordKind::Thumb,
                plaintext: thumbnail.jpeg,
            });
            records.push(PendingRecord {
                kind: RecordKind::ThumbEntry,
                plaintext: encoded_entry,
            });
            stored.push(StoredThumbnail {
                id: thumbnail.id,
                offset: thumb_offset,
                len,
            });
        }

        let (commit, _) = append_group(
            &self.file,
            &self.library_id,
            &self.keys,
            append.commit,
            &records,
            self.pad_blobs,
        )?;
        append.commit = commit;

        Ok(stored)
    }
}

impl EmbeddingWriter {
    pub(crate) fn store(
        self,
        embeddings: Vec<EmbeddingWrite>,
    ) -> Result<Vec<StoredEmbedding>, LibraryError> {
        if embeddings.is_empty() {
            return Ok(Vec::new());
        }

        let mut append = self
            .append
            .lock()
            .map_err(|_| LibraryError::Corrupt("the library write state is unavailable"))?;

        if append.epoch != self.epoch {
            return Err(LibraryError::StaleWriter);
        }

        let mut offset = append.commit.log_len;
        let mut records = Vec::with_capacity(embeddings.len() * 2);
        let mut stored = Vec::with_capacity(embeddings.len());

        for embedding in embeddings {
            let len = embedding.vector.len() as u64;
            let embed_offset = offset;
            offset += writer::record_len(embedding.vector.len(), false);

            let entry = EmbedEntryRecord {
                id: embedding.id,
                offset: embed_offset,
                len,
                model_id: embedding.model_id,
                revision: embedding.revision,
                dim: embedding.dim,
                dtype: embedding.dtype,
                schema: embedding.schema,
            };
            let encoded_entry = entry.encode();
            offset += writer::record_len(encoded_entry.len(), false);

            records.push(PendingRecord {
                kind: RecordKind::Embed,
                plaintext: embedding.vector,
            });
            records.push(PendingRecord {
                kind: RecordKind::EmbedEntry,
                plaintext: encoded_entry,
            });
            stored.push(StoredEmbedding {
                id: embedding.id,
                embedding: Embedding {
                    offset: embed_offset,
                    len,
                    model_id: embedding.model_id,
                    revision: embedding.revision,
                    dim: embedding.dim,
                    dtype: embedding.dtype,
                    schema: embedding.schema,
                },
            });
        }

        let (commit, _) = append_group(
            &self.file,
            &self.library_id,
            &self.keys,
            append.commit,
            &records,
            self.pad_blobs,
        )?;
        append.commit = commit;

        Ok(stored)
    }
}

fn read_commit(
    header: &[u8; HEADER_LEN],
    library_id: &LibraryId,
    keys: &Keys,
) -> Result<Commit, LibraryError> {
    let block = &header[COMMIT_BLOCK_AT..COMMIT_BLOCK_AT + COMMIT_BLOCK_LEN];

    let mut nonce = [0u8; NONCE_LEN];
    nonce.copy_from_slice(&block[..NONCE_LEN]);

    let plaintext = open(
        &keys.commit,
        &nonce,
        &writer::commit_aad(library_id),
        &block[NONCE_LEN..],
    )?;
    let commit = Commit::decode(&plaintext)?;

    if commit.log_len < HEADER_LEN as u64 {
        return Err(LibraryError::Corrupt("commit points inside the header"));
    }

    Ok(commit)
}

fn now_seconds() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|elapsed| elapsed.as_secs())
        .unwrap_or(0)
}

#[cfg(test)]
mod face_edit_tests;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vault::catalogue::Entry;
    use crate::vault::crypto::TAG_LEN;
    use crate::vault::format::{HASH_LEN, MAX_CONCEPT_NAME, RECORD_HEADER_LEN};

    #[test]
    fn vaults_get_an_extension_and_open_without_one() {
        for (name, expected) in [
            ("Private", "Private.pvlib"),
            ("Trip 2.5", "Trip 2.5.pvlib"),
            ("Private.PVLIB", "Private.PVLIB"),
        ] {
            assert_eq!(with_extension(name.into()), Path::new(expected));
        }
        let dir = tempfile::tempdir().unwrap();
        let vault = dir.path().join("Private");
        let params = KdfParams {
            m_cost: 8,
            t_cost: 1,
            p_cost: 1,
            ..KdfParams::default()
        };
        Library::create_with(&vault, "password", params, false).unwrap();
        assert!(is_vault_file(&vault));
        let other = dir.path().join("notes");
        std::fs::write(&other, "not a vault").unwrap();
        assert!(!is_vault_file(&other));
        assert!(!is_vault_file(dir.path()));
    }

    struct TempLibrary(PathBuf);

    impl TempLibrary {
        fn new() -> Self {
            let name = format!(
                "pvlib-test-{}.pvlib",
                u128::from_le_bytes(random_bytes::<16>())
            );
            Self(std::env::temp_dir().join(name))
        }

        fn path(&self) -> &Path {
            &self.0
        }

        fn len(&self) -> u64 {
            std::fs::metadata(&self.0)
                .map(|meta| meta.len())
                .unwrap_or(0)
        }

        fn bytes(&self) -> Vec<u8> {
            std::fs::read(&self.0).unwrap()
        }

        fn overwrite(&self, bytes: &[u8]) {
            std::fs::write(&self.0, bytes).unwrap();
        }
    }

    impl Drop for TempLibrary {
        fn drop(&mut self) {
            let _ = std::fs::remove_file(&self.0);
        }
    }

    fn cheap() -> KdfParams {
        KdfParams {
            m_cost: 8,
            t_cost: 1,
            ..KdfParams::default()
        }
    }

    fn create(temp: &TempLibrary) -> Library {
        Library::create_with(temp.path(), "correct horse", cheap(), false).unwrap()
    }

    fn unlock(temp: &TempLibrary) -> Result<Library, LibraryError> {
        Library::unlock(temp.path(), "correct horse")
    }

    #[cfg(unix)]
    #[test]
    fn reopening_tolerates_a_briefly_retained_writer_descriptor() {
        let temp = TempLibrary::new();
        let library = create(&temp);
        let inherited = library.file.try_clone().unwrap();
        drop(library);
        std::thread::scope(|scope| {
            scope.spawn(move || {
                std::thread::sleep(std::time::Duration::from_millis(3));
                drop(inherited);
            });
            let reopened = unlock(&temp).unwrap();
            assert!(reopened.is_empty());
        });
    }

    #[test]
    fn writer_lease_covers_aliases_and_compaction_but_allows_readers() {
        let temp = TempLibrary::new();
        let mut library = create(&temp);
        let id = library.add("test", 1, b"file").unwrap();
        let reader = library.reader().unwrap();
        let busy = |path: &Path| {
            assert!(matches!(Library::unlock(path, "correct horse"),
            Err(LibraryError::Io(e)) if e.kind() == std::io::ErrorKind::WouldBlock))
        };
        busy(temp.path());
        let alias = TempLibrary::new();
        std::fs::hard_link(temp.path(), alias.path()).unwrap();
        busy(alias.path());
        std::fs::remove_file(alias.path()).unwrap();
        library.compact().unwrap();
        busy(temp.path());
        assert_eq!(reader.bytes(&id).unwrap(), b"file");
        drop(library);
        let reopened = unlock(&temp).unwrap();
        busy(temp.path());
        assert_eq!(reopened.blob(&id).unwrap(), b"file");
    }

    #[test]
    fn a_new_library_is_256_bytes() {
        let temp = TempLibrary::new();
        let library = create(&temp);

        assert!(library.is_empty());
        assert_eq!(temp.len(), HEADER_LEN as u64);
    }

    #[test]
    fn a_wrong_password_does_not_unlock() {
        let temp = TempLibrary::new();
        create(&temp);

        let opened = Library::unlock(temp.path(), "wrong horse");

        assert!(matches!(opened, Err(LibraryError::WrongPassword)));
    }

    #[test]
    fn excessive_kdf_costs_in_the_header_are_refused_before_derivation() {
        use crate::vault::crypto::{MAX_M_COST, MAX_P_COST, MAX_T_COST};

        let temp = TempLibrary::new();
        drop(create(&temp));
        let original = temp.bytes();

        // One step over each limit, with the other costs left cheap.
        for (field, value) in [
            (4, MAX_M_COST + 1),
            (8, MAX_T_COST + 1),
            (12, MAX_P_COST + 1),
        ] {
            let mut crafted = original.clone();
            crafted[KDF_AT + field..KDF_AT + field + 4].copy_from_slice(&value.to_le_bytes());
            temp.overwrite(&crafted);
            assert!(matches!(unlock(&temp), Err(LibraryError::Kdf(detail))
                if detail.contains("more memory or work")));
        }

        temp.overwrite(&original);
        assert!(unlock(&temp).is_ok());
    }

    #[test]
    fn a_file_that_is_not_a_library_is_refused() {
        let temp = TempLibrary::new();
        temp.overwrite(b"just some bytes that are not a library at all, honestly");

        assert!(matches!(unlock(&temp), Err(LibraryError::NotALibrary)));
    }

    #[test]
    fn an_image_survives_a_lock_and_unlock() {
        let temp = TempLibrary::new();
        let photo = vec![7u8; 4096];

        let id = {
            let mut library = create(&temp);
            library.add("x-ray.png", 1_600_000_000, &photo).unwrap()
        };

        let library = unlock(&temp).unwrap();

        assert_eq!(library.len(), 1);
        assert_eq!(library.blob(&id).unwrap(), photo);
        assert_eq!(library.entries()[0].name, "x-ray.png");
        assert_eq!(library.entries()[0].original_mtime, 1_600_000_000);
    }

    #[test]
    fn several_images_keep_the_order_they_were_added_in() {
        let temp = TempLibrary::new();

        {
            let mut library = create(&temp);
            for index in 0..5u8 {
                library
                    .add(&format!("{index}.png"), 0, &[index; 512])
                    .unwrap();
            }
        }

        let library = unlock(&temp).unwrap();
        let names: Vec<&str> = library
            .entries()
            .iter()
            .map(|entry| entry.name.as_str())
            .collect();

        assert_eq!(names, ["0.png", "1.png", "2.png", "3.png", "4.png"]);
    }

    #[test]
    fn the_same_bytes_added_twice_are_stored_once() {
        let temp = TempLibrary::new();
        let photo = vec![3u8; 1024];

        let mut library = create(&temp);
        let first = library.add("a.png", 0, &photo).unwrap();
        let size_after_first = temp.len();
        let second = library.add("a-copy.png", 0, &photo).unwrap();

        assert_eq!(first, second);
        assert_eq!(library.len(), 1);
        assert_eq!(temp.len(), size_after_first);
    }

    #[test]
    fn a_star_survives_a_lock_and_unlock() {
        let temp = TempLibrary::new();

        let id = {
            let mut library = create(&temp);
            let id = library.add("a.png", 0, &[1u8; 64]).unwrap();
            library.set_star(&id, true).unwrap();
            id
        };

        let library = unlock(&temp).unwrap();

        assert!(library.find(&id).unwrap().starred);
        assert_eq!(library.starred_count(), 1);
    }

    #[test]
    fn starring_twice_leaves_one_entry_starred() {
        let temp = TempLibrary::new();

        let id = {
            let mut library = create(&temp);
            let id = library.add("a.png", 0, &[1u8; 64]).unwrap();
            library.set_star(&id, true).unwrap();
            library.set_star(&id, true).unwrap();
            id
        };

        let library = unlock(&temp).unwrap();

        assert_eq!(library.len(), 1);
        assert_eq!(library.starred_count(), 1);
        assert!(library.find(&id).unwrap().starred);
    }

    #[test]
    fn the_last_star_written_wins_after_a_reopen() {
        let temp = TempLibrary::new();

        let id = {
            let mut library = create(&temp);
            let id = library.add("a.png", 0, &[1u8; 64]).unwrap();
            library.set_star(&id, true).unwrap();
            library.set_star(&id, false).unwrap();
            id
        };

        assert!(!unlock(&temp).unwrap().find(&id).unwrap().starred);
    }

    #[test]
    fn a_star_costs_sixty_five_bytes_on_disk() {
        let temp = TempLibrary::new();
        let mut library = create(&temp);
        let id = library.add("a.png", 0, &[1u8; 64]).unwrap();

        let before = temp.len();
        library.set_star(&id, true).unwrap();

        assert_eq!(temp.len() - before, 65);
    }

    #[test]
    fn a_removed_image_is_gone_after_a_reopen() {
        let temp = TempLibrary::new();

        let id = {
            let mut library = create(&temp);
            let id = library.add("a.png", 0, &[1u8; 64]).unwrap();
            library.add("b.png", 0, &[2u8; 64]).unwrap();
            library.remove(&id).unwrap();
            id
        };

        let library = unlock(&temp).unwrap();

        assert_eq!(library.len(), 1);
        assert!(library.find(&id).is_none());
    }

    #[test]
    fn a_torn_append_is_ignored_on_the_next_unlock() {
        let temp = TempLibrary::new();

        let id = {
            let mut library = create(&temp);
            library.add("a.png", 0, &[1u8; 256]).unwrap()
        };

        let mut bytes = temp.bytes();
        bytes.extend_from_slice(&[0xAB; 900]);
        temp.overwrite(&bytes);

        let library = unlock(&temp).unwrap();

        assert_eq!(library.len(), 1);
        assert_eq!(library.blob(&id).unwrap(), vec![1u8; 256]);
    }

    #[test]
    fn a_truncated_log_is_detected() {
        let temp = TempLibrary::new();

        {
            let mut library = create(&temp);
            library.add("a.png", 0, &[1u8; 256]).unwrap();
        }

        let bytes = temp.bytes();
        temp.overwrite(&bytes[..bytes.len() - 40]);

        assert!(matches!(unlock(&temp), Err(LibraryError::Truncated { .. })));
    }

    #[test]
    fn a_tampered_blob_tag_is_caught_by_the_chain_at_unlock() {
        let temp = TempLibrary::new();

        {
            let mut library = create(&temp);
            library.add("a.png", 0, &[1u8; 256]).unwrap();
        }

        let mut bytes = temp.bytes();
        let payload_len = u32::from_le_bytes([
            bytes[HEADER_LEN],
            bytes[HEADER_LEN + 1],
            bytes[HEADER_LEN + 2],
            bytes[HEADER_LEN + 3],
        ]) as usize;
        let tag_at = HEADER_LEN + RECORD_HEADER_LEN + payload_len - TAG_LEN;
        bytes[tag_at] ^= 1;
        temp.overwrite(&bytes);

        assert!(matches!(unlock(&temp), Err(LibraryError::Corrupt(_))));
    }

    #[test]
    fn a_tampered_blob_body_is_caught_when_the_image_is_opened() {
        let temp = TempLibrary::new();

        let id = {
            let mut library = create(&temp);
            library.add("a.png", 0, &[1u8; 256]).unwrap()
        };

        let mut bytes = temp.bytes();
        bytes[HEADER_LEN + RECORD_HEADER_LEN] ^= 1;
        temp.overwrite(&bytes);

        let library = unlock(&temp).unwrap();

        assert!(library.blob(&id).is_err());
    }

    #[test]
    fn a_reordered_record_is_rejected() {
        let temp = TempLibrary::new();

        let (first, second) = {
            let mut library = create(&temp);
            let first = library.add("a.png", 0, &[1u8; 64]).unwrap();
            let second = library.add("b.png", 0, &[2u8; 64]).unwrap();
            library.set_star(&first, true).unwrap();
            library.set_star(&second, true).unwrap();
            (first, second)
        };

        assert_ne!(first, second);

        let bytes = temp.bytes();
        let star_len = 65;
        let last = bytes.len() - star_len;
        let previous = last - star_len;

        let mut swapped = bytes.clone();
        swapped[previous..last].copy_from_slice(&bytes[last..]);
        swapped[last..].copy_from_slice(&bytes[previous..last]);
        temp.overwrite(&swapped);

        assert!(matches!(unlock(&temp), Err(LibraryError::Corrupt(_))));
    }

    #[test]
    fn a_header_with_tampered_kdf_parameters_does_not_unlock() {
        let temp = TempLibrary::new();
        create(&temp);

        let mut bytes = temp.bytes();
        bytes[KDF_AT + 4] ^= 0x10;
        temp.overwrite(&bytes);

        assert!(unlock(&temp).is_err());
    }

    #[test]
    fn two_libraries_made_with_the_same_password_have_different_keys() {
        let first = TempLibrary::new();
        let second = TempLibrary::new();
        create(&first);
        create(&second);

        let first_bytes = first.bytes();
        let second_bytes = second.bytes();

        assert_ne!(
            first_bytes[LIBRARY_ID_AT..LIBRARY_ID_AT + LIBRARY_ID_LEN],
            second_bytes[LIBRARY_ID_AT..LIBRARY_ID_AT + LIBRARY_ID_LEN]
        );
        assert_ne!(
            first_bytes[SALT_AT..SALT_AT + SALT_LEN],
            second_bytes[SALT_AT..SALT_AT + SALT_LEN]
        );
        assert_ne!(
            first_bytes[WRAPPED_KEY_AT..WRAPPED_KEY_AT + WRAPPED_KEY_LEN],
            second_bytes[WRAPPED_KEY_AT..WRAPPED_KEY_AT + WRAPPED_KEY_LEN]
        );
    }

    #[test]
    fn an_images_bytes_do_not_appear_in_the_file() {
        let temp = TempLibrary::new();
        let photo: Vec<u8> = (0..=255u8).cycle().take(4096).collect();

        {
            let mut library = create(&temp);
            library.add("secret.png", 0, &photo).unwrap();
        }

        let bytes = temp.bytes();
        let needle = &photo[100..164];

        assert!(!bytes.windows(needle.len()).any(|window| window == needle));
    }

    #[test]
    fn a_filename_does_not_appear_in_the_file() {
        let temp = TempLibrary::new();

        {
            let mut library = create(&temp);
            library.add("dental-x-ray-2026.png", 0, &[1u8; 64]).unwrap();
        }

        let bytes = temp.bytes();
        let needle = b"dental-x-ray-2026";

        assert!(!bytes.windows(needle.len()).any(|window| window == needle));
    }

    #[test]
    fn a_libraries_content_hash_finds_a_duplicate_across_a_reopen() {
        let temp = TempLibrary::new();
        let photo = vec![9u8; 2048];

        let first = {
            let mut library = create(&temp);
            library.add("a.png", 0, &photo).unwrap()
        };

        let mut library = unlock(&temp).unwrap();
        let second = library.add("a-again.png", 0, &photo).unwrap();

        assert_eq!(first, second);
        assert_eq!(library.len(), 1);
    }

    #[test]
    fn an_empty_image_round_trips() {
        let temp = TempLibrary::new();

        let id = {
            let mut library = create(&temp);
            library.add("empty.bin", 0, &[]).unwrap()
        };

        assert_eq!(unlock(&temp).unwrap().blob(&id).unwrap(), Vec::<u8>::new());
    }

    #[test]
    fn a_non_image_file_is_stored_and_returned_verbatim() {
        let temp = TempLibrary::new();
        let pdf = b"%PDF-1.7\nnot really a pdf but bytes are bytes\n%%EOF".to_vec();

        let id = {
            let mut library = create(&temp);
            library.add("scan-report.pdf", 0, &pdf).unwrap()
        };

        assert_eq!(unlock(&temp).unwrap().blob(&id).unwrap(), pdf);
    }

    #[test]
    fn compaction_preserves_every_entry_and_star() {
        let temp = TempLibrary::new();
        let mut library = create(&temp);

        let mut ids = Vec::new();
        for shade in 1..=6u8 {
            ids.push(
                library
                    .add(&format!("{shade}.png"), u64::from(shade), &[shade; 900])
                    .unwrap(),
            );
        }

        library.set_star(&ids[1], true).unwrap();
        library.set_star(&ids[4], true).unwrap();
        library.set_star(&ids[4], false).unwrap();
        library.set_star(&ids[4], true).unwrap();
        library.remove(&ids[2]).unwrap();

        let before: Vec<Entry> = library.entries().to_vec();
        let result = library.compact().unwrap();

        assert_eq!(result.entries.len(), 5);
        assert!(result.bytes_after < result.bytes_before);
        drop(library);

        let reopened = Library::unlock(temp.path(), "correct horse").unwrap();

        assert_eq!(reopened.len(), before.len());
        assert_eq!(reopened.starred_count(), 2);

        for entry in &before {
            let found = reopened.find(&entry.id).expect("entry survives compaction");

            assert_eq!(found.name, entry.name);
            assert_eq!(found.starred, entry.starred);
            assert_eq!(found.content_hash, entry.content_hash);
            assert_eq!(found.original_mtime, entry.original_mtime);
            assert_eq!(
                reopened.blob(&entry.id).unwrap(),
                vec![entry.original_mtime as u8; 900]
            );
        }

        assert!(
            reopened.find(&ids[2]).is_none(),
            "the removed image stays gone"
        );
    }

    #[test]
    fn a_compaction_interrupted_halfway_leaves_the_original_untouched() {
        let temp = TempLibrary::new();
        let mut library = create(&temp);
        library.add("a.png", 0, &[1u8; 500]).unwrap();
        library.add("b.png", 0, &[2u8; 500]).unwrap();

        let original = temp.bytes();

        let mut header = [0u8; HEADER_LEN];
        read_exact_at(&library.file, &mut header, 0).unwrap();
        let scratch = compact::scratch_path(temp.path());

        let mut broken = library.catalogue.entries().to_vec();
        broken[1].blob_offset = 999_999;

        let failed = compact::rewrite(
            compact::Rewrite {
                source: &library.file,
                header: &header,
                library_id: &library.library_id,
                keys: &library.keys,
                entries: &broken,
                person_details: &std::collections::HashMap::new(),
                padded: false,
                progress: &std::sync::atomic::AtomicUsize::new(0),
            },
            &open_writer(&scratch, true).unwrap(),
        );

        assert!(failed.is_err(), "a bad offset should stop the rewrite");
        let _ = std::fs::remove_file(&scratch);

        assert_eq!(temp.bytes(), original, "the library must be byte-identical");
        drop(library);

        let reopened = Library::unlock(temp.path(), "correct horse").unwrap();
        assert_eq!(reopened.len(), 2);
    }

    #[test]
    fn compacting_a_library_with_nothing_to_reclaim_keeps_everything() {
        let temp = TempLibrary::new();
        let mut library = create(&temp);
        library.add("a.png", 0, &[1u8; 400]).unwrap();

        let result = library.compact().unwrap();

        assert_eq!(result.entries.len(), 1);
        drop(library);
        assert_eq!(
            Library::unlock(temp.path(), "correct horse").unwrap().len(),
            1
        );
    }

    #[test]
    fn compaction_refuses_stale_person_details() {
        let temp = TempLibrary::new();
        let mut library = create(&temp);
        library
            .set_person_details(
                42,
                PersonDetails {
                    birth_date: Some("1990-01-02".into()),
                    death_date: None,
                    profile_image: None,
                },
            )
            .unwrap();
        // Simulate a worker that appended details and released the write lock
        // before the foreground applied the same catalogue update.
        library.catalogue.set_person_details(42, None);

        let error = match library.compact() {
            Err(error) => error,
            Ok(_) => panic!("compaction accepted stale person details"),
        };
        assert!(
            matches!(&error, LibraryError::Io(error) if error.kind() == std::io::ErrorKind::WouldBlock),
            "{error:?}"
        );
    }

    #[test]
    fn compacting_an_empty_library_returns_it_to_its_header() {
        let temp = TempLibrary::new();
        let mut library = create(&temp);
        let id = library.add("a.png", 0, &[1u8; 400]).unwrap();
        library.remove(&id).unwrap();

        library.compact().unwrap();

        assert_eq!(temp.len(), HEADER_LEN as u64);
        drop(library);
        assert!(
            Library::unlock(temp.path(), "correct horse")
                .unwrap()
                .is_empty()
        );
    }

    #[test]
    fn a_changed_password_opens_the_library_and_the_old_one_does_not() {
        let temp = TempLibrary::new();
        let id = {
            let mut library = create(&temp);
            let id = library.add("a.png", 0, &[7u8; 300]).unwrap();
            library.set_star(&id, true).unwrap();
            library.change_password("a whole new horse").unwrap();
            id
        };

        assert!(matches!(
            Library::unlock(temp.path(), "correct horse"),
            Err(LibraryError::WrongPassword)
        ));

        let reopened = Library::unlock(temp.path(), "a whole new horse").unwrap();

        assert_eq!(reopened.blob(&id).unwrap(), vec![7u8; 300]);
        assert!(reopened.find(&id).unwrap().starred);
    }

    #[test]
    fn changing_a_password_does_not_rewrite_the_photos() {
        let temp = TempLibrary::new();
        let mut library = create(&temp);
        library.add("a.png", 0, &[7u8; 300]).unwrap();

        let before = temp.bytes();
        library.change_password("a whole new horse").unwrap();
        let after = temp.bytes();

        assert_eq!(before.len(), after.len());
        assert_eq!(
            before[COMMIT_BLOCK_AT..],
            after[COMMIT_BLOCK_AT..],
            "only the header's key material should change",
        );
    }

    #[test]
    fn a_padded_library_hides_the_size_of_what_it_holds() {
        let plain = TempLibrary::new();
        let padded = TempLibrary::new();

        let awkward = vec![3u8; 100_003];

        Library::create_with(plain.path(), "correct horse", cheap(), false)
            .unwrap()
            .add("a.png", 0, &awkward)
            .unwrap();

        Library::create_with(padded.path(), "correct horse", cheap(), true)
            .unwrap()
            .add("a.png", 0, &awkward)
            .unwrap();

        assert!(padded.len() > plain.len(), "padding should round up");
        assert!(
            padded.len() < plain.len() + plain.len() / 4,
            "padding should stay well under a quarter",
        );
    }

    #[test]
    fn a_padded_blob_comes_back_at_its_true_length() {
        let temp = TempLibrary::new();
        let awkward: Vec<u8> = (0..=255u8).cycle().take(100_003).collect();

        let id = {
            let mut library =
                Library::create_with(temp.path(), "correct horse", cheap(), true).unwrap();
            library.add("a.png", 0, &awkward).unwrap()
        };

        let reopened = Library::unlock(temp.path(), "correct horse").unwrap();

        assert_eq!(reopened.blob(&id).unwrap(), awkward);
        assert!(reopened.pads_blobs());
    }

    #[test]
    fn padding_survives_compaction() {
        let temp = TempLibrary::new();
        let awkward = vec![5u8; 50_001];

        let mut library =
            Library::create_with(temp.path(), "correct horse", cheap(), true).unwrap();
        let id = library.add("a.png", 0, &awkward).unwrap();
        library.compact().unwrap();
        drop(library);

        let reopened = Library::unlock(temp.path(), "correct horse").unwrap();

        assert!(reopened.pads_blobs());
        assert_eq!(reopened.blob(&id).unwrap(), awkward);
    }

    #[test]
    fn a_thumbnail_survives_a_lock_and_unlock() {
        let temp = TempLibrary::new();
        let jpeg = vec![0xAB; 15_000];

        let id = {
            let mut library = create(&temp);
            let id = library.add("a.png", 0, &[1u8; 4096]).unwrap();
            library.set_thumbnail(&id, 256, 171, &jpeg).unwrap();
            id
        };

        let reopened = Library::unlock(temp.path(), "correct horse").unwrap();
        let entry = reopened.find(&id).unwrap();

        assert!(entry.thumb.is_some());
        assert_eq!(reopened.thumbnail_count(), 1);

        let reader = reopened.reader().unwrap();
        assert_eq!(reader.thumbnail_bytes(&id).unwrap(), jpeg);
    }

    #[test]
    fn a_background_batch_shares_the_append_cursor_with_regular_writes() {
        let temp = TempLibrary::new();
        let mut library = create(&temp);
        let first = library.add("a.png", 0, &[1u8; 4096]).unwrap();
        let second = library.add("b.png", 0, &[2u8; 4096]).unwrap();
        let writer = library.thumbnail_writer().unwrap();

        library.set_star(&first, true).unwrap();
        let stored = writer
            .store(vec![
                ThumbnailWrite {
                    id: first,
                    width: 256,
                    height: 171,
                    jpeg: vec![3u8; 1200],
                },
                ThumbnailWrite {
                    id: second,
                    width: 171,
                    height: 256,
                    jpeg: vec![4u8; 1400],
                },
            ])
            .unwrap();
        stored
            .iter()
            .copied()
            .for_each(|thumbnail| library.remember_thumbnail(thumbnail));
        drop(library);

        let reopened = Library::unlock(temp.path(), "correct horse").unwrap();
        let reader = reopened.reader().unwrap();

        assert!(reopened.find(&first).unwrap().starred);
        assert_eq!(reader.thumbnail_bytes(&first).unwrap(), vec![3u8; 1200]);
        assert_eq!(reader.thumbnail_bytes(&second).unwrap(), vec![4u8; 1400]);
    }

    #[test]
    fn a_thumbnail_writer_from_before_compaction_cannot_touch_the_old_file() {
        let temp = TempLibrary::new();
        let mut library = create(&temp);
        let id = library.add("a.png", 0, &[1u8; 4096]).unwrap();
        let writer = library.thumbnail_writer().unwrap();

        library.compact().unwrap();

        assert!(matches!(
            writer.store(vec![ThumbnailWrite {
                id,
                width: 16,
                height: 16,
                jpeg: vec![3u8; 300],
            }]),
            Err(LibraryError::StaleWriter),
        ));
        drop(library);

        let reopened = Library::unlock(temp.path(), "correct horse").unwrap();
        assert_eq!(reopened.thumbnail_count(), 0);
    }

    #[test]
    fn a_thumbnail_written_twice_leaves_the_newest() {
        let temp = TempLibrary::new();

        let id = {
            let mut library = create(&temp);
            let id = library.add("a.png", 0, &[1u8; 512]).unwrap();
            library.set_thumbnail(&id, 256, 256, &[1u8; 900]).unwrap();
            library.set_thumbnail(&id, 256, 256, &[2u8; 900]).unwrap();
            id
        };

        let reopened = Library::unlock(temp.path(), "correct horse").unwrap();

        assert_eq!(reopened.thumbnail_count(), 1);
        assert_eq!(
            reopened.reader().unwrap().thumbnail_bytes(&id).unwrap(),
            vec![2u8; 900]
        );
    }

    #[test]
    fn a_thumbnail_for_an_item_that_is_not_there_is_refused() {
        let temp = TempLibrary::new();
        let mut library = create(&temp);

        assert!(matches!(
            library.set_thumbnail(&[9u8; 16], 8, 8, &[1u8; 10]),
            Err(LibraryError::NoSuchItem)
        ));
    }

    fn stub_vector(seed: &[u8]) -> Vec<u8> {
        crate::media::embedding::to_bytes(&crate::media::embedding::embed(seed))
    }

    fn store_embedding(library: &mut Library, id: &ItemId, seed: &[u8]) -> (u64, u64) {
        use crate::media::embedding::{
            DTYPE_F32, SCHEMA_V1, STUB_DIM, STUB_MODEL_ID, STUB_REVISION,
        };

        library
            .set_embedding(EmbeddingWrite {
                id: *id,
                model_id: STUB_MODEL_ID,
                revision: STUB_REVISION,
                dim: STUB_DIM,
                dtype: DTYPE_F32,
                schema: SCHEMA_V1,
                vector: stub_vector(seed),
            })
            .unwrap()
    }

    fn record_payload_lengths(path: &Path) -> Vec<(u8, usize)> {
        let bytes = std::fs::read(path).unwrap();
        let mut found = Vec::new();
        let mut at = HEADER_LEN;

        while at + RECORD_HEADER_LEN <= bytes.len() {
            let payload_len =
                u32::from_le_bytes([bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]])
                    as usize;

            if payload_len == 0 || at + RECORD_HEADER_LEN + payload_len > bytes.len() {
                break;
            }

            found.push((bytes[at + 4], payload_len));
            at += RECORD_HEADER_LEN + payload_len;
        }

        found
    }

    fn record_kinds(path: &Path) -> Vec<u8> {
        let bytes = std::fs::read(path).unwrap();
        let mut kinds = Vec::new();
        let mut at = HEADER_LEN;

        while at + RECORD_HEADER_LEN <= bytes.len() {
            let payload_len =
                u32::from_le_bytes([bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]])
                    as usize;

            if payload_len == 0 || at + RECORD_HEADER_LEN + payload_len > bytes.len() {
                break;
            }

            kinds.push(bytes[at + 4]);
            at += RECORD_HEADER_LEN + payload_len;
        }

        kinds
    }

    #[test]
    fn an_embedding_survives_a_reopen_with_the_metadata_it_was_given() {
        use crate::media::embedding::{
            DTYPE_F32, SCHEMA_V1, STUB_DIM, STUB_MODEL_ID, STUB_REVISION,
        };

        let temp = TempLibrary::new();
        let mut library = create(&temp);

        let id = library.add("one.png", 0, &[1u8; 2048]).unwrap();
        store_embedding(&mut library, &id, b"one.png");
        drop(library);

        let reopened = Library::unlock(temp.path(), "correct horse").unwrap();
        let embed = reopened.entries()[0].embed.unwrap();

        assert_eq!(reopened.embedding_count(), 1);
        assert_eq!(embed.dim, STUB_DIM);
        assert_eq!(embed.model_id, STUB_MODEL_ID);
        assert_eq!(embed.revision, STUB_REVISION);
        assert_eq!(embed.dtype, DTYPE_F32);
        assert_eq!(embed.schema, SCHEMA_V1);
        assert_eq!(embed.len, STUB_DIM as u64 * 4);
    }

    #[test]
    fn an_embedding_reads_back_byte_for_byte() {
        let temp = TempLibrary::new();
        let mut library = create(&temp);

        let id = library.add("one.png", 0, &[1u8; 2048]).unwrap();
        store_embedding(&mut library, &id, b"one.png");

        let reader = library.reader().unwrap();

        assert_eq!(reader.embedding_bytes(&id), Some(stub_vector(b"one.png")));
    }

    #[test]
    fn the_last_embedding_written_wins_after_a_reopen() {
        let temp = TempLibrary::new();
        let mut library = create(&temp);

        let id = library.add("one.png", 0, &[1u8; 2048]).unwrap();
        store_embedding(&mut library, &id, b"first");
        store_embedding(&mut library, &id, b"second");
        drop(library);

        let reopened = Library::unlock(temp.path(), "correct horse").unwrap();
        let reader = reopened.reader().unwrap();

        assert_eq!(reopened.embedding_count(), 1);
        assert_eq!(reader.embedding_bytes(&id), Some(stub_vector(b"second")));
    }

    #[test]
    fn unlocking_does_not_decrypt_the_embeddings_it_walks_past() {
        let temp = TempLibrary::new();
        let mut library = create(&temp);

        for shade in 0..20u8 {
            let id = library
                .add(&format!("{shade}.png"), 0, &[shade; 2048])
                .unwrap();
            store_embedding(&mut library, &id, &[shade; 8]);
        }
        drop(library);

        let reopened = Library::unlock(temp.path(), "correct horse").unwrap();

        assert_eq!(reopened.len(), 20);
        assert_eq!(reopened.embedding_count(), 20);
    }

    #[test]
    fn a_tag_survives_a_reopen_and_can_be_taken_off_again() {
        let temp = TempLibrary::new();
        let mut library = create(&temp);

        let id = library.add("one.png", 0, &[1u8; 2048]).unwrap();
        library.set_concept(&id, "eurorack", true).unwrap();
        library.set_concept(&id, "desk", true).unwrap();
        drop(library);

        let mut reopened = Library::unlock(temp.path(), "correct horse").unwrap();
        assert_eq!(reopened.entries()[0].concepts, vec!["desk", "eurorack"]);
        assert_eq!(
            reopened.concepts(),
            vec![(String::from("desk"), 1), (String::from("eurorack"), 1)]
        );

        reopened.set_concept(&id, "desk", false).unwrap();
        drop(reopened);

        let again = Library::unlock(temp.path(), "correct horse").unwrap();
        assert_eq!(again.entries()[0].concepts, vec!["eurorack"]);
        assert_eq!(again.members_of("eurorack"), vec![id]);
        assert!(again.members_of("desk").is_empty());
    }

    #[test]
    fn grouped_concept_changes_survive_reopen() {
        let temp = TempLibrary::new();
        let mut library = create(&temp);
        let id = library.add("one.png", 0, &[1u8; 2048]).unwrap();
        library
            .set_concepts(
                &id,
                &[
                    ("eurorack".into(), true),
                    ("caption:0000:Hello".into(), true),
                ],
            )
            .unwrap();
        library
            .set_concepts(&id, &[("eurorack".into(), false), ("desk".into(), true)])
            .unwrap();
        drop(library);

        let reopened = Library::unlock(temp.path(), "correct horse").unwrap();
        assert_eq!(
            reopened.entries()[0].concepts,
            vec!["caption:0000:Hello", "desk"]
        );
    }

    #[test]
    fn tagging_the_same_photo_twice_does_not_double_it_up() {
        let temp = TempLibrary::new();
        let mut library = create(&temp);

        let id = library.add("one.png", 0, &[1u8; 2048]).unwrap();
        library.set_concept(&id, "eurorack", true).unwrap();
        library.set_concept(&id, "eurorack", true).unwrap();

        assert_eq!(library.entries()[0].concepts, vec!["eurorack"]);
        assert_eq!(library.members_of("eurorack").len(), 1);
    }

    #[test]
    fn every_tag_record_is_the_same_size_whatever_the_tag_is_called() {
        let temp = TempLibrary::new();
        let mut library = create(&temp);

        let id = library.add("one.png", 0, &[1u8; 2048]).unwrap();
        library.set_concept(&id, "a", true).unwrap();
        library
            .set_concept(&id, &"e".repeat(MAX_CONCEPT_NAME), true)
            .unwrap();
        drop(library);

        let sizes: Vec<usize> = record_payload_lengths(temp.path())
            .into_iter()
            .filter(|(kind, _)| *kind == RecordKind::Concept.as_byte())
            .map(|(_, len)| len)
            .collect();

        assert_eq!(sizes.len(), 2);
        assert_eq!(
            sizes[0], sizes[1],
            "tag names must not be readable from a locked library by their length",
        );
    }

    #[test]
    fn a_tag_that_is_too_long_or_empty_is_refused_with_a_reason() {
        let temp = TempLibrary::new();
        let mut library = create(&temp);

        let id = library.add("one.png", 0, &[1u8; 2048]).unwrap();

        let long = library.set_concept(&id, &"e".repeat(MAX_CONCEPT_NAME + 1), true);
        assert!(matches!(long, Err(LibraryError::TagTooLong { .. })));
        assert!(long.unwrap_err().to_string().contains("64"));

        let empty = library.set_concept(&id, "   ", true);
        assert!(matches!(empty, Err(LibraryError::EmptyTag)));
        assert!(!empty.unwrap_err().to_string().is_empty());

        assert!(library.entries()[0].concepts.is_empty());
    }

    #[test]
    fn tags_survive_compaction() {
        let temp = TempLibrary::new();
        let mut library = create(&temp);

        let mut ids = Vec::new();
        for shade in 1..=3u8 {
            let id = library
                .add(&format!("{shade}.png"), 0, &[shade; 3000])
                .unwrap();
            library.set_concept(&id, "eurorack", true).unwrap();
            ids.push(id);
        }

        library.set_concept(&ids[0], "desk", true).unwrap();
        library.set_concept(&ids[1], "desk", true).unwrap();
        library.set_concept(&ids[1], "desk", false).unwrap();

        library.compact().unwrap();
        drop(library);

        let reopened = Library::unlock(temp.path(), "correct horse").unwrap();

        assert_eq!(reopened.members_of("eurorack").len(), 3);
        assert_eq!(
            reopened.members_of("desk"),
            vec![ids[0]],
            "an untagged photo must not come back tagged",
        );
    }

    #[test]
    fn a_freshly_compacted_library_with_tags_has_nothing_to_reclaim() {
        let temp = TempLibrary::new();
        let mut library = create(&temp);

        for shade in 1..=3u8 {
            let id = library
                .add(&format!("{shade}.png"), 0, &[shade; 3000])
                .unwrap();
            library.set_concept(&id, "eurorack", true).unwrap();
        }

        library.compact().unwrap();

        assert_eq!(library.reclaimable_bytes(), 0);
    }

    #[test]
    fn compaction_carries_every_record_kind_across() {
        let temp = TempLibrary::new();
        let mut library = create(&temp);

        let mut ids = Vec::new();
        for shade in 1..=5u8 {
            let id = library
                .add(&format!("{shade}.png"), 0, &[shade; 3000])
                .unwrap();
            library.set_thumbnail(&id, 256, 256, &[shade; 900]).unwrap();
            store_embedding(&mut library, &id, &[shade; 8]);
            library.set_star(&id, true).unwrap();
            ids.push(id);
        }

        let doomed = library.add("gone.png", 0, &[9u8; 3000]).unwrap();
        store_embedding(&mut library, &doomed, b"gone");
        library.remove(&doomed).unwrap();

        library.compact().unwrap();
        drop(library);

        let reopened = Library::unlock(temp.path(), "correct horse").unwrap();
        let reader = reopened.reader().unwrap();

        assert_eq!(reopened.len(), 5);
        assert_eq!(reopened.thumbnail_count(), 5);
        assert_eq!(
            reopened.embedding_count(),
            5,
            "compaction must carry embeddings, not silently drop them",
        );
        assert_eq!(reopened.starred_count(), 5);

        for (shade, id) in (1..=5u8).zip(&ids) {
            assert_eq!(
                reader.embedding_bytes(id),
                Some(stub_vector(&[shade; 8])),
                "the embedding for {shade}.png changed across compaction",
            );
        }

        assert!(
            reader.embedding_bytes(&doomed).is_none(),
            "a removed photo must not keep its embedding",
        );
    }

    #[test]
    fn compaction_keeps_the_metadata_that_makes_an_embedding_checkable() {
        use crate::media::embedding::{STUB_DIM, STUB_REVISION};

        let temp = TempLibrary::new();
        let mut library = create(&temp);

        let id = library.add("one.png", 0, &[1u8; 3000]).unwrap();
        store_embedding(&mut library, &id, b"one");

        library.compact().unwrap();
        drop(library);

        let reopened = Library::unlock(temp.path(), "correct horse").unwrap();
        let embed = reopened.entries()[0].embed.unwrap();

        assert_eq!(embed.dim, STUB_DIM);
        assert_eq!(
            embed.revision, STUB_REVISION,
            "losing the revision would make a model change undetectable",
        );
    }

    #[test]
    fn compaction_gathers_the_embeddings_into_one_run() {
        let temp = TempLibrary::new();
        let mut library = create(&temp);

        for shade in 1..=6u8 {
            let id = library
                .add(&format!("{shade}.png"), 0, &[shade; 3000])
                .unwrap();
            store_embedding(&mut library, &id, &[shade; 8]);
        }

        let interleaved = record_kinds(temp.path());
        let scattered = interleaved
            .split(|kind| *kind != RecordKind::Embed.as_byte())
            .filter(|run| !run.is_empty())
            .count();
        assert!(
            scattered > 1,
            "the fixture should start with embeddings scattered between blobs",
        );

        library.compact().unwrap();
        drop(library);

        let kinds = record_kinds(temp.path());
        let runs = kinds
            .split(|kind| *kind != RecordKind::Embed.as_byte())
            .filter(|run| !run.is_empty())
            .collect::<Vec<_>>();

        assert_eq!(
            runs.len(),
            1,
            "compaction should leave one contiguous run of embeddings to read back",
        );
        assert_eq!(runs[0].len(), 6);
    }

    #[test]
    fn a_live_embedding_is_not_counted_as_reclaimable() {
        let temp = TempLibrary::new();
        let mut library = create(&temp);

        for shade in 1..=5u8 {
            let id = library
                .add(&format!("{shade}.png"), 0, &[shade; 3000])
                .unwrap();
            store_embedding(&mut library, &id, &[shade; 8]);
        }

        library.compact().unwrap();

        assert_eq!(
            library.reclaimable_bytes(),
            0,
            "a freshly compacted library has nothing to reclaim, embeddings included",
        );
    }

    #[test]
    fn a_library_written_at_the_previous_format_version_still_opens() {
        let temp = TempLibrary::new();

        let mut library =
            Library::create_at_version(temp.path(), "correct horse", cheap(), false, 2).unwrap();
        let id = library.add("one.png", 0, &[1u8; 2048]).unwrap();
        library.set_thumbnail(&id, 256, 256, &[1u8; 900]).unwrap();
        drop(library);

        let reopened = Library::unlock(temp.path(), "correct horse").unwrap();

        assert_eq!(reopened.len(), 1);
        assert_eq!(reopened.thumbnail_count(), 1);
    }

    #[test]
    fn unlocking_does_not_decrypt_the_thumbnails_it_walks_past() {
        let temp = TempLibrary::new();
        let mut library = create(&temp);

        for shade in 0..20u8 {
            let id = library
                .add(&format!("{shade}.png"), 0, &[shade; 2048])
                .unwrap();
            library
                .set_thumbnail(&id, 256, 256, &[shade; 8000])
                .unwrap();
        }
        drop(library);

        let reopened = Library::unlock(temp.path(), "correct horse").unwrap();

        assert_eq!(reopened.len(), 20);
        assert_eq!(reopened.thumbnail_count(), 20);
    }

    #[test]
    fn thumbnails_survive_compaction() {
        let temp = TempLibrary::new();
        let mut library = create(&temp);

        let mut ids = Vec::new();
        for shade in 1..=5u8 {
            let id = library
                .add(&format!("{shade}.png"), 0, &[shade; 3000])
                .unwrap();
            library
                .set_thumbnail(&id, 256, 128, &[shade.wrapping_add(90); 1200])
                .unwrap();
            ids.push(id);
        }

        library.set_star(&ids[1], true).unwrap();
        library.remove(&ids[3]).unwrap();

        let result = library.compact().unwrap();
        assert_eq!(result.entries.len(), 4);
        drop(library);

        let reopened = Library::unlock(temp.path(), "correct horse").unwrap();
        let reader = reopened.reader().unwrap();

        assert_eq!(reopened.len(), 4);
        assert_eq!(reopened.thumbnail_count(), 4);
        assert_eq!(reopened.starred_count(), 1);

        for (index, id) in ids.iter().enumerate() {
            if index == 3 {
                assert!(reopened.find(id).is_none());
                continue;
            }

            let shade = (index + 1) as u8;
            assert_eq!(reopened.blob(id).unwrap(), vec![shade; 3000]);
            assert_eq!(
                reader.thumbnail_bytes(id).unwrap(),
                vec![shade.wrapping_add(90); 1200],
                "thumbnail for {index} should move with its photo",
            );
        }
    }

    #[test]
    fn compaction_reclaims_the_space_a_replaced_thumbnail_left() {
        let temp = TempLibrary::new();
        let mut library = create(&temp);
        let id = library.add("a.png", 0, &[1u8; 1000]).unwrap();

        for round in 0..8u8 {
            library
                .set_thumbnail(&id, 256, 256, &[round; 20_000])
                .unwrap();
        }

        let before = temp.len();
        library.compact().unwrap();

        assert!(
            temp.len() < before / 2,
            "stale thumbnails should be dropped"
        );
        assert_eq!(
            library.reader().unwrap().thumbnail_bytes(&id).unwrap(),
            vec![7u8; 20_000]
        );
    }

    #[test]
    fn a_record_from_a_later_version_is_walked_past_rather_than_fatal() {
        let temp = TempLibrary::new();
        let id = {
            let mut library = create(&temp);
            let id = library.add("a.png", 0, &[4u8; 700]).unwrap();
            library.set_star(&id, true).unwrap();
            id
        };

        // A kind this build has no idea about, written the way a later one would.
        let mut bytes = temp.bytes();
        let unknown_at = bytes.len();
        {
            let mut library = Library::unlock(temp.path(), "correct horse").unwrap();
            library
                .append(&[PendingRecord {
                    kind: RecordKind::Blob,
                    plaintext: vec![9u8; 64],
                }])
                .unwrap();
        }

        bytes = std::fs::read(temp.path()).unwrap();
        bytes[unknown_at + 4] = 200;
        std::fs::write(temp.path(), &bytes).unwrap();

        let reopened = Library::unlock(temp.path(), "correct horse")
            .expect("an unknown record kind must not stop the library opening");

        assert_eq!(reopened.len(), 1);
        assert!(reopened.find(&id).unwrap().starred);
    }

    #[test]
    fn a_library_written_by_a_newer_format_is_refused() {
        let temp = TempLibrary::new();
        create(&temp);

        let mut bytes = temp.bytes();
        bytes[VERSION_AT..VERSION_AT + 2].copy_from_slice(&(FORMAT_VERSION + 1).to_le_bytes());
        temp.overwrite(&bytes);

        assert!(matches!(
            unlock(&temp),
            Err(LibraryError::UnsupportedVersion(_))
        ));
    }

    #[test]
    fn a_library_created_with_the_shipping_parameters_unlocks() {
        let temp = TempLibrary::new();
        Library::create(temp.path(), "correct horse", false).unwrap();

        assert!(Library::unlock(temp.path(), "correct horse").is_ok());
        assert!(matches!(
            Library::unlock(temp.path(), "wrong horse"),
            Err(LibraryError::WrongPassword)
        ));
    }

    #[test]
    #[ignore = "measurement, not a regression guard: cargo test --release -- --ignored --nocapture"]
    fn measure_embedding_read_cost() {
        let temp = TempLibrary::new();
        let mut library = create(&temp);

        let photo = vec![7u8; 64 * 1024];
        let mut ids = Vec::new();

        for index in 0..2_000u32 {
            let mut bytes = photo.clone();
            bytes[..4].copy_from_slice(&index.to_le_bytes());
            let id = library.add(&format!("{index}.jpg"), 0, &bytes).unwrap();
            store_embedding(&mut library, &id, &index.to_le_bytes());
            ids.push(id);
        }

        library.compact().unwrap();
        drop(library);

        let reopened = Library::unlock(temp.path(), "correct horse").unwrap();
        let reader = reopened.reader().unwrap();

        let started = std::time::Instant::now();
        let loaded: usize = ids
            .iter()
            .filter_map(|id| reader.embedding_bytes(id))
            .map(|bytes| bytes.len())
            .sum();
        let elapsed = started.elapsed();

        println!(
            "read {} embeddings ({} KB) in {:.1} ms, {:.1} us each",
            ids.len(),
            loaded / 1024,
            elapsed.as_secs_f64() * 1000.0,
            elapsed.as_secs_f64() * 1_000_000.0 / ids.len() as f64,
        );
    }

    #[test]
    #[ignore = "measurement, not a regression guard: cargo test --release -- --ignored --nocapture"]
    fn measure_compaction_cost() {
        use std::sync::atomic::{AtomicUsize, Ordering};

        let temp = TempLibrary::new();
        let mut library = create(&temp);

        let photo = vec![9u8; 2 * 1024 * 1024];
        let mut ids = Vec::new();
        for index in 0..400u32 {
            let mut bytes = photo.clone();
            bytes[..4].copy_from_slice(&index.to_le_bytes());
            ids.push(library.add(&format!("{index}.jpg"), 0, &bytes).unwrap());
        }

        for id in ids.iter().take(150) {
            library.remove(id).unwrap();
        }

        let before = temp.len();
        let progress = AtomicUsize::new(0);

        let started = std::time::Instant::now();
        library.compact_with_progress(&progress).unwrap();
        let elapsed = started.elapsed();

        println!(
            "compacted {} MB -> {} MB in {elapsed:?} ({} entries, progress {})",
            before / (1024 * 1024),
            temp.len() / (1024 * 1024),
            library.len(),
            progress.load(Ordering::Relaxed),
        );
    }

    #[test]
    #[ignore = "measurement, not a regression guard: cargo test --release -- --ignored --nocapture"]
    fn measure_unlock_cost() {
        let temp = TempLibrary::new();

        let started = std::time::Instant::now();
        let mut library = Library::create(temp.path(), "correct horse", false).unwrap();
        let create = started.elapsed();

        for index in 0..1000u32 {
            library
                .add(&format!("{index}.png"), 0, &index.to_le_bytes())
                .unwrap();
        }
        drop(library);

        let started = std::time::Instant::now();
        let library = Library::unlock(temp.path(), "correct horse").unwrap();
        let unlock = started.elapsed();

        println!(
            "create: {create:?}, unlock with {} entries: {unlock:?}, file: {} bytes",
            library.len(),
            temp.len(),
        );

        for (m_cost, t_cost) in [
            (64 * 1024, 3),
            (128 * 1024, 3),
            (256 * 1024, 3),
            (256 * 1024, 4),
            (512 * 1024, 3),
        ] {
            let params = KdfParams {
                m_cost,
                t_cost,
                ..KdfParams::default()
            };
            let started = std::time::Instant::now();
            derive_kek("correct horse", &[0u8; SALT_LEN], params).unwrap();
            println!(
                "argon2id m={:>4} MiB t={t_cost}: {:?}",
                m_cost / 1024,
                started.elapsed()
            );
        }
    }

    #[test]
    fn content_hashes_differ_between_different_images() {
        assert_ne!(
            reader::content_hash(&[1u8; 64]),
            reader::content_hash(&[2u8; 64])
        );
        assert_eq!(reader::content_hash(&[1u8; 64]).len(), HASH_LEN);
    }
}
