//! Encrypted face bundles stored inside `.pvlib` vaults.
//!
//! Each photo's face data lives in the vault's existing encrypted
//! `EmbedEntry`/`Embed` record (model_id marks it as a face bundle), so no
//! format change or new record kind is needed and compaction keeps it. Vault
//! face data is loaded and searched only in memory while unlocked; nothing is
//! written to the plaintext SQLite face index.

mod edit;
use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::sync::Arc;

use image::RgbImage;

use crate::faces::index::NamedFace;
use crate::faces::{Face, FaceAssignment, FaceEngine, encode_jpeg, face_crop_rgb, sface};
use crate::vault::catalogue::{Embedding, Entry};
use crate::vault::format::{PersonDetails, REVISION_LEN};
use crate::vault::{EmbeddingWrite, ItemId, Library, LibraryReader};

pub const VAULT_FACE_MODEL_ID: u16 = 0xFA01;
pub const VAULT_FACE_REVISION: [u8; REVISION_LEN] = *b"sfacev1\0";
pub const VAULT_FACE_SCHEMA: u8 = 1;
pub const VAULT_FACE_DTYPE: u8 = 0;
pub const VAULT_CLUSTER_COSINE_THRESHOLD: f32 = 0.42;
const BUNDLE_MAGIC: &[u8; 4] = b"FV01";
const BUNDLE_VERSION: u8 = 1;
const CROP_SIZE: u32 = 96;
const MAX_FACES_PER_ITEM: usize = 4096;

#[derive(Debug, Clone)]
pub struct VaultFaceRecord {
    pub bbox: [f32; 4],
    pub score: f32,
    pub person_id: u64,
    pub label: Option<String>,
    pub embedding: Vec<f32>,
    pub crop_jpeg: Vec<u8>,
}

#[derive(Debug, Clone)]
pub struct VaultPerson {
    pub id: u64,
    pub name: Option<String>,
    pub centroid: Vec<f32>,
    pub face_count: usize,
}

#[derive(Debug, Clone)]
pub struct VaultPersonSummary {
    pub id: u64,
    pub name: Option<String>,
    pub details: PersonDetails,
    pub face_count: usize,
    pub photo_count: usize,
    pub cover_jpeg: Option<Vec<u8>>,
}

#[derive(Debug, Clone, Default)]
pub struct VaultFaceIndex {
    /// Decoded face bundles keyed by vault item id.
    faces: HashMap<ItemId, Arc<Vec<VaultFaceRecord>>>,
    /// Clusters with centroids and names (memory only).
    pub people: HashMap<u64, VaultPerson>,
    /// Items whose face bundle matches the current model revision (including
    /// items scanned with zero faces).
    pub scanned: HashSet<ItemId>,
    /// Optional biographical details and profile images keyed by person id.
    details: HashMap<u64, PersonDetails>,
}

#[derive(Debug, Clone)]
pub struct VaultScannedFace {
    pub face: Face,
    pub crop_jpeg: Vec<u8>,
}

#[derive(Debug, Clone)]
pub struct VaultScannedItem {
    pub id: ItemId,
    pub faces: Vec<VaultScannedFace>,
}

#[derive(Debug, Default)]
pub struct VaultScanReport {
    pub items: Vec<VaultScannedItem>,
    pub errors: usize,
}

fn push_u16(out: &mut Vec<u8>, n: usize) {
    out.extend_from_slice(&(n as u16).to_le_bytes());
}

fn push_u32(out: &mut Vec<u8>, n: usize) {
    out.extend_from_slice(&(n as u32).to_le_bytes());
}

fn encode_record(out: &mut Vec<u8>, record: &VaultFaceRecord) {
    for v in record.bbox {
        out.extend_from_slice(&v.to_le_bytes());
    }
    out.extend_from_slice(&record.score.to_le_bytes());
    out.extend_from_slice(&record.person_id.to_le_bytes());
    let label = record.label.as_deref().unwrap_or("").as_bytes();
    push_u16(out, label.len());
    out.extend_from_slice(label);
    push_u16(out, record.embedding.len());
    for v in &record.embedding {
        out.extend_from_slice(&v.to_le_bytes());
    }
    push_u32(out, record.crop_jpeg.len());
    out.extend_from_slice(&record.crop_jpeg);
}

/// Encodes a photo's faces into an opaque encrypted-embedding payload.
pub fn encode_bundle(records: &[VaultFaceRecord]) -> Result<Vec<u8>, String> {
    if records.len() > MAX_FACES_PER_ITEM {
        return Err(format!("too many faces in one photo: {}", records.len()));
    }
    let mut out = Vec::new();
    out.extend_from_slice(BUNDLE_MAGIC);
    out.push(BUNDLE_VERSION);
    push_u16(&mut out, records.len());
    for record in records {
        if record
            .label
            .as_ref()
            .is_some_and(|s| s.len() > u16::MAX as usize)
        {
            return Err("Face name is too long to save in the vault.".into());
        }
        if record.embedding.len() != sface::EMBEDDING_DIM {
            return Err("Unexpected face embedding size.".into());
        }
        encode_record(&mut out, record);
    }
    Ok(out)
}

struct Cursor<'a> {
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> Cursor<'a> {
    fn new(bytes: &'a [u8]) -> Self {
        Self { bytes, pos: 0 }
    }
    fn take(&mut self, n: usize) -> Result<&'a [u8], String> {
        let end = self.pos.checked_add(n).ok_or("face bundle overflow")?;
        let slice = self
            .bytes
            .get(self.pos..end)
            .ok_or_else(|| "face bundle is truncated".to_string())?;
        self.pos = end;
        Ok(slice)
    }
    fn u16(&mut self) -> Result<u16, String> {
        let b = self.take(2)?;
        Ok(u16::from_le_bytes([b[0], b[1]]))
    }
    fn u32(&mut self) -> Result<u32, String> {
        let b = self.take(4)?;
        Ok(u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    }
    fn u64(&mut self) -> Result<u64, String> {
        let b = self.take(8)?;
        Ok(u64::from_le_bytes([
            b[0], b[1], b[2], b[3], b[4], b[5], b[6], b[7],
        ]))
    }
    fn f32(&mut self) -> Result<f32, String> {
        let b = self.take(4)?;
        Ok(f32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    }
}

pub fn decode_bundle(bytes: &[u8]) -> Result<Vec<VaultFaceRecord>, String> {
    let mut c = Cursor::new(bytes);
    if c.take(4)? != BUNDLE_MAGIC {
        return Err("not a vault face bundle".into());
    }
    if c.take(1)?[0] != BUNDLE_VERSION {
        return Err("unsupported vault face bundle version".into());
    }
    let count = c.u16()? as usize;
    if count > MAX_FACES_PER_ITEM {
        return Err("vault face bundle has too many faces".into());
    }
    let mut out = Vec::with_capacity(count);
    for _ in 0..count {
        let bbox = [c.f32()?, c.f32()?, c.f32()?, c.f32()?];
        let score = c.f32()?;
        let person_id = c.u64()?;
        let label_len = c.u16()? as usize;
        let label_bytes = c.take(label_len)?;
        let label = if label_bytes.is_empty() {
            None
        } else {
            Some(
                String::from_utf8(label_bytes.to_vec())
                    .map_err(|_| "face label is not valid UTF-8".to_string())?,
            )
        };
        let dim = c.u16()? as usize;
        if dim != sface::EMBEDDING_DIM {
            return Err(format!("unexpected face embedding dimension {dim}"));
        }
        let mut embedding = Vec::with_capacity(dim);
        for _ in 0..dim {
            embedding.push(c.f32()?);
        }
        let crop_len = c.u32()? as usize;
        let crop_jpeg = c.take(crop_len)?.to_vec();
        out.push(VaultFaceRecord {
            bbox,
            score,
            person_id,
            label,
            embedding,
            crop_jpeg,
        });
    }
    if c.pos != bytes.len() {
        return Err("vault face bundle has trailing bytes".into());
    }
    Ok(out)
}

fn normalise(vector: &mut [f32]) {
    sface::l2_normalize(vector);
}

fn embed_is_current(embed: &Embedding) -> bool {
    embed.model_id == VAULT_FACE_MODEL_ID
        && embed.revision == VAULT_FACE_REVISION
        && embed.schema == VAULT_FACE_SCHEMA
        && embed.dim == sface::EMBEDDING_DIM as u16
        && embed.dtype == VAULT_FACE_DTYPE
}

/// A face count saved with the stored bundle it was read from.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub(crate) struct CachedFaceCount {
    bundle: String,
    faces: usize,
}

pub(crate) fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// Face counts for current scans, decrypting only bundles that `cache` does
/// not already describe. Also returns whether `cache` changed.
pub(crate) fn face_counts(
    reader: &LibraryReader,
    entries: &[(ItemId, Embedding)],
    cache: &mut HashMap<String, CachedFaceCount>,
) -> (Result<HashMap<ItemId, usize>, String>, bool) {
    let mut counts = HashMap::new();
    let mut changed = false;
    for (id, embed) in entries {
        if !embed_is_current(embed) {
            continue;
        }
        let Some(bundle) = reader.embedding_nonce(id).map(|nonce| hex(&nonce)) else {
            continue;
        };
        let key = hex(id);
        if let Some(saved) = cache.get(&key)
            && saved.bundle == bundle
        {
            counts.insert(*id, saved.faces);
            continue;
        }
        let Some(bytes) = reader.embedding_bytes(id) else {
            continue;
        };
        let faces = match decode_bundle(&bytes) {
            Ok(records) => records.len(),
            Err(error) => return (Err(error), changed),
        };
        cache.insert(key, CachedFaceCount { bundle, faces });
        changed = true;
        counts.insert(*id, faces);
    }
    (Ok(counts), changed)
}

impl VaultFaceIndex {
    /// Loads encrypted face bundles from an unlocked vault into memory.
    pub fn load(library: &Library, reader: &LibraryReader) -> Result<Self, String> {
        let entries: Vec<_> = library
            .entries()
            .iter()
            .filter_map(|entry| entry.embed.map(|embed| (entry.id, embed)))
            .collect();
        Self::load_entries_with_details(reader, &entries, library.person_details().clone())
    }

    /// Load from lightweight catalogue metadata so decryption can run on a
    /// background executor without moving the app's Library out of its session.
    pub(crate) fn load_entries(
        reader: &LibraryReader,
        entries: &[(ItemId, Embedding)],
    ) -> Result<Self, String> {
        Self::load_entries_with_details(reader, entries, HashMap::new())
    }

    pub(crate) fn load_entries_with_details(
        reader: &LibraryReader,
        entries: &[(ItemId, Embedding)],
        details: HashMap<u64, PersonDetails>,
    ) -> Result<Self, String> {
        let mut index = Self {
            details,
            ..Self::default()
        };
        for (id, embed) in entries {
            if !embed_is_current(embed) {
                continue;
            }
            let Some(bytes) = reader.embedding_bytes(id) else {
                continue;
            };
            let records = decode_bundle(&bytes)?;
            index.scanned.insert(*id);
            if !records.is_empty() {
                index.faces.insert(*id, Arc::new(records));
            }
        }
        index.rebuild_people();
        Ok(index)
    }

    pub fn face_person(&self, item_id: ItemId, face_index: usize) -> Result<u64, String> {
        self.faces
            .get(&item_id)
            .and_then(|records| records.get(face_index))
            .map(|record| record.person_id)
            .ok_or_else(|| "That face is no longer in the vault index.".to_string())
    }

    pub fn person_details(&self, person_id: u64) -> PersonDetails {
        self.details.get(&person_id).cloned().unwrap_or_default()
    }

    pub fn set_person_details(
        &mut self,
        person_id: u64,
        details: PersonDetails,
    ) -> Result<(), String> {
        details.validate().map_err(|error| error.to_string())?;
        self.details.insert(person_id, details);
        Ok(())
    }

    pub fn remove_person_details(&mut self, person_id: u64) {
        self.details.remove(&person_id);
    }

    fn rebuild_people(&mut self) {
        let old_names: HashMap<u64, Option<String>> = self
            .people
            .iter()
            .map(|(id, person)| (*id, person.name.clone()))
            .collect();
        let mut sums: HashMap<u64, Vec<f32>> = HashMap::new();
        let mut counts: HashMap<u64, usize> = HashMap::new();
        let mut names: HashMap<u64, Option<String>> = old_names;
        for records in self.faces.values() {
            for record in records.iter() {
                counts.entry(record.person_id).or_default();
                *counts.get_mut(&record.person_id).unwrap() += 1;
                if names
                    .get(&record.person_id)
                    .and_then(|n| n.as_deref())
                    .is_none_or(|n| n.trim().is_empty())
                    && let Some(label) = record.label.as_deref().filter(|l| !l.trim().is_empty())
                {
                    names.insert(record.person_id, Some(label.to_string()));
                }
                let sum = sums
                    .entry(record.person_id)
                    .or_insert_with(|| vec![0.0; record.embedding.len()]);
                if sum.len() == record.embedding.len() {
                    for (a, b) in sum.iter_mut().zip(&record.embedding) {
                        *a += *b;
                    }
                }
            }
        }
        let mut people = HashMap::new();
        for (id, count) in counts {
            let Some(mut centroid) = sums.remove(&id) else {
                continue;
            };
            normalise(&mut centroid);
            people.insert(
                id,
                VaultPerson {
                    id,
                    name: names.remove(&id).flatten(),
                    centroid,
                    face_count: count,
                },
            );
        }
        self.people = people;
        self.details
            .retain(|person_id, _| self.people.contains_key(person_id));
    }

    pub fn summaries(&self) -> Vec<VaultPersonSummary> {
        let mut photos: HashMap<u64, HashMap<ItemId, ()>> = HashMap::new();
        let mut covers: HashMap<u64, (f32, Vec<u8>)> = HashMap::new();
        for (item_id, records) in &self.faces {
            for record in records.iter() {
                photos
                    .entry(record.person_id)
                    .or_default()
                    .insert(*item_id, ());
                if !record.crop_jpeg.is_empty() {
                    let better = covers
                        .get(&record.person_id)
                        .is_none_or(|(score, _)| record.score > *score);
                    if better {
                        covers.insert(record.person_id, (record.score, record.crop_jpeg.clone()));
                    }
                }
            }
        }
        let mut out: Vec<VaultPersonSummary> = self
            .people
            .values()
            .map(|person| VaultPersonSummary {
                id: person.id,
                name: person.name.clone(),
                face_count: person.face_count,
                photo_count: photos.get(&person.id).map_or(0, |m| m.len()),
                details: self.details.get(&person.id).cloned().unwrap_or_default(),
                cover_jpeg: covers.get(&person.id).map(|(_, bytes)| bytes.clone()),
            })
            .collect();
        out.sort_by(|a, b| {
            let an = a.name.as_deref().unwrap_or("");
            let bn = b.name.as_deref().unwrap_or("");
            let empty_a = an.is_empty();
            let empty_b = bn.is_empty();
            empty_a
                .cmp(&empty_b)
                .then_with(|| {
                    if empty_a {
                        b.photo_count.cmp(&a.photo_count)
                    } else {
                        an.to_lowercase().cmp(&bn.to_lowercase())
                    }
                })
                .then_with(|| a.id.cmp(&b.id))
        });
        out
    }

    pub fn item_ids_for_person(&self, person_id: u64) -> HashSet<ItemId> {
        self.faces
            .iter()
            .filter_map(|(item_id, records)| {
                records
                    .iter()
                    .any(|record| record.person_id == person_id)
                    .then_some(*item_id)
            })
            .collect()
    }

    pub fn overlay_for_item(&self, item_id: &ItemId) -> Vec<NamedFace> {
        self.faces
            .get(item_id)
            .map(|records| {
                records
                    .iter()
                    .enumerate()
                    .map(|(index, record)| NamedFace {
                        id: None,
                        index,
                        person_id: Some(record.person_id),
                        bbox: record.bbox,
                        score: record.score,
                        name: record.label.clone(),
                    })
                    .collect()
            })
            .unwrap_or_default()
    }

    /// Only unscanned items enter this path. Stage just the affected clusters,
    /// not a copy of the whole index (including every encrypted cover crop).
    /// A failed write must leave counts, centroids and retry eligibility intact.
    pub(crate) fn commit_scan(
        &mut self,
        item_id: ItemId,
        faces: &[VaultScannedFace],
        persist: impl FnOnce(&[VaultFaceRecord]) -> Result<(), String>,
    ) -> Result<usize, String> {
        Ok(self.commit_scan_report(item_id, faces, persist)?.faces)
    }

    /// Commits a scan and reports new versus pre-existing identity assignments.
    pub(crate) fn commit_scan_report(
        &mut self,
        item_id: ItemId,
        faces: &[VaultScannedFace],
        persist: impl FnOnce(&[VaultFaceRecord]) -> Result<(), String>,
    ) -> Result<FaceAssignment, String> {
        if self.scanned.contains(&item_id) || self.faces.contains_key(&item_id) {
            return Err("Photo has already been scanned".into());
        }
        let mut changes = HashMap::<u64, VaultPerson>::new();
        let mut records = Vec::with_capacity(faces.len());
        let existing_people: HashSet<u64> = self.people.keys().copied().collect();
        let mut assignment = FaceAssignment {
            faces: faces.len(),
            ..FaceAssignment::default()
        };
        for scanned in faces {
            let mut embedding = scanned.face.embedding.clone();
            if embedding.len() != sface::EMBEDDING_DIM || !embedding.iter().all(|v| v.is_finite()) {
                return Err("Invalid face embedding; retry scanning this photo".into());
            }
            normalise(&mut embedding);

            // Later faces from this photo must see earlier provisional matches.
            let mut best: Option<(u64, f32)> = None;
            let untouched = self
                .people
                .values()
                .filter(|p| !changes.contains_key(&p.id));
            for person in changes.values().chain(untouched) {
                if person.centroid.len() != embedding.len() {
                    continue;
                }
                let score = sface::cosine(&person.centroid, &embedding);
                if score >= VAULT_CLUSTER_COSINE_THRESHOLD
                    && best.is_none_or(|(_, best_score)| score > best_score)
                {
                    best = Some((person.id, score));
                }
            }

            let (person_id, label) = match best {
                Some((id, _)) => {
                    let person = changes
                        .entry(id)
                        .or_insert_with(|| self.people[&id].clone());
                    let count = person.face_count.max(1) as f32;
                    for (c, e) in person.centroid.iter_mut().zip(&embedding) {
                        *c = *c * count + e;
                    }
                    normalise(&mut person.centroid);
                    person.face_count += 1;
                    (id, person.name.clone())
                }
                None => {
                    let mut id = rand::random::<u64>();
                    while id == 0 || self.people.contains_key(&id) || changes.contains_key(&id) {
                        id = rand::random::<u64>();
                    }
                    changes.insert(
                        id,
                        VaultPerson {
                            id,
                            name: None,
                            centroid: embedding.clone(),
                            face_count: 1,
                        },
                    );
                    (id, None)
                }
            };

            if existing_people.contains(&person_id) {
                assignment.known_faces += 1;
            } else {
                assignment.new_faces += 1;
            }

            records.push(VaultFaceRecord {
                bbox: scanned.face.bbox,
                score: scanned.face.score,
                person_id,
                label,
                embedding,
                crop_jpeg: scanned.crop_jpeg.clone(),
            });
        }
        persist(&records)?;
        self.people.extend(changes);
        if !records.is_empty() {
            self.faces.insert(item_id, Arc::new(records));
        }
        self.scanned.insert(item_id);
        Ok(assignment)
    }

    #[cfg(test)]
    fn apply_scanned_item(
        &mut self,
        id: ItemId,
        faces: &[VaultScannedFace],
    ) -> Vec<VaultFaceRecord> {
        self.commit_scan(id, faces, |_| Ok(())).unwrap();
        self.records_for_item(&id).to_vec()
    }

    /// Renames a person across all loaded records, returning affected items
    /// whose persisted bundles need rewriting.
    pub fn rename_person(&mut self, person_id: u64, name: Option<&str>) -> Vec<ItemId> {
        let label = name
            .map(str::trim)
            .filter(|n| !n.is_empty())
            .map(str::to_string);
        if let Some(person) = self.people.get_mut(&person_id) {
            person.name = label.clone();
        }
        let mut affected = Vec::new();
        for (item_id, records) in self.faces.iter_mut() {
            if records
                .iter()
                .any(|r| r.person_id == person_id && r.label != label)
            {
                for record in Arc::make_mut(records) {
                    if record.person_id == person_id {
                        record.label = label.clone();
                    }
                }
                affected.push(*item_id);
            }
        }
        affected
    }

    /// Merges `from` into `into`; returns affected items for persistence.
    pub fn merge_people(&mut self, from: u64, into: u64) -> Vec<ItemId> {
        if from == into || !self.people.contains_key(&from) || !self.people.contains_key(&into) {
            return Vec::new();
        }
        let into_label = self
            .people
            .get(&into)
            .and_then(|p| p.name.clone())
            .or_else(|| self.people.get(&from).and_then(|p| p.name.clone()));
        let merged_details = self.person_details(into).merged(&self.person_details(from));
        self.people.remove(&from);
        let mut affected = Vec::new();
        for (item_id, records) in self.faces.iter_mut() {
            // If the destination inherits a name, save it on its original
            // captures too, so removing the source captures cannot lose it.
            if records
                .iter()
                .any(|r| r.person_id == from || (r.person_id == into && r.label != into_label))
            {
                for record in Arc::make_mut(records) {
                    if record.person_id == from || record.person_id == into {
                        record.person_id = into;
                        record.label = into_label.clone();
                    }
                }
                affected.push(*item_id);
            }
        }
        if affected.is_empty() {
            return affected;
        }
        self.rebuild_people();
        self.details.insert(into, merged_details);
        self.details.remove(&from);
        if let Some(person) = self.people.get_mut(&into) {
            person.name = into_label;
        }
        affected
    }

    /// Replaces one face record in an item with a corrected detection,
    /// re-clustering it in memory.
    pub fn replace_face(
        &mut self,
        item_id: ItemId,
        face_index: usize,
        face: &Face,
        crop_jpeg: Vec<u8>,
    ) -> Result<Vec<ItemId>, String> {
        let old_label = self
            .faces
            .get(&item_id)
            .and_then(|records| records.get(face_index))
            .and_then(|record| record.label.clone());
        let Some(records) = self.faces.get_mut(&item_id) else {
            return Err("That vault item has no face index.".into());
        };
        if face_index >= records.len() {
            return Err("That face is no longer in the vault index.".into());
        }
        let mut embedding = face.embedding.clone();
        if embedding.len() != sface::EMBEDDING_DIM || !embedding.iter().all(|v| v.is_finite()) {
            return Err("Invalid corrected face embedding.".into());
        }
        Arc::make_mut(records).remove(face_index);
        self.rebuild_people();
        normalise(&mut embedding);
        let mut best: Option<(u64, f32)> = None;
        for person in self.people.values() {
            if person.centroid.len() != embedding.len() {
                continue;
            }
            let score = sface::cosine(&person.centroid, &embedding);
            if score >= VAULT_CLUSTER_COSINE_THRESHOLD
                && best.is_none_or(|(_, best_score)| score > best_score)
            {
                best = Some((person.id, score));
            }
        }
        let (person_id, label) = match best {
            Some((id, _)) => {
                if let Some(person) = self.people.get_mut(&id) {
                    let count = person.face_count.max(1) as f32;
                    let mut sum = vec![0.0f32; embedding.len()];
                    for (s, (c, e)) in sum.iter_mut().zip(person.centroid.iter().zip(&embedding)) {
                        *s = c * count + e;
                    }
                    normalise(&mut sum);
                    person.centroid = sum;
                    person.face_count += 1;
                    (id, person.name.clone())
                } else {
                    (id, None)
                }
            }
            None => {
                let mut id = rand::random::<u64>();
                while id == 0 || self.people.contains_key(&id) {
                    id = rand::random::<u64>();
                }
                self.people.insert(
                    id,
                    VaultPerson {
                        id,
                        name: old_label.clone(),
                        centroid: embedding.clone(),
                        face_count: 1,
                    },
                );
                (id, old_label)
            }
        };
        let record = VaultFaceRecord {
            bbox: face.bbox,
            score: face.score,
            person_id,
            label,
            embedding,
            crop_jpeg,
        };
        let records = Arc::make_mut(self.faces.entry(item_id).or_default());
        if face_index >= records.len() {
            records.push(record);
        } else {
            records.insert(face_index, record);
        }
        Ok(vec![item_id])
    }

    /// Adds a manually corrected face without replacing an existing capture.
    pub fn add_face(
        &mut self,
        item_id: ItemId,
        face: &Face,
        crop_jpeg: Vec<u8>,
    ) -> Result<Vec<ItemId>, String> {
        let mut embedding = face.embedding.clone();
        if embedding.len() != sface::EMBEDDING_DIM || !embedding.iter().all(|v| v.is_finite()) {
            return Err("Invalid corrected face embedding.".into());
        }
        normalise(&mut embedding);
        let mut best: Option<(u64, f32)> = None;
        for person in self.people.values() {
            if person.centroid.len() != embedding.len() {
                continue;
            }
            let score = sface::cosine(&person.centroid, &embedding);
            if score >= VAULT_CLUSTER_COSINE_THRESHOLD
                && best.is_none_or(|(_, best_score)| score > best_score)
            {
                best = Some((person.id, score));
            }
        }
        let (person_id, label) = match best {
            Some((id, _)) => {
                if let Some(person) = self.people.get_mut(&id) {
                    let count = person.face_count.max(1) as f32;
                    let mut sum = vec![0.0f32; embedding.len()];
                    for (s, (c, e)) in sum.iter_mut().zip(person.centroid.iter().zip(&embedding)) {
                        *s = c * count + e;
                    }
                    normalise(&mut sum);
                    person.centroid = sum;
                    person.face_count += 1;
                    (id, person.name.clone())
                } else {
                    (id, None)
                }
            }
            None => {
                let mut id = rand::random::<u64>();
                while id == 0 || self.people.contains_key(&id) {
                    id = rand::random::<u64>();
                }
                self.people.insert(
                    id,
                    VaultPerson {
                        id,
                        name: None,
                        centroid: embedding.clone(),
                        face_count: 1,
                    },
                );
                (id, None)
            }
        };
        let record = VaultFaceRecord {
            bbox: face.bbox,
            score: face.score,
            person_id,
            label,
            embedding,
            crop_jpeg,
        };
        Arc::make_mut(self.faces.entry(item_id).or_default()).push(record);
        Ok(vec![item_id])
    }

    /// Moves one sticky face record to an existing person (or a new unnamed
    /// person when `target_person` is None), re-clustering in memory.
    pub fn move_face_to_person(
        &mut self,
        item_id: ItemId,
        face_index: usize,
        target_person: Option<u64>,
    ) -> Result<Vec<ItemId>, String> {
        let Some(records) = self.faces.get_mut(&item_id) else {
            return Err("That vault item has no face index.".into());
        };
        if face_index >= records.len() {
            return Err("That face is no longer in the vault index.".into());
        }
        let (target_id, label) = match target_person {
            Some(id) => {
                if !self.people.contains_key(&id) {
                    return Err("The target person is no longer in this vault.".into());
                }
                let label = self.people.get(&id).and_then(|p| p.name.clone());
                (id, label)
            }
            None => {
                let mut id = rand::random::<u64>();
                while id == 0 || self.people.contains_key(&id) {
                    id = rand::random::<u64>();
                }
                let embedding = records[face_index].embedding.clone();
                self.people.insert(
                    id,
                    VaultPerson {
                        id,
                        name: None,
                        centroid: embedding,
                        face_count: 0,
                    },
                );
                (id, None)
            }
        };
        if records[face_index].person_id == target_id {
            return Ok(Vec::new());
        }
        let records = Arc::make_mut(records);
        records[face_index].person_id = target_id;
        records[face_index].label = label;
        self.rebuild_people();
        Ok(vec![item_id])
    }

    /// Removes one selected face record from an item while retaining its
    /// scanned marker, returning the affected item id for encrypted persistence.
    pub fn remove_face(
        &mut self,
        item_id: ItemId,
        face_index: usize,
    ) -> Result<Vec<ItemId>, String> {
        let Some(records) = self.faces.get_mut(&item_id) else {
            return Err("That vault item has no face index.".into());
        };
        if face_index >= records.len() {
            return Err("That face is no longer in the vault index.".into());
        }
        Arc::make_mut(records).remove(face_index);
        if records.is_empty() {
            self.faces.remove(&item_id);
        }
        self.rebuild_people();
        Ok(vec![item_id])
    }

    /// Removes the cover face for a person (highest-scoring face with a
    /// cover crop, matching `summaries()`), returning affected item ids.
    pub fn remove_cover_face(&mut self, person_id: u64) -> Vec<ItemId> {
        let mut best: Option<(ItemId, usize, f32, bool)> = None;
        for (item_id, records) in &self.faces {
            for (index, record) in records.iter().enumerate() {
                if record.person_id != person_id {
                    continue;
                }
                let has_crop = !record.crop_jpeg.is_empty();
                let replace = match best {
                    None => true,
                    Some((_, _, best_score, best_crop)) => {
                        (has_crop && !best_crop)
                            || (has_crop == best_crop && record.score > best_score)
                    }
                };
                if replace {
                    best = Some((*item_id, index, record.score, has_crop));
                }
            }
        }
        let Some((item_id, index, _, _)) = best else {
            return Vec::new();
        };
        if let Some(records) = self.faces.get_mut(&item_id) {
            if index < records.len() {
                Arc::make_mut(records).remove(index);
            }
            if records.is_empty() {
                self.faces.remove(&item_id);
            }
        }
        self.rebuild_people();
        vec![item_id]
    }

    /// Removes every face capture of a person across all vault items.
    pub fn remove_person(&mut self, person_id: u64) -> Vec<ItemId> {
        let mut affected = Vec::new();
        for (item_id, records) in self.faces.iter_mut() {
            if records.iter().any(|record| record.person_id == person_id) {
                Arc::make_mut(records).retain(|record| record.person_id != person_id);
                affected.push(*item_id);
            }
        }
        let empty: Vec<ItemId> = self
            .faces
            .iter()
            .filter(|(_, records)| records.is_empty())
            .map(|(id, _)| *id)
            .collect();
        for item_id in empty {
            self.faces.remove(&item_id);
        }
        self.people.remove(&person_id);
        self.rebuild_people();
        affected
    }

    pub fn records_for_item(&self, item_id: &ItemId) -> &[VaultFaceRecord] {
        self.faces
            .get(item_id)
            .map_or(&[], |records| records.as_slice())
    }
}

/// Persists one item's face records into the unlocked vault as an encrypted
/// embedding bundle (and updates the reader's in-memory offset map).
pub fn persist_item(
    library: &mut Library,
    reader: &LibraryReader,
    item_id: ItemId,
    records: &[VaultFaceRecord],
) -> Result<(), String> {
    edit::persist(library, reader, vec![edit::bundle(item_id, records)?])
}

/// Background vault scan chunk: decrypts each photo, detects/embeds faces and
/// prepares encrypted-cover JPEGs. No face data is written to disk here.
pub fn scan_vault_chunk(
    reader: Arc<LibraryReader>,
    items: Vec<ItemId>,
    models_override: Option<&Path>,
) -> Result<VaultScanReport, String> {
    let models_dir = match models_override {
        Some(dir) => dir.to_path_buf(),
        None => crate::faces::models_dir().ok_or_else(|| {
            "Face models not found. Run scripts/fetch-face-models.sh or bundle assets/faces."
                .to_string()
        })?,
    };
    let mut engine = FaceEngine::load_from_dir(&models_dir)?;
    let mut report = VaultScanReport::default();
    for item_id in items {
        let bytes = match reader.bytes(&item_id) {
            Ok(bytes) => bytes,
            Err(_) => {
                report.errors += 1;
                continue;
            }
        };
        let Some(decoded) = crate::media::thumb::decode_bytes_for_analysis(
            &bytes,
            crate::media::thumb::PREVIEW_MAX,
        ) else {
            report.errors += 1;
            continue;
        };
        let rgb = decoded.to_rgb8();
        match engine.analyze(&rgb) {
            Ok(faces) => {
                let scanned_faces = faces
                    .into_iter()
                    .map(|face| {
                        let crop_jpeg = face_crop_rgb(&rgb, face.bbox, CROP_SIZE)
                            .and_then(|crop| encode_jpeg(&crop, 80))
                            .unwrap_or_default();
                        VaultScannedFace { face, crop_jpeg }
                    })
                    .collect();
                report.items.push(VaultScannedItem {
                    id: item_id,
                    faces: scanned_faces,
                });
            }
            Err(_) => report.errors += 1,
        }
    }
    Ok(report)
}

/// Builds a `VaultScannedFace` helper from raw RGB (used by tests).
pub fn scanned_faces_from_rgb(
    engine: &mut FaceEngine,
    rgb: &RgbImage,
) -> Result<Vec<VaultScannedFace>, String> {
    let faces = engine.analyze(rgb)?;
    Ok(faces
        .into_iter()
        .map(|face| {
            let crop_jpeg = face_crop_rgb(rgb, face.bbox, CROP_SIZE)
                .and_then(|crop| encode_jpeg(&crop, 80))
                .unwrap_or_default();
            VaultScannedFace { face, crop_jpeg }
        })
        .collect())
}

/// True when an entry holds a current-revision vault face bundle.
pub fn entry_has_current_face_bundle(entry: &Entry) -> bool {
    entry.embed.is_some_and(|embed| embed_is_current(&embed))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vault::Library;
    use std::path::PathBuf;

    fn record(person: u64, x: f32) -> VaultFaceRecord {
        let mut embedding = vec![0.0f32; sface::EMBEDDING_DIM];
        embedding[0] = 1.0;
        VaultFaceRecord {
            bbox: [x, 1.0, 10.0, 12.0],
            score: 0.9,
            person_id: person,
            label: Some("Ada".into()),
            embedding,
            crop_jpeg: vec![1, 2, 3],
        }
    }

    #[test]
    fn bundle_round_trips_records() {
        let records = vec![record(7, 1.0), record(7, 20.0)];
        let bytes = encode_bundle(&records).unwrap();
        let decoded = decode_bundle(&bytes).unwrap();
        assert_eq!(decoded.len(), 2);
        assert_eq!(decoded[0].person_id, 7);
        assert_eq!(decoded[0].label.as_deref(), Some("Ada"));
        assert_eq!(decoded[0].bbox, records[0].bbox);
        assert_eq!(decoded[0].embedding, records[0].embedding);
        assert_eq!(decoded[0].crop_jpeg, vec![1, 2, 3]);
    }

    #[test]
    fn bad_bundles_are_rejected() {
        assert!(decode_bundle(b"nope").is_err());
        let mut bytes = encode_bundle(&[record(1, 0.0)]).unwrap();
        bytes.pop();
        assert!(decode_bundle(&bytes).is_err());
    }

    fn scanned(_person: u64, x: f32, direction: f32) -> VaultScannedFace {
        let mut embedding = vec![0.0f32; sface::EMBEDDING_DIM];
        embedding[0] = direction;
        VaultScannedFace {
            face: Face {
                bbox: [x, 1.0, 10.0, 12.0],
                landmarks: [[0.0; 2]; 5],
                score: 0.9,
                embedding,
            },
            crop_jpeg: vec![4, 5, 6],
        }
    }

    #[test]
    fn failed_scan_preserves_existing_centroid_and_does_not_create_a_person() {
        let mut index = VaultFaceIndex::default();
        let first = index.apply_scanned_item([1; 16], &[scanned(0, 0., 1.)]);
        let person = first[0].person_id;
        index.rename_person(person, Some("Ada"));
        let before = index.people[&person].centroid.clone();
        let mut changed = scanned(0, 10., 1.);
        changed.face.embedding[1] = 0.1;
        let faces = [changed, scanned(0, 30., -1.)];
        let id = [2; 16];
        let result = index.commit_scan(id, &faces, |records| {
            assert_eq!(records.len(), 2);
            assert_eq!(records[0].label.as_deref(), Some("Ada"));
            assert_ne!(records[1].person_id, person);
            Err("simulated write failure".into())
        });
        assert!(result.is_err());
        assert!(!index.scanned.contains(&id));
        assert!(index.records_for_item(&id).is_empty());
        assert_eq!(index.people.len(), 1);
        assert_eq!(index.people[&person].centroid, before);
        assert_eq!(index.people[&person].face_count, 1);
        assert_eq!(index.commit_scan(id, &faces, |_| Ok(())).unwrap(), 2);
        assert_eq!(index.people[&person].face_count, 2);
        assert_eq!(index.people.len(), 2);
        assert_ne!(index.people[&person].centroid, before);
        assert!(index.commit_scan(id, &faces, |_| panic!()).is_err());
    }

    #[test]
    fn scan_assignment_distinguishes_new_and_known_vault_faces() {
        let mut index = VaultFaceIndex::default();
        let first = index
            .commit_scan_report([1; 16], &[scanned(0, 0., 1.)], |_| Ok(()))
            .unwrap();
        assert_eq!(
            first,
            FaceAssignment {
                faces: 1,
                new_faces: 1,
                known_faces: 0,
            }
        );
        let second = index
            .commit_scan_report(
                [2; 16],
                &[scanned(0, 10., 1.), scanned(0, 20., -1.)],
                |_| Ok(()),
            )
            .unwrap();
        assert_eq!(
            second,
            FaceAssignment {
                faces: 2,
                new_faces: 1,
                known_faces: 1,
            }
        );
    }

    #[test]
    fn invalid_face_does_not_persist_a_partial_or_empty_scan() {
        let mut index = VaultFaceIndex::default();
        let mut invalid = scanned(0, 10., 1.);
        invalid.face.embedding.clear();
        let id = [3; 16];
        assert!(
            index
                .commit_scan(id, &[scanned(0, 0., 1.), invalid], |_| panic!())
                .is_err()
        );
        assert!(index.people.is_empty());
        assert!(index.scanned.is_empty());
        assert!(index.faces.is_empty());
    }

    #[test]
    fn vault_clusters_rename_and_merge_in_memory() {
        let mut index = VaultFaceIndex::default();
        let item_a = [1u8; 16];
        let item_b = [2u8; 16];
        let first =
            index.apply_scanned_item(item_a, &[scanned(0, 0.0, 1.0), scanned(0, 20.0, -1.0)]);
        assert_eq!(first.len(), 2);
        assert_eq!(index.people.len(), 2);
        let person_a = first[0].person_id;
        let person_b = first[1].person_id;
        assert_ne!(person_a, person_b);

        let second = index.apply_scanned_item(item_b, &[scanned(0, 5.0, 1.0)]);
        assert_eq!(second[0].person_id, person_a);
        assert_eq!(index.people.get(&person_a).unwrap().face_count, 2);
        assert_eq!(index.summaries().len(), 2);
        assert_eq!(index.item_ids_for_person(person_a).len(), 2);

        let affected = index.rename_person(person_a, Some("Ada"));
        assert_eq!(affected.len(), 2);
        assert_eq!(
            index.people.get(&person_a).unwrap().name.as_deref(),
            Some("Ada")
        );
        assert!(
            index
                .overlay_for_item(&item_b)
                .iter()
                .all(|face| face.name.as_deref() == Some("Ada"))
        );

        let affected = index.merge_people(person_b, person_a);
        assert_eq!(affected.len(), 1);
        assert_eq!(index.people.len(), 1);
        assert_eq!(index.people.get(&person_a).unwrap().face_count, 3);
        assert_eq!(index.faces.get(&item_a).unwrap()[0].person_id, person_a);
    }

    #[test]
    fn vault_remove_selected_face_preserves_other_records_and_scan_marker() {
        let mut index = VaultFaceIndex::default();
        let item_a = [1u8; 16];
        let item_b = [2u8; 16];
        let records =
            index.apply_scanned_item(item_a, &[scanned(0, 0.0, 1.0), scanned(0, 20.0, 1.0)]);
        let person = records[0].person_id;
        index.apply_scanned_item(item_b, &[scanned(0, 0.0, -1.0)]);

        assert_eq!(index.remove_face(item_a, 0).unwrap(), vec![item_a]);
        assert_eq!(index.records_for_item(&item_a).len(), 1);
        assert_eq!(index.records_for_item(&item_b).len(), 1);
        assert!(index.scanned.contains(&item_a));

        assert_eq!(index.remove_face(item_a, 0).unwrap(), vec![item_a]);
        assert!(index.records_for_item(&item_a).is_empty());
        assert!(index.scanned.contains(&item_a));
        assert!(!index.people.contains_key(&person));
        assert_eq!(index.records_for_item(&item_b).len(), 1);
    }

    #[test]
    fn vault_face_removal_preserves_details_until_the_persons_last_capture() {
        let mut index = VaultFaceIndex::default();
        let item_a = [1u8; 16];
        let item_b = [2u8; 16];
        let first = index.apply_scanned_item(item_a, &[scanned(0, 0.0, 1.0)]);
        let person = first[0].person_id;
        let second = index.apply_scanned_item(item_b, &[scanned(0, 20.0, 1.0)]);
        assert_eq!(second[0].person_id, person);
        let details = PersonDetails {
            birth_date: Some("1990-01-02".into()),
            death_date: None,
            profile_image: None,
        };
        index.set_person_details(person, details.clone()).unwrap();

        index.remove_face(item_a, 0).unwrap();
        assert!(index.records_for_item(&item_a).is_empty());
        assert!(index.people.contains_key(&person));
        assert_eq!(index.person_details(person), details);

        index.remove_face(item_b, 0).unwrap();
        assert!(!index.people.contains_key(&person));
        assert_eq!(index.person_details(person), PersonDetails::default());
    }

    #[test]
    fn vault_remove_selected_face_persists_without_changing_photo_bytes() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("remove-face.pvlib");
        let mut library = Library::create_with(
            &path,
            "test",
            crate::vault::crypto::KdfParams {
                m_cost: 8,
                t_cost: 1,
                ..Default::default()
            },
            false,
        )
        .unwrap();
        let bytes = include_bytes!("../../assets/guide/provenance/examples/06-camera-exif.jpg");
        let item_a = library.add("a.jpg", 0, bytes).unwrap();
        let mut other_bytes = bytes.to_vec();
        other_bytes.push(b'\n');
        let item_b = library.add("b.jpg", 0, &other_bytes).unwrap();
        let reader = library.reader().unwrap();
        let original_a = reader.bytes(&item_a).unwrap();
        let original_b = reader.bytes(&item_b).unwrap();
        persist_item(
            &mut library,
            &reader,
            item_a,
            &[record(7, 1.0), record(7, 20.0)],
        )
        .unwrap();
        persist_item(&mut library, &reader, item_b, &[record(8, 1.0)]).unwrap();
        let mut index = VaultFaceIndex::load(&library, &reader).unwrap();

        index
            .commit_edit(&mut library, &reader, |draft| draft.remove_face(item_a, 0))
            .unwrap();
        assert_eq!(reader.bytes(&item_a).unwrap(), original_a);
        assert_eq!(reader.bytes(&item_b).unwrap(), original_b);
        let reloaded = VaultFaceIndex::load(&library, &reader).unwrap();
        assert_eq!(reloaded.records_for_item(&item_a).len(), 1);
        assert_eq!(reloaded.records_for_item(&item_b).len(), 1);
        assert!(reloaded.scanned.contains(&item_a));

        index
            .commit_edit(&mut library, &reader, |draft| draft.remove_face(item_a, 0))
            .unwrap();
        assert_eq!(reader.bytes(&item_a).unwrap(), original_a);
        drop(reader);
        drop(library);

        let reopened = Library::unlock(&path, "test").unwrap();
        let reader = reopened.reader().unwrap();
        assert_eq!(reader.bytes(&item_a).unwrap(), original_a);
        assert_eq!(reader.bytes(&item_b).unwrap(), original_b);
        let reloaded = VaultFaceIndex::load(&reopened, &reader).unwrap();
        assert!(reloaded.records_for_item(&item_a).is_empty());
        assert!(reloaded.scanned.contains(&item_a));
        assert_eq!(reloaded.records_for_item(&item_b).len(), 1);
        assert!(!reloaded.people.contains_key(&7));
    }

    #[test]
    fn person_details_persist_reopen_and_compact() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("person-details.pvlib");
        let mut library = Library::create_with(
            &path,
            "test",
            crate::vault::crypto::KdfParams {
                m_cost: 8,
                t_cost: 1,
                ..Default::default()
            },
            false,
        )
        .unwrap();
        let bytes = include_bytes!("../../assets/guide/provenance/examples/06-camera-exif.jpg");
        let item = library.add("person.jpg", 0, bytes).unwrap();
        let reader = library.reader().unwrap();
        let original = reader.bytes(&item).unwrap();
        persist_item(&mut library, &reader, item, &[record(42, 1.0)]).unwrap();
        let details = PersonDetails {
            birth_date: Some("1990-01-02".into()),
            death_date: Some("2020-03-04".into()),
            profile_image: Some(vec![0xff, 0xd8, 0xff, 0xd9]),
        };
        library.set_person_details(42, details.clone()).unwrap();

        let index = VaultFaceIndex::load(&library, &reader).unwrap();
        assert_eq!(index.person_details(42), details);
        library.compact().unwrap();
        drop(reader);
        drop(library);

        let reopened = Library::unlock(&path, "test").unwrap();
        let reader = reopened.reader().unwrap();
        assert_eq!(reader.bytes(&item).unwrap(), original);
        let index = VaultFaceIndex::load(&reopened, &reader).unwrap();
        assert_eq!(index.person_details(42), details);

        let mut reopened = reopened;
        reopened.remove_person_details(42).unwrap();
        reopened.compact().unwrap();
        drop(reader);
        drop(reopened);

        let reopened = Library::unlock(&path, "test").unwrap();
        let reader = reopened.reader().unwrap();
        let index = VaultFaceIndex::load(&reopened, &reader).unwrap();
        assert_eq!(index.person_details(42), PersonDetails::default());
        assert_eq!(reader.bytes(&item).unwrap(), original);
    }

    #[test]
    fn vault_removes_cover_faces_and_persons_in_memory() {
        let mut index = VaultFaceIndex::default();
        let item_a = [1u8; 16];
        let item_b = [2u8; 16];
        let records =
            index.apply_scanned_item(item_a, &[scanned(0, 0.0, 1.0), scanned(0, 20.0, 1.0)]);
        let person = records[0].person_id;
        assert_eq!(records.len(), 2);
        assert_eq!(index.people.get(&person).unwrap().face_count, 2);

        let affected = index.remove_cover_face(person);
        assert_eq!(affected, vec![item_a]);
        assert_eq!(index.people.get(&person).unwrap().face_count, 1);
        let affected = index.remove_cover_face(person);
        assert_eq!(affected, vec![item_a]);
        assert!(!index.people.contains_key(&person));

        let records = index.apply_scanned_item(item_b, &[scanned(0, 0.0, -1.0)]);
        let other = records[0].person_id;
        assert_eq!(index.remove_person(other), vec![item_b]);
        assert!(index.people.is_empty());
    }

    #[test]
    fn adding_a_missing_face_appends_and_reuses_the_cluster() {
        let mut index = VaultFaceIndex::default();
        let item = [1; 16];
        let first = scanned(0, 0., 1.);
        index.add_face(item, &first.face, first.crop_jpeg).unwrap();
        let second = scanned(0, 10., 1.);
        index
            .add_face(item, &second.face, second.crop_jpeg)
            .unwrap();
        let records = index.faces.get(&item).unwrap();
        assert_eq!(records.len(), 2);
        assert_eq!(records[0].person_id, records[1].person_id);
        assert_eq!(index.people.len(), 1);
        assert_eq!(index.people.values().next().unwrap().face_count, 2);
    }

    #[test]
    fn vault_moves_a_face_between_people_and_creates_new_person() {
        let mut index = VaultFaceIndex::default();
        let item = [1u8; 16];
        let records =
            index.apply_scanned_item(item, &[scanned(0, 0.0, 1.0), scanned(0, 20.0, -1.0)]);
        let first = records[0].person_id;
        let second = records[1].person_id;
        assert_ne!(first, second);
        let affected = index.move_face_to_person(item, 1, Some(first)).unwrap();
        assert_eq!(affected, vec![item]);
        assert_eq!(index.people.get(&first).unwrap().face_count, 2);
        assert!(!index.people.contains_key(&second));
        let affected = index.move_face_to_person(item, 0, None).unwrap();
        assert_eq!(affected, vec![item]);
        assert_eq!(index.people.len(), 2);
    }

    #[test]
    fn vault_replaces_one_face_and_reclusters() {
        let mut index = VaultFaceIndex::default();
        let item = [1u8; 16];
        let records =
            index.apply_scanned_item(item, &[scanned(0, 0.0, 1.0), scanned(0, 20.0, -1.0)]);
        let old_person = records[0].person_id;
        let face = Face {
            bbox: [5.0, 6.0, 12.0, 14.0],
            landmarks: [[0.0; 2]; 5],
            score: 0.95,
            embedding: vec![1.0, 0.0, 0.0, 0.0]
                .into_iter()
                .chain(std::iter::repeat_n(0.0, sface::EMBEDDING_DIM - 4))
                .collect(),
        };
        let affected = index.replace_face(item, 1, &face, vec![7, 8, 9]).unwrap();
        assert_eq!(affected, vec![item]);
        let overlay = index.overlay_for_item(&item);
        assert_eq!(overlay.len(), 2);
        assert_eq!(overlay[1].bbox, face.bbox);
        assert_eq!(index.people.get(&old_person).unwrap().face_count, 2);
    }

    #[test]
    fn vault_bundle_persists_compacts_and_reloads_encrypted() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("faces.pvlib");
        let mut library = Library::create(&path, "password", false).unwrap();
        let id = library.add("portrait.jpg", 123, &[9u8; 2048]).unwrap();
        let records = vec![record(7, 4.0)];
        let reader = library.reader().unwrap();
        persist_item(&mut library, &reader, id, &records).unwrap();

        // A rejected write must be retryable in the same session, including
        // a real, empty bundle which should not be analysed again after reopen.
        let blank = library.add("blank.jpg", 124, &[8u8; 100]).unwrap();
        let mut index = VaultFaceIndex::load(&library, &reader).unwrap();
        let rejected = index.commit_scan(blank, &[], |rows| {
            persist_item(&mut library, &reader, [0; 16], rows)
        });
        assert!(rejected.is_err());
        assert!(!index.scanned.contains(&blank));
        index
            .commit_scan(blank, &[], |rows| {
                persist_item(&mut library, &reader, blank, rows)
            })
            .unwrap();
        assert!(index.scanned.contains(&blank));
        drop(reader);
        library.compact().unwrap();
        drop(library);

        // Locked bytes must not contain the face label.
        let raw = std::fs::read(&path).unwrap();
        assert!(!raw.windows(3).any(|w| w == b"Ada"));

        let reopened = Library::unlock(&path, "password").unwrap();
        let reader = reopened.reader().unwrap();
        let index = VaultFaceIndex::load(&reopened, &reader).unwrap();
        assert!(index.scanned.contains(&blank));
        assert!(index.records_for_item(&blank).is_empty());
        assert!(index.scanned.contains(&id));
        assert_eq!(index.faces.get(&id).unwrap().len(), 1);
        assert_eq!(index.people.get(&7).unwrap().name.as_deref(), Some("Ada"));
        assert_eq!(index.overlay_for_item(&id).len(), 1);
    }

    const REMOVE_CAMERA: &[u8] =
        include_bytes!("../../assets/guide/provenance/examples/06-camera-exif.jpg");
    const REMOVE_LONDON: &[u8] =
        include_bytes!("../../assets/guide/provenance/examples/01-london.jpg");

    fn remove_ui_record(person_id: u64, x: f32, label: Option<&str>) -> VaultFaceRecord {
        let mut embedding = vec![0.0; sface::EMBEDDING_DIM];
        embedding[0] = 1.0;
        VaultFaceRecord {
            bbox: [x, 50.0, 120.0, 120.0],
            score: 0.99,
            person_id,
            label: label.map(str::to_string),
            embedding,
            crop_jpeg: REMOVE_CAMERA.to_vec(),
        }
    }

    fn remove_item_id(library: &Library, name: &str) -> ItemId {
        library
            .entries()
            .iter()
            .find(|entry| entry.name == name)
            .unwrap()
            .id
    }

    /// Regenerate the synthetic vault used by the Gallery removal driver:
    /// `ASSETVAULT_REMOVE_FACE_FIXTURE=tests/fixtures/mcp/remove-face-demo.pvlib cargo test faces::vault::tests::generate_remove_face_vault_fixture -- --ignored --exact`
    #[test]
    #[ignore]
    fn generate_remove_face_vault_fixture() {
        let path = std::env::var("ASSETVAULT_REMOVE_FACE_FIXTURE")
            .map(PathBuf::from)
            .expect("ASSETVAULT_REMOVE_FACE_FIXTURE must name the output .pvlib");
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).unwrap();
        }
        let _ = std::fs::remove_file(&path);
        let mut library = Library::create_with(
            &path,
            "guide",
            crate::vault::crypto::KdfParams {
                m_cost: 8,
                t_cost: 1,
                ..Default::default()
            },
            false,
        )
        .unwrap();
        let first = library.add("first.jpg", 0, REMOVE_CAMERA).unwrap();
        let mut second_bytes = REMOVE_LONDON.to_vec();
        second_bytes.push(b'\n');
        let second = library.add("second.jpg", 0, &second_bytes).unwrap();
        let mut stray_bytes = REMOVE_CAMERA.to_vec();
        stray_bytes.extend_from_slice(b"\n\n");
        let stray = library.add("stray.jpg", 0, &stray_bytes).unwrap();
        let reader = library.reader().unwrap();
        persist_item(
            &mut library,
            &reader,
            first,
            &[
                remove_ui_record(42, 60.0, Some("Ada")),
                remove_ui_record(42, 410.0, Some("Ada")),
            ],
        )
        .unwrap();
        persist_item(
            &mut library,
            &reader,
            second,
            &[remove_ui_record(7, 250.0, Some("Ada"))],
        )
        .unwrap();
        persist_item(
            &mut library,
            &reader,
            stray,
            &[remove_ui_record(99, 250.0, None)],
        )
        .unwrap();
        library
            .set_person_details(
                42,
                PersonDetails {
                    birth_date: Some("1990-01-02".into()),
                    death_date: Some("2020-03-04".into()),
                    profile_image: Some(REMOVE_CAMERA.to_vec()),
                },
            )
            .unwrap();
        println!(
            "created {} with items {:?}, {:?}, {:?}",
            path.display(),
            first,
            second,
            stray
        );
    }

    /// Verify the final on-disk state after the Gallery removal driver:
    /// `ASSETVAULT_VERIFY_REMOVE_VAULT=/tmp/av-remove-vault-linux/Documents/demo.pvlib cargo test faces::vault::tests::verify_remove_face_vault_fixture -- --ignored --exact`
    #[test]
    #[ignore]
    fn verify_remove_face_vault_fixture() {
        let path = std::env::var("ASSETVAULT_VERIFY_REMOVE_VAULT")
            .map(PathBuf::from)
            .expect("ASSETVAULT_VERIFY_REMOVE_VAULT must name the modified .pvlib");
        let library = Library::unlock(&path, "guide").unwrap();
        let first = remove_item_id(&library, "first.jpg");
        let second = remove_item_id(&library, "second.jpg");
        let stray = remove_item_id(&library, "stray.jpg");
        let reader = library.reader().unwrap();
        assert_eq!(reader.bytes(&first).unwrap(), REMOVE_CAMERA);
        let mut second_bytes = REMOVE_LONDON.to_vec();
        second_bytes.push(b'\n');
        assert_eq!(reader.bytes(&second).unwrap(), second_bytes);
        let mut stray_bytes = REMOVE_CAMERA.to_vec();
        stray_bytes.extend_from_slice(b"\n\n");
        assert_eq!(reader.bytes(&stray).unwrap(), stray_bytes);

        let index = VaultFaceIndex::load(&library, &reader).unwrap();
        assert!(index.records_for_item(&first).is_empty());
        assert_eq!(index.records_for_item(&second).len(), 1);
        assert!(index.records_for_item(&stray).is_empty());
        for item in [first, second, stray] {
            assert!(
                index.scanned.contains(&item),
                "scan marker was lost for {item:?}"
            );
        }
        assert!(!index.people.contains_key(&42));
        assert!(!index.people.contains_key(&99));
        assert!(index.people.contains_key(&7));
        assert!(!library.person_details().contains_key(&42));
    }
}
