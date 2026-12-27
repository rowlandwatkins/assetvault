use crate::vault::LibraryError;
use crate::vault::crypto::{KEY_LEN, KdfParams, NONCE_LEN, SALT_LEN, TAG_LEN};
use chrono::NaiveDate;

pub(crate) const MAGIC: [u8; 6] = *b"PVLIB\x1f";
pub(crate) const FORMAT_VERSION: u16 = 3;
pub(crate) const MIN_READABLE_VERSION: u16 = 1;
pub(crate) const HEADER_LEN: usize = 256;
pub(crate) const LIBRARY_ID_LEN: usize = 16;
pub(crate) const ITEM_ID_LEN: usize = 16;
pub(crate) const HASH_LEN: usize = 32;
pub(crate) const REVISION_LEN: usize = 8;
pub(crate) const EMBED_ENTRY_LEN: usize = ITEM_ID_LEN + REVISION_LEN + 22;

pub(crate) const CONCEPT_PLAIN_LEN: usize = 96;
pub(crate) const MAX_CONCEPT_NAME: usize = 64;
pub(crate) const VERSION_AT: usize = 6;
pub(crate) const LIBRARY_ID_AT: usize = 8;
pub(crate) const KDF_AT: usize = 24;
pub(crate) const SALT_AT: usize = 40;
pub(crate) const HEADER_AAD_LEN: usize = 56;
pub(crate) const WRAP_NONCE_AT: usize = 56;
pub(crate) const WRAPPED_KEY_AT: usize = 80;
pub(crate) const COMMIT_BLOCK_AT: usize = 128;

pub(crate) const WRAPPED_KEY_LEN: usize = KEY_LEN + TAG_LEN;
pub(crate) const COMMIT_PLAIN_LEN: usize = 44;
pub(crate) const COMMIT_BLOCK_LEN: usize = NONCE_LEN + COMMIT_PLAIN_LEN + TAG_LEN;

pub(crate) const FLAGS_AT: usize = 212;
pub(crate) const FLAG_PAD_BLOBS: u32 = 1;

pub(crate) const RECORD_HEADER_LEN: usize = 32;
pub(crate) const RECORD_NONCE_AT: usize = 8;
pub(crate) const MAX_PAYLOAD_LEN: u32 = u32::MAX - TAG_LEN as u32;

const _: () = assert!(WRAP_NONCE_AT + NONCE_LEN == WRAPPED_KEY_AT);
const _: () = assert!(WRAPPED_KEY_AT + WRAPPED_KEY_LEN == COMMIT_BLOCK_AT);
const _: () = assert!(COMMIT_BLOCK_AT + COMMIT_BLOCK_LEN <= HEADER_LEN);
const _: () = assert!(FLAGS_AT >= COMMIT_BLOCK_AT + COMMIT_BLOCK_LEN);
const _: () = assert!(FLAGS_AT + 4 <= HEADER_LEN);
const _: () = assert!(HEADER_AAD_LEN == SALT_AT + SALT_LEN);
const _: () = assert!(RECORD_NONCE_AT + NONCE_LEN == RECORD_HEADER_LEN);

pub(crate) type ItemId = [u8; ITEM_ID_LEN];
pub(crate) type LibraryId = [u8; LIBRARY_ID_LEN];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum RecordKind {
    Blob,
    Entry,
    Star,
    Remove,
    Thumb,
    ThumbEntry,
    Embed,
    EmbedEntry,
    Concept,
    PersonDetails,
}

impl RecordKind {
    pub(crate) fn as_byte(self) -> u8 {
        match self {
            Self::Blob => 1,
            Self::Entry => 2,
            Self::Star => 3,
            Self::Remove => 4,
            Self::Thumb => 6,
            Self::ThumbEntry => 7,
            Self::Embed => 8,
            Self::EmbedEntry => 9,
            Self::Concept => 10,
            Self::PersonDetails => 11,
        }
    }

    pub(crate) fn from_byte(byte: u8) -> Option<Self> {
        match byte {
            1 => Some(Self::Blob),
            2 => Some(Self::Entry),
            3 => Some(Self::Star),
            4 => Some(Self::Remove),
            6 => Some(Self::Thumb),
            7 => Some(Self::ThumbEntry),
            8 => Some(Self::Embed),
            9 => Some(Self::EmbedEntry),
            10 => Some(Self::Concept),
            11 => Some(Self::PersonDetails),
            _ => None,
        }
    }

    pub(crate) fn is_bulk(self) -> bool {
        matches!(self, Self::Blob | Self::Thumb | Self::Embed)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) struct Commit {
    pub(crate) log_len: u64,
    pub(crate) record_count: u32,
    pub(crate) tail_hash: [u8; HASH_LEN],
}

impl Commit {
    pub(crate) fn empty() -> Self {
        Self {
            log_len: HEADER_LEN as u64,
            record_count: 0,
            tail_hash: [0u8; HASH_LEN],
        }
    }

    pub(crate) fn encode(&self) -> [u8; COMMIT_PLAIN_LEN] {
        let mut out = [0u8; COMMIT_PLAIN_LEN];
        out[0..8].copy_from_slice(&self.log_len.to_le_bytes());
        out[8..12].copy_from_slice(&self.record_count.to_le_bytes());
        out[12..44].copy_from_slice(&self.tail_hash);
        out
    }

    pub(crate) fn decode(bytes: &[u8]) -> Result<Self, LibraryError> {
        let mut reader = Cursor::new(bytes);

        Ok(Self {
            log_len: reader.u64()?,
            record_count: reader.u32()?,
            tail_hash: reader.array::<HASH_LEN>()?,
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct EntryRecord {
    pub(crate) id: ItemId,
    pub(crate) blob_offset: u64,
    pub(crate) blob_len: u64,
    pub(crate) content_hash: [u8; HASH_LEN],
    pub(crate) added_at: u64,
    pub(crate) original_mtime: u64,
    pub(crate) name: String,
}

impl EntryRecord {
    pub(crate) fn encode(&self) -> Vec<u8> {
        let name = self.name.as_bytes();
        let mut out = Vec::with_capacity(90 + name.len());

        out.extend_from_slice(&self.id);
        out.extend_from_slice(&self.blob_offset.to_le_bytes());
        out.extend_from_slice(&self.blob_len.to_le_bytes());
        out.extend_from_slice(&self.content_hash);
        out.extend_from_slice(&self.added_at.to_le_bytes());
        out.extend_from_slice(&self.original_mtime.to_le_bytes());
        out.extend_from_slice(&(name.len() as u16).to_le_bytes());
        out.extend_from_slice(name);

        out
    }

    pub(crate) fn decode(bytes: &[u8]) -> Result<Self, LibraryError> {
        let mut reader = Cursor::new(bytes);

        let id = reader.array::<ITEM_ID_LEN>()?;
        let blob_offset = reader.u64()?;
        let blob_len = reader.u64()?;
        let content_hash = reader.array::<HASH_LEN>()?;
        let added_at = reader.u64()?;
        let original_mtime = reader.u64()?;
        let name_len = reader.u16()? as usize;
        let name = String::from_utf8(reader.take(name_len)?.to_vec())
            .map_err(|_| LibraryError::Corrupt("entry name is not valid UTF-8"))?;

        Ok(Self {
            id,
            blob_offset,
            blob_len,
            content_hash,
            added_at,
            original_mtime,
            name,
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct StarRecord {
    pub(crate) id: ItemId,
    pub(crate) starred: bool,
}

impl StarRecord {
    pub(crate) fn encode(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(ITEM_ID_LEN + 1);
        out.extend_from_slice(&self.id);
        out.push(u8::from(self.starred));
        out
    }

    pub(crate) fn decode(bytes: &[u8]) -> Result<Self, LibraryError> {
        let mut reader = Cursor::new(bytes);

        Ok(Self {
            id: reader.array::<ITEM_ID_LEN>()?,
            starred: reader.u8()? != 0,
        })
    }
}

pub(crate) fn decode_remove(bytes: &[u8]) -> Result<ItemId, LibraryError> {
    Cursor::new(bytes).array::<ITEM_ID_LEN>()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct ThumbEntryRecord {
    pub(crate) id: ItemId,
    pub(crate) offset: u64,
    pub(crate) len: u64,
    pub(crate) width: u16,
    pub(crate) height: u16,
}

impl ThumbEntryRecord {
    pub(crate) fn encode(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(ITEM_ID_LEN + 20);
        out.extend_from_slice(&self.id);
        out.extend_from_slice(&self.offset.to_le_bytes());
        out.extend_from_slice(&self.len.to_le_bytes());
        out.extend_from_slice(&self.width.to_le_bytes());
        out.extend_from_slice(&self.height.to_le_bytes());
        out
    }

    pub(crate) fn decode(bytes: &[u8]) -> Result<Self, LibraryError> {
        let mut reader = Cursor::new(bytes);

        Ok(Self {
            id: reader.array::<ITEM_ID_LEN>()?,
            offset: reader.u64()?,
            len: reader.u64()?,
            width: reader.u16()?,
            height: reader.u16()?,
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct EmbedEntryRecord {
    pub(crate) id: ItemId,
    pub(crate) offset: u64,
    pub(crate) len: u64,
    pub(crate) model_id: u16,
    pub(crate) revision: [u8; REVISION_LEN],
    pub(crate) dim: u16,
    pub(crate) dtype: u8,
    pub(crate) schema: u8,
}

impl EmbedEntryRecord {
    pub(crate) fn encode(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(EMBED_ENTRY_LEN);
        out.extend_from_slice(&self.id);
        out.extend_from_slice(&self.offset.to_le_bytes());
        out.extend_from_slice(&self.len.to_le_bytes());
        out.extend_from_slice(&self.model_id.to_le_bytes());
        out.extend_from_slice(&self.revision);
        out.extend_from_slice(&self.dim.to_le_bytes());
        out.push(self.dtype);
        out.push(self.schema);
        out
    }

    pub(crate) fn decode(bytes: &[u8]) -> Result<Self, LibraryError> {
        let mut reader = Cursor::new(bytes);

        Ok(Self {
            id: reader.array::<ITEM_ID_LEN>()?,
            offset: reader.u64()?,
            len: reader.u64()?,
            model_id: reader.u16()?,
            revision: reader.array::<REVISION_LEN>()?,
            dim: reader.u16()?,
            dtype: reader.u8()?,
            schema: reader.u8()?,
        })
    }
}

pub(crate) const MAX_PROFILE_IMAGE_BYTES: usize = 2 * 1024 * 1024;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct PersonDetails {
    pub(crate) birth_date: Option<String>,
    pub(crate) death_date: Option<String>,
    pub(crate) profile_image: Option<Vec<u8>>,
}

impl PersonDetails {
    pub(crate) fn validate(&self) -> Result<(), LibraryError> {
        let birth = self
            .birth_date
            .as_deref()
            .map(parse_detail_date)
            .transpose()?;
        let death = self
            .death_date
            .as_deref()
            .map(parse_detail_date)
            .transpose()?;
        if let (Some(birth), Some(death)) = (birth, death)
            && death < birth
        {
            return Err(LibraryError::Corrupt(
                "date died cannot be before date of birth",
            ));
        }
        if let Some(image) = &self.profile_image {
            if image.len() > MAX_PROFILE_IMAGE_BYTES {
                return Err(LibraryError::TooLarge);
            }
            if image.len() < 4
                || image[..2] != [0xff, 0xd8]
                || image[image.len() - 2..] != [0xff, 0xd9]
            {
                return Err(LibraryError::Corrupt("profile image must be a JPEG"));
            }
        }
        Ok(())
    }

    pub(crate) fn merged(&self, other: &Self) -> Self {
        Self {
            birth_date: self.birth_date.clone().or_else(|| other.birth_date.clone()),
            death_date: self.death_date.clone().or_else(|| other.death_date.clone()),
            profile_image: self
                .profile_image
                .clone()
                .or_else(|| other.profile_image.clone()),
        }
    }
}

fn parse_detail_date(value: &str) -> Result<NaiveDate, LibraryError> {
    if value.len() != 10 {
        return Err(LibraryError::Corrupt("person dates must use YYYY-MM-DD"));
    }
    NaiveDate::parse_from_str(value, "%Y-%m-%d")
        .map_err(|_| LibraryError::Corrupt("person dates must use YYYY-MM-DD"))
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct PersonDetailsRecord {
    pub(crate) person_id: u64,
    pub(crate) details: Option<PersonDetails>,
}

impl PersonDetailsRecord {
    pub(crate) fn encode(&self) -> Result<Vec<u8>, LibraryError> {
        if let Some(details) = &self.details {
            details.validate()?;
        }
        let mut out = Vec::new();
        out.push(u8::from(self.details.is_some()));
        out.extend_from_slice(&self.person_id.to_le_bytes());
        if let Some(details) = &self.details {
            push_optional_string(&mut out, &details.birth_date)?;
            push_optional_string(&mut out, &details.death_date)?;
            out.push(u8::from(details.profile_image.is_some()));
            if let Some(image) = &details.profile_image {
                out.extend_from_slice(&(image.len() as u32).to_le_bytes());
                out.extend_from_slice(image);
            }
        }
        Ok(out)
    }

    pub(crate) fn decode(bytes: &[u8]) -> Result<Self, LibraryError> {
        let mut reader = Cursor::new(bytes);
        let has_details = reader.u8()? != 0;
        let person_id = reader.u64()?;
        if !has_details {
            if reader.at != bytes.len() {
                return Err(LibraryError::Corrupt(
                    "person details tombstone has trailing bytes",
                ));
            }
            return Ok(Self {
                person_id,
                details: None,
            });
        }
        let birth_date = read_optional_string(&mut reader)?;
        let death_date = read_optional_string(&mut reader)?;
        let has_image = reader.u8()? != 0;
        let profile_image = if has_image {
            let len = reader.u32()? as usize;
            Some(reader.take(len)?.to_vec())
        } else {
            None
        };
        if reader.at != bytes.len() {
            return Err(LibraryError::Corrupt("person details have trailing bytes"));
        }
        let details = PersonDetails {
            birth_date,
            death_date,
            profile_image,
        };
        details.validate()?;
        Ok(Self {
            person_id,
            details: Some(details),
        })
    }
}

fn push_optional_string(out: &mut Vec<u8>, value: &Option<String>) -> Result<(), LibraryError> {
    if let Some(value) = value {
        let bytes = value.as_bytes();
        if bytes.len() > u16::MAX as usize {
            return Err(LibraryError::TooLarge);
        }
        out.push(1);
        out.extend_from_slice(&(bytes.len() as u16).to_le_bytes());
        out.extend_from_slice(bytes);
    } else {
        out.push(0);
    }
    Ok(())
}

fn read_optional_string(reader: &mut Cursor<'_>) -> Result<Option<String>, LibraryError> {
    if reader.u8()? == 0 {
        return Ok(None);
    }
    let len = reader.u16()? as usize;
    let value = String::from_utf8(reader.take(len)?.to_vec())
        .map_err(|_| LibraryError::Corrupt("person date is not valid UTF-8"))?;
    Ok(Some(value))
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ConceptRecord {
    pub(crate) id: ItemId,
    pub(crate) name: String,
    pub(crate) member: bool,
}

impl ConceptRecord {
    pub(crate) fn encode(&self) -> Result<Vec<u8>, LibraryError> {
        let name = self.name.as_bytes();

        if name.is_empty() {
            return Err(LibraryError::EmptyTag);
        }

        if name.len() > MAX_CONCEPT_NAME {
            return Err(LibraryError::TagTooLong {
                limit: MAX_CONCEPT_NAME,
            });
        }

        let mut out = vec![0u8; CONCEPT_PLAIN_LEN];
        out[..ITEM_ID_LEN].copy_from_slice(&self.id);
        out[ITEM_ID_LEN] = u8::from(self.member);
        out[ITEM_ID_LEN + 1..ITEM_ID_LEN + 3].copy_from_slice(&(name.len() as u16).to_le_bytes());
        out[ITEM_ID_LEN + 3..ITEM_ID_LEN + 3 + name.len()].copy_from_slice(name);

        Ok(out)
    }

    pub(crate) fn decode(bytes: &[u8]) -> Result<Self, LibraryError> {
        let mut reader = Cursor::new(bytes);

        let id = reader.array::<ITEM_ID_LEN>()?;
        let member = reader.u8()? != 0;
        let len = reader.u16()? as usize;

        if len == 0 || len > MAX_CONCEPT_NAME {
            return Err(LibraryError::Corrupt("a tag has an impossible length"));
        }

        let start = ITEM_ID_LEN + 3;
        let name = bytes
            .get(start..start + len)
            .ok_or(LibraryError::Corrupt("a tag runs past its record"))?;

        Ok(Self {
            id,
            name: String::from_utf8(name.to_vec())
                .map_err(|_| LibraryError::Corrupt("a tag is not valid UTF-8"))?,
            member,
        })
    }
}

pub(crate) fn record_aad(
    library_id: &LibraryId,
    offset: u64,
    kind: RecordKind,
    payload_len: u32,
) -> [u8; 29] {
    let mut aad = [0u8; 29];
    aad[0..16].copy_from_slice(library_id);
    aad[16..24].copy_from_slice(&offset.to_le_bytes());
    aad[24] = kind.as_byte();
    aad[25..29].copy_from_slice(&payload_len.to_le_bytes());
    aad
}

pub(crate) fn record_header(
    kind: RecordKind,
    payload_len: u32,
    nonce: &[u8; NONCE_LEN],
) -> Vec<u8> {
    let mut header = vec![0u8; RECORD_HEADER_LEN];
    header[0..4].copy_from_slice(&payload_len.to_le_bytes());
    header[4] = kind.as_byte();
    header[RECORD_NONCE_AT..RECORD_HEADER_LEN].copy_from_slice(nonce);
    header
}

pub(crate) fn parse_record_header(
    bytes: &[u8; RECORD_HEADER_LEN],
) -> Result<(Option<RecordKind>, u32, [u8; NONCE_LEN]), LibraryError> {
    let payload_len = u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]);
    let kind = RecordKind::from_byte(bytes[4]);

    if (payload_len as usize) < TAG_LEN {
        return Err(LibraryError::Corrupt(
            "record payload is shorter than a tag",
        ));
    }

    let mut nonce = [0u8; NONCE_LEN];
    nonce.copy_from_slice(&bytes[RECORD_NONCE_AT..RECORD_HEADER_LEN]);

    Ok((kind, payload_len, nonce))
}

pub(crate) fn padded_len(len: usize) -> usize {
    if len < 16 {
        return len;
    }

    let exponent = usize::BITS - 1 - len.leading_zeros();
    let significant = u32::BITS - 1 - exponent.leading_zeros();
    let keep = exponent.saturating_sub(significant + 1);
    let mask = (1usize << keep) - 1;

    (len + mask) & !mask
}

pub(crate) fn advance_tail(previous: &[u8; HASH_LEN], tag: &[u8]) -> [u8; HASH_LEN] {
    let mut hasher = blake3::Hasher::new();
    hasher.update(previous);
    hasher.update(tag);
    *hasher.finalize().as_bytes()
}

pub(crate) fn encode_kdf_params(params: KdfParams) -> [u8; 16] {
    let mut out = [0u8; 16];
    out[0..4].copy_from_slice(&params.algorithm.to_le_bytes());
    out[4..8].copy_from_slice(&params.m_cost.to_le_bytes());
    out[8..12].copy_from_slice(&params.t_cost.to_le_bytes());
    out[12..16].copy_from_slice(&params.p_cost.to_le_bytes());
    out
}

pub(crate) fn decode_kdf_params(bytes: &[u8]) -> Result<KdfParams, LibraryError> {
    let mut reader = Cursor::new(bytes);

    Ok(KdfParams {
        algorithm: reader.u32()?,
        m_cost: reader.u32()?,
        t_cost: reader.u32()?,
        p_cost: reader.u32()?,
    })
}

pub(crate) fn read_flags(header: &[u8; HEADER_LEN]) -> u32 {
    u32::from_le_bytes([
        header[FLAGS_AT],
        header[FLAGS_AT + 1],
        header[FLAGS_AT + 2],
        header[FLAGS_AT + 3],
    ])
}

pub(crate) fn blank_header(
    library_id: &LibraryId,
    params: KdfParams,
    salt: &[u8; SALT_LEN],
    flags: u32,
    version: u16,
) -> [u8; HEADER_LEN] {
    let mut header = [0u8; HEADER_LEN];
    header[0..6].copy_from_slice(&MAGIC);
    header[VERSION_AT..VERSION_AT + 2].copy_from_slice(&version.to_le_bytes());
    header[LIBRARY_ID_AT..LIBRARY_ID_AT + LIBRARY_ID_LEN].copy_from_slice(library_id);
    header[KDF_AT..KDF_AT + 16].copy_from_slice(&encode_kdf_params(params));
    header[SALT_AT..SALT_AT + SALT_LEN].copy_from_slice(salt);
    header[FLAGS_AT..FLAGS_AT + 4].copy_from_slice(&flags.to_le_bytes());
    header
}

struct Cursor<'a> {
    bytes: &'a [u8],
    at: usize,
}

impl<'a> Cursor<'a> {
    fn new(bytes: &'a [u8]) -> Self {
        Self { bytes, at: 0 }
    }

    fn take(&mut self, count: usize) -> Result<&'a [u8], LibraryError> {
        let end = self
            .at
            .checked_add(count)
            .ok_or(LibraryError::Corrupt("record payload length overflowed"))?;

        let slice = self
            .bytes
            .get(self.at..end)
            .ok_or(LibraryError::Corrupt("record payload ended early"))?;

        self.at = end;
        Ok(slice)
    }

    fn array<const N: usize>(&mut self) -> Result<[u8; N], LibraryError> {
        let mut out = [0u8; N];
        out.copy_from_slice(self.take(N)?);
        Ok(out)
    }

    fn u8(&mut self) -> Result<u8, LibraryError> {
        Ok(self.take(1)?[0])
    }

    fn u16(&mut self) -> Result<u16, LibraryError> {
        Ok(u16::from_le_bytes(self.array::<2>()?))
    }

    fn u32(&mut self) -> Result<u32, LibraryError> {
        Ok(u32::from_le_bytes(self.array::<4>()?))
    }

    fn u64(&mut self) -> Result<u64, LibraryError> {
        Ok(u64::from_le_bytes(self.array::<8>()?))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn an_entry() -> EntryRecord {
        EntryRecord {
            id: [9u8; ITEM_ID_LEN],
            blob_offset: 256,
            blob_len: 4096,
            content_hash: [4u8; HASH_LEN],
            added_at: 1_700_000_000,
            original_mtime: 1_600_000_000,
            name: String::from("x-ray.png"),
        }
    }

    #[test]
    fn an_entry_survives_a_round_trip() {
        let entry = an_entry();

        assert_eq!(EntryRecord::decode(&entry.encode()).unwrap(), entry);
    }

    #[test]
    fn an_entry_with_a_unicode_name_survives_a_round_trip() {
        let entry = EntryRecord {
            name: String::from("röntgen — 2026.png"),
            ..an_entry()
        };

        assert_eq!(EntryRecord::decode(&entry.encode()).unwrap(), entry);
    }

    #[test]
    fn a_star_survives_a_round_trip() {
        for starred in [true, false] {
            let star = StarRecord {
                id: [2u8; ITEM_ID_LEN],
                starred,
            };

            assert_eq!(StarRecord::decode(&star.encode()).unwrap(), star);
        }
    }

    #[test]
    fn a_commit_survives_a_round_trip() {
        let commit = Commit {
            log_len: 98_765,
            record_count: 42,
            tail_hash: [7u8; HASH_LEN],
        };

        assert_eq!(Commit::decode(&commit.encode()).unwrap(), commit);
    }

    #[test]
    fn a_star_record_is_sixty_five_bytes_on_disk() {
        let star = StarRecord {
            id: [0u8; ITEM_ID_LEN],
            starred: true,
        };

        assert_eq!(
            RECORD_HEADER_LEN + star.encode().len() + TAG_LEN,
            65,
            "a star should stay cheap enough to write on every keypress",
        );
    }

    #[test]
    fn a_truncated_payload_is_rejected_rather_than_panicking() {
        let encoded = an_entry().encode();

        for cut in 0..encoded.len() {
            assert!(EntryRecord::decode(&encoded[..cut]).is_err());
        }
    }

    #[test]
    fn a_name_longer_than_its_declared_length_is_rejected() {
        let mut encoded = an_entry().encode();
        encoded.truncate(encoded.len() - 1);

        assert!(EntryRecord::decode(&encoded).is_err());
    }

    #[test]
    fn a_record_header_survives_a_round_trip() {
        let nonce = [3u8; NONCE_LEN];
        let header = record_header(RecordKind::Star, 33, &nonce);

        let mut fixed = [0u8; RECORD_HEADER_LEN];
        fixed.copy_from_slice(&header);

        assert_eq!(
            parse_record_header(&fixed).unwrap(),
            (Some(RecordKind::Star), 33, nonce)
        );
    }

    #[test]
    fn person_details_round_trip_tombstone_and_validation() {
        let details = PersonDetails {
            birth_date: Some("1990-01-02".into()),
            death_date: None,
            profile_image: Some(vec![0xff, 0xd8, 0xff, 0xd9]),
        };
        let record = PersonDetailsRecord {
            person_id: 42,
            details: Some(details.clone()),
        };
        let encoded = record.encode().unwrap();
        assert_eq!(PersonDetailsRecord::decode(&encoded).unwrap(), record);
        assert_eq!(RecordKind::PersonDetails.as_byte(), 11);
        assert_eq!(RecordKind::from_byte(11), Some(RecordKind::PersonDetails));

        let tombstone = PersonDetailsRecord {
            person_id: 42,
            details: None,
        };
        let encoded = tombstone.encode().unwrap();
        assert_eq!(PersonDetailsRecord::decode(&encoded).unwrap(), tombstone);

        assert!(
            PersonDetailsRecord {
                person_id: 42,
                details: Some(PersonDetails {
                    birth_date: Some("not-a-date".into()),
                    ..PersonDetails::default()
                }),
            }
            .encode()
            .is_err()
        );
        assert!(
            PersonDetailsRecord {
                person_id: 42,
                details: Some(PersonDetails {
                    birth_date: Some("2000-01-01".into()),
                    death_date: Some("1999-01-01".into()),
                    ..PersonDetails::default()
                }),
            }
            .encode()
            .is_err()
        );
        assert!(
            PersonDetailsRecord {
                person_id: 42,
                details: Some(PersonDetails {
                    profile_image: Some(b"not a jpeg".to_vec()),
                    ..PersonDetails::default()
                }),
            }
            .encode()
            .is_err()
        );
        assert!(
            PersonDetailsRecord {
                person_id: 42,
                details: Some(PersonDetails {
                    profile_image: Some(vec![0xff, 0xd8, 0x00, 0x00]),
                    ..PersonDetails::default()
                }),
            }
            .encode()
            .is_err(),
            "a truncated JPEG must not be persisted"
        );
    }

    #[test]
    fn an_unknown_record_kind_is_walked_over_rather_than_rejected() {
        let mut header = [0u8; RECORD_HEADER_LEN];
        header[0..4].copy_from_slice(&64u32.to_le_bytes());
        header[4] = 99;

        let (kind, payload_len, _) = parse_record_header(&header).unwrap();

        assert!(kind.is_none(), "a later version's record must not be fatal");
        assert_eq!(payload_len, 64);
    }

    #[test]
    fn a_thumb_entry_survives_a_round_trip() {
        let record = ThumbEntryRecord {
            id: [5u8; ITEM_ID_LEN],
            offset: 4096,
            len: 15_000,
            width: 256,
            height: 171,
        };

        assert_eq!(ThumbEntryRecord::decode(&record.encode()).unwrap(), record);
    }

    #[test]
    fn a_truncated_thumb_entry_is_rejected_rather_than_panicking() {
        let encoded = ThumbEntryRecord {
            id: [5u8; ITEM_ID_LEN],
            offset: 1,
            len: 2,
            width: 3,
            height: 4,
        }
        .encode();

        for cut in 0..encoded.len() {
            assert!(ThumbEntryRecord::decode(&encoded[..cut]).is_err());
        }
    }

    #[test]
    fn bulk_records_are_the_ones_holding_image_bytes() {
        assert!(RecordKind::Blob.is_bulk());
        assert!(RecordKind::Thumb.is_bulk());
        assert!(!RecordKind::Entry.is_bulk());
        assert!(!RecordKind::ThumbEntry.is_bulk());
        assert!(!RecordKind::Star.is_bulk());
    }

    #[test]
    fn every_kind_survives_its_byte() {
        for kind in [
            RecordKind::Blob,
            RecordKind::Entry,
            RecordKind::Star,
            RecordKind::Remove,
            RecordKind::Thumb,
            RecordKind::ThumbEntry,
        ] {
            assert_eq!(RecordKind::from_byte(kind.as_byte()), Some(kind));
        }
    }

    #[test]
    fn a_payload_too_short_to_hold_a_tag_is_rejected() {
        let mut header = [0u8; RECORD_HEADER_LEN];
        header[0..4].copy_from_slice(&4u32.to_le_bytes());
        header[4] = RecordKind::Star.as_byte();

        assert!(parse_record_header(&header).is_err());
    }

    #[test]
    fn kdf_params_survive_a_round_trip() {
        let params = KdfParams::default();

        assert_eq!(
            decode_kdf_params(&encode_kdf_params(params)).unwrap(),
            params
        );
    }

    #[test]
    fn the_aad_changes_with_every_field_it_binds() {
        let id = [1u8; LIBRARY_ID_LEN];
        let base = record_aad(&id, 256, RecordKind::Blob, 100);

        assert_ne!(
            base,
            record_aad(&[2u8; LIBRARY_ID_LEN], 256, RecordKind::Blob, 100)
        );
        assert_ne!(base, record_aad(&id, 512, RecordKind::Blob, 100));
        assert_ne!(base, record_aad(&id, 256, RecordKind::Entry, 100));
        assert_ne!(base, record_aad(&id, 256, RecordKind::Blob, 101));
    }

    #[test]
    fn padding_never_shrinks_a_length() {
        for len in [0usize, 1, 15, 16, 17, 1000, 4096, 1_000_000, 12_345_678] {
            assert!(padded_len(len) >= len, "padding shrank {len}");
        }
    }

    #[test]
    fn padding_costs_no_more_than_an_eighth() {
        for len in (16..100_000).step_by(97) {
            let padded = padded_len(len);
            assert!(
                padded <= len + len / 8 + 8,
                "padding {len} to {padded} costs too much",
            );
        }
    }

    #[test]
    fn padding_collapses_nearby_lengths_into_one_bucket() {
        let bucket = padded_len(1_000_000);

        assert_eq!(padded_len(1_000_001), bucket);
        assert_eq!(padded_len(bucket), bucket);
    }

    #[test]
    fn small_lengths_are_left_alone() {
        for len in 0..16 {
            assert_eq!(padded_len(len), len);
        }
    }

    #[test]
    fn the_tail_hash_depends_on_order() {
        let start = [0u8; HASH_LEN];

        let forwards = advance_tail(&advance_tail(&start, b"first"), b"second");
        let backwards = advance_tail(&advance_tail(&start, b"second"), b"first");

        assert_ne!(forwards, backwards);
    }
}
