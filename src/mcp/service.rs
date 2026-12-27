//! Filesystem and vault operations exposed by the headless MCP server.
//!
//! This module deliberately has no MCP or GPUI dependencies. Every asset is
//! resolved inside an explicitly configured root; clients never supply paths.

use crate::faces::index::{FaceIndex, default_index_path};
use crate::faces::vault::VaultFaceIndex;
use crate::fsutil::{display_os_str, legacy_path_key, path_key};
use crate::image_text::{CAPTION_PREFIX, ImageText, concept_changes, load_folder, save_folder};
use crate::inspector_preferences::InspectorPreferences;
use crate::media::metadata::{
    LibraryMetadata, is_absent_exif_error, metadata_from_lines, read_metadata_lines,
};
use crate::media::scan::{MediaFile, is_supported_3d, is_supported_image, is_supported_media};
use crate::vault::catalogue::Entry;
use crate::vault::{ItemId, Library, LibraryReader};
use serde_json::{Value, json};
use std::collections::{BTreeSet, HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

const MAX_SEARCH_LIMIT: usize = 100;
const MAX_METADATA_BYTES: u64 = 64 * 1024 * 1024;
const HIDDEN_CONCEPT: &str = "assetvault:hidden";
const INTERNAL_PREFIX: &str = "assetvault:";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SourceKind {
    Folder,
    Vault,
}

impl SourceKind {
    fn as_str(self) -> &'static str {
        match self {
            Self::Folder => "folder",
            Self::Vault => "vault",
        }
    }
}

#[derive(Clone, Debug)]
pub(crate) struct Source {
    pub(crate) id: String,
    pub(crate) name: String,
    pub(crate) root: PathBuf,
    pub(crate) kind: SourceKind,
}

struct FolderScan {
    files: Vec<MediaFile>,
    preferences: InspectorPreferences,
    legacy_path_keys: HashMap<String, BTreeSet<String>>,
}

pub(crate) struct Service {
    sources: Vec<Source>,
    allow_mutations: bool,
    preferences_path: PathBuf,
    face_index_path: PathBuf,
    vaults: Mutex<HashMap<String, Library>>,
}

impl Service {
    pub(crate) fn new(roots: Vec<PathBuf>, allow_mutations: bool) -> Result<Self, String> {
        let mut sources = Vec::new();
        let mut seen = HashSet::new();
        for root in roots {
            let root = fs::canonicalize(&root)
                .map_err(|error| format!("Could not open MCP root {}: {error}", root.display()))?;
            if !seen.insert(root.clone()) {
                return Err(format!(
                    "MCP root was supplied more than once: {}",
                    root.display()
                ));
            }
            let metadata = fs::metadata(&root).map_err(|error| {
                format!("Could not inspect MCP root {}: {error}", root.display())
            })?;
            let kind = if metadata.is_dir() {
                SourceKind::Folder
            } else if metadata.is_file()
                && root
                    .extension()
                    .and_then(|value| value.to_str())
                    .is_some_and(|extension| extension.eq_ignore_ascii_case("pvlib"))
            {
                SourceKind::Vault
            } else {
                return Err(format!(
                    "MCP root must be a directory or .pvlib file: {}",
                    root.display()
                ));
            };
            let name = root
                .file_name()
                .map(display_os_str)
                .unwrap_or_else(|| "PrismVault".to_string());
            let id = source_id(kind, &root);
            sources.push(Source {
                id,
                name,
                root,
                kind,
            });
        }
        sources.sort_by(|left, right| left.id.cmp(&right.id));
        let preferences_path = dirs::config_dir()
            .unwrap_or_else(std::env::temp_dir)
            .join("assetvault/inspector.json");
        Ok(Self {
            sources,
            allow_mutations,
            preferences_path,
            face_index_path: default_index_path(),
            vaults: Mutex::new(HashMap::new()),
        })
    }

    #[cfg(test)]
    fn with_test_paths(
        roots: Vec<PathBuf>,
        allow_mutations: bool,
        preferences_path: PathBuf,
        face_index_path: PathBuf,
    ) -> Result<Self, String> {
        let mut service = Self::new(roots, allow_mutations)?;
        service.preferences_path = preferences_path;
        service.face_index_path = face_index_path;
        Ok(service)
    }

    fn source(&self, source_id: &str) -> Result<Source, String> {
        self.sources
            .iter()
            .find(|source| source.id == source_id)
            .cloned()
            .ok_or_else(|| "Unknown source ID.".to_string())
    }

    fn require_mutations(&self) -> Result<(), String> {
        if self.allow_mutations {
            Ok(())
        } else {
            Err("Mutations are disabled. Restart with --allow-mutations to enable them.".into())
        }
    }

    pub(crate) fn mutations_enabled(&self) -> bool {
        self.allow_mutations
    }

    pub(crate) fn validate_unlock(&self, source_id: &str) -> Result<(), String> {
        self.require_mutations()?;
        let source = self.source(source_id)?;
        if source.kind == SourceKind::Vault {
            Ok(())
        } else {
            Err("The selected source is not a vault.".into())
        }
    }

    fn preferences(&self) -> Result<InspectorPreferences, String> {
        InspectorPreferences::try_load_from(&self.preferences_path)
    }

    fn with_vault<R>(
        &self,
        source_id: &str,
        operation: impl FnOnce(&mut Library, &LibraryReader) -> Result<R, String>,
    ) -> Result<R, String> {
        let source = self.source(source_id)?;
        if source.kind != SourceKind::Vault {
            return Err("The selected source is not a vault.".into());
        }
        let mut vaults = self
            .vaults
            .lock()
            .map_err(|_| "The vault session lock is unavailable.".to_string())?;
        let library = vaults.get_mut(&source.id).ok_or_else(|| {
            "The vault is locked. Unlock it with user confirmation first.".to_string()
        })?;
        let reader = library.reader().map_err(|error| error.to_string())?;
        operation(library, &reader)
    }

    pub(crate) fn list_sources(&self) -> Result<Value, String> {
        let vaults = self
            .vaults
            .lock()
            .map_err(|_| "The vault session lock is unavailable.".to_string())?;
        let sources: Vec<Value> = self
            .sources
            .iter()
            .map(|source| {
                let status = match source.kind {
                    SourceKind::Folder => "ready",
                    SourceKind::Vault if vaults.contains_key(&source.id) => "unlocked",
                    SourceKind::Vault => "locked",
                };
                json!({
                    "id": source.id,
                    "name": source.name,
                    "kind": source.kind.as_str(),
                    "status": status,
                })
            })
            .collect();
        Ok(json!({
            "sources": sources,
            "mutations_enabled": self.allow_mutations,
            "hidden_items_included": false,
        }))
    }

    pub(crate) fn unlock_vault(&self, source_id: &str, password: &str) -> Result<Value, String> {
        self.require_mutations()?;
        let source = self.source(source_id)?;
        if source.kind != SourceKind::Vault {
            return Err("The selected source is not a vault.".into());
        }
        let mut vaults = self
            .vaults
            .lock()
            .map_err(|_| "The vault session lock is unavailable.".to_string())?;
        if !vaults.contains_key(&source.id) {
            let library =
                Library::unlock(&source.root, password).map_err(|error| error.to_string())?;
            vaults.insert(source.id.clone(), library);
        }
        Ok(json!({"source_id": source.id, "status": "unlocked"}))
    }

    pub(crate) fn lock_vault(&self, source_id: &str) -> Result<Value, String> {
        let source = self.source(source_id)?;
        if source.kind != SourceKind::Vault {
            return Err("The selected source is not a vault.".into());
        }
        self.vaults
            .lock()
            .map_err(|_| "The vault session lock is unavailable.".to_string())?
            .remove(&source.id);
        Ok(json!({"source_id": source.id, "status": "locked"}))
    }

    pub(crate) fn search_assets(
        &self,
        source_id: &str,
        query: Option<String>,
        favorites_only: bool,
        limit: usize,
    ) -> Result<Value, String> {
        if !(1..=MAX_SEARCH_LIMIT).contains(&limit) {
            return Err(format!("Limit must be between 1 and {MAX_SEARCH_LIMIT}."));
        }
        let source = self.source(source_id)?;
        let query = query.unwrap_or_default().trim().to_lowercase();
        let mut items = match source.kind {
            SourceKind::Folder => {
                let preferences = self.preferences()?;
                let scan = self.folder_files(&source, &preferences)?;
                scan.files
                    .iter()
                    .map(|file| folder_asset_json(&source, file, &scan.preferences))
                    .collect::<Vec<_>>()
            }
            SourceKind::Vault => self.with_vault(&source.id, |library, _| {
                Ok(library
                    .entries()
                    .iter()
                    .filter(|entry| !is_hidden_entry(entry))
                    .map(|entry| vault_asset_json(entry, &source.id))
                    .collect::<Vec<_>>())
            })?,
        };
        items.retain(|item| {
            (!favorites_only || item["favorite"].as_bool() == Some(true))
                && matches_query(item, &query)
        });
        items.sort_by(|left, right| {
            left["name"]
                .as_str()
                .unwrap_or_default()
                .cmp(right["name"].as_str().unwrap_or_default())
                .then_with(|| left["id"].as_str().cmp(&right["id"].as_str()))
        });
        let total = items.len();
        items.truncate(limit);
        Ok(json!({
            "source_id": source.id,
            "items": items,
            "count": items.len(),
            "total": total,
            "truncated": total > items.len(),
        }))
    }

    pub(crate) fn get_asset_metadata(
        &self,
        source_id: &str,
        asset_id: &str,
    ) -> Result<Value, String> {
        let source = self.source(source_id)?;
        let (asset, bytes, size) = match source.kind {
            SourceKind::Folder => {
                let preferences = self.preferences()?;
                let (file, preferences) =
                    self.find_folder_asset(&source, asset_id, &preferences)?;
                let asset = folder_asset_json(&source, &file, &preferences);
                let bytes = (file.size <= MAX_METADATA_BYTES)
                    .then(|| fs::read(&file.path).map_err(|error| error.to_string()))
                    .transpose()?;
                (asset, bytes, file.size)
            }
            SourceKind::Vault => self.with_vault(&source.id, |library, reader| {
                let entry = visible_vault_asset(library, asset_id)?;
                let bytes = if entry.blob_len <= MAX_METADATA_BYTES {
                    Some(reader.bytes(&entry.id).map_err(|error| error.to_string())?)
                } else {
                    None
                };
                let size = entry.blob_len;
                Ok((vault_asset_json(&entry, &source.id), bytes, size))
            })?,
        };
        let kind = asset["kind"].as_str().unwrap_or("file");
        let metadata = if kind != "image" {
            json!({"status": "unsupported"})
        } else if size > MAX_METADATA_BYTES {
            json!({"status": "too_large", "limit_bytes": MAX_METADATA_BYTES})
        } else {
            metadata_json(&bytes.unwrap_or_default())
        };
        Ok(json!({"asset": asset, "metadata": metadata}))
    }

    pub(crate) fn list_people(&self, source_id: &str) -> Result<Value, String> {
        let source = self.source(source_id)?;
        let mut people = match source.kind {
            SourceKind::Folder => {
                let preferences = self.preferences()?;
                let scan = self.folder_files(&source, &preferences)?;
                if !self.face_index_path.is_file() {
                    Vec::new()
                } else {
                    let index = FaceIndex::open_read_only(&self.face_index_path)?;
                    let paths = face_index_paths(&scan, &index)?;
                    index
                        .summaries(Some(&paths))?
                        .into_iter()
                        .map(|person| {
                            json!({
                                "id": person.id.to_string(),
                                "name": person.name.unwrap_or_else(|| "Unnamed person".into()),
                                "face_count": person.face_count,
                                "photo_count": person.photo_count,
                            })
                        })
                        .collect::<Vec<_>>()
                }
            }
            SourceKind::Vault => self.with_vault(&source.id, |library, reader| {
                let index = VaultFaceIndex::load(library, reader)?;
                let visible: HashSet<ItemId> = library
                    .entries()
                    .iter()
                    .filter(|entry| !is_hidden_entry(entry))
                    .map(|entry| entry.id)
                    .collect();
                let mut people = Vec::new();
                for person in index.summaries() {
                    let mut face_count = 0;
                    let mut photo_count = 0;
                    for item in index.item_ids_for_person(person.id) {
                        if !visible.contains(&item) {
                            continue;
                        }
                        photo_count += 1;
                        face_count += index
                            .records_for_item(&item)
                            .iter()
                            .filter(|record| record.person_id == person.id)
                            .count();
                    }
                    if photo_count > 0 {
                        people.push(json!({
                            "id": person.id.to_string(),
                            "name": person.name.unwrap_or_else(|| "Unnamed person".into()),
                            "face_count": face_count,
                            "photo_count": photo_count,
                        }));
                    }
                }
                Ok(people)
            })?,
        };
        people.sort_by(|left, right| {
            left["name"]
                .as_str()
                .cmp(&right["name"].as_str())
                .then_with(|| left["id"].as_str().cmp(&right["id"].as_str()))
        });
        Ok(json!({"source_id": source.id, "people": people}))
    }

    pub(crate) fn set_favorite(
        &self,
        source_id: &str,
        asset_id: &str,
        favorite: bool,
    ) -> Result<Value, String> {
        self.require_mutations()?;
        let source = self.source(source_id)?;
        match source.kind {
            SourceKind::Folder => {
                let preferences = self.preferences()?;
                let (file, mut preferences) =
                    self.find_folder_asset(&source, asset_id, &preferences)?;
                let key = path_key(&file.path);
                if favorite {
                    preferences.favorite_paths.insert(key);
                } else {
                    preferences.favorite_paths.remove(&key);
                }
                preferences
                    .try_save_to(&self.preferences_path)
                    .map_err(|error| error.to_string())?;
            }
            SourceKind::Vault => self.with_vault(&source.id, |library, _| {
                let entry = visible_vault_asset(library, asset_id)?;
                library
                    .set_star(&entry.id, favorite)
                    .map_err(|error| error.to_string())?;
                Ok(())
            })?,
        }
        Ok(json!({
            "source_id": source.id,
            "asset_id": asset_id,
            "favorite": favorite,
        }))
    }

    pub(crate) fn set_keywords(
        &self,
        source_id: &str,
        asset_id: &str,
        keywords: &[String],
    ) -> Result<Value, String> {
        self.require_mutations()?;
        let keywords = validate_keywords(keywords)?;
        let source = self.source(source_id)?;
        match source.kind {
            SourceKind::Folder => {
                let preferences = self.preferences()?;
                let (file, _) = self.find_folder_asset(&source, asset_id, &preferences)?;
                let mut text = load_folder(&file.path)?;
                text.keywords = keywords.clone();
                save_folder(&file.path, &text)?;
            }
            SourceKind::Vault => self.with_vault(&source.id, |library, _| {
                let entry = visible_vault_asset(library, asset_id)?;
                let current: BTreeSet<String> = entry.concepts.iter().cloned().collect();
                let current_text = ImageText::from_concepts(&current)?;
                let mut desired = current_text.concepts()?;
                for keyword in &current_text.keywords {
                    if !is_internal_concept(keyword) {
                        desired.remove(keyword);
                    }
                }
                desired.extend(keywords.iter().cloned());
                let changes = concept_changes(&current, &desired);
                library
                    .set_concepts(&entry.id, &changes)
                    .map_err(|error| error.to_string())?;
                Ok(())
            })?,
        }
        Ok(json!({
            "source_id": source.id,
            "asset_id": asset_id,
            "keywords": keywords,
        }))
    }

    fn folder_files(
        &self,
        source: &Source,
        preferences: &InspectorPreferences,
    ) -> Result<FolderScan, String> {
        let mut files = Vec::new();
        let mut legacy_path_keys: HashMap<String, BTreeSet<String>> = HashMap::new();
        for entry in fs::read_dir(&source.root)
            .map_err(|error| format!("Could not read source directory: {error}"))?
        {
            let entry = entry.map_err(|error| error.to_string())?;
            let file_type = entry.file_type().map_err(|error| error.to_string())?;
            let file_name = entry.file_name();
            // Do not follow symlinks outside the explicitly allowlisted root.
            if !file_type.is_file() || display_os_str(&file_name).starts_with('.') {
                continue;
            }
            let path = entry.path();
            if !is_supported_media(&path) {
                continue;
            }
            let path = fs::canonicalize(&path).map_err(|error| error.to_string())?;
            if !path.starts_with(&source.root) {
                continue;
            }
            let current_key = path_key(&path);
            let legacy_key = legacy_path_key(&path);
            if current_key != legacy_key {
                legacy_path_keys
                    .entry(legacy_key)
                    .or_default()
                    .insert(current_key);
            }
            let metadata = fs::metadata(&path).map_err(|error| error.to_string())?;
            files.push(MediaFile {
                size: metadata.len(),
                mtime: metadata.modified().unwrap_or(std::time::UNIX_EPOCH),
                path,
            });
        }
        files.sort_by(|left, right| left.path.cmp(&right.path));

        let mut migrated = preferences.clone();
        for (legacy_key, current_keys) in &legacy_path_keys {
            let hidden = migrated.hidden_paths.contains(legacy_key);
            let favorite = migrated.favorite_paths.contains(legacy_key);
            if !hidden && !favorite {
                continue;
            }
            if current_keys.len() != 1 {
                return Err(
                    "Ambiguous legacy path preferences require manual review before this source can be used."
                        .into(),
                );
            }
            let current_key = current_keys.iter().next().expect("one current key");
            if hidden {
                migrated.hidden_paths.remove(legacy_key);
                migrated.hidden_paths.insert(current_key.clone());
            }
            if favorite {
                migrated.favorite_paths.remove(legacy_key);
                migrated.favorite_paths.insert(current_key.clone());
            }
        }
        files.retain(|file| !migrated.hidden_paths.contains(&path_key(&file.path)));
        Ok(FolderScan {
            files,
            preferences: migrated,
            legacy_path_keys,
        })
    }

    fn find_folder_asset(
        &self,
        source: &Source,
        asset_id: &str,
        preferences: &InspectorPreferences,
    ) -> Result<(MediaFile, InspectorPreferences), String> {
        let FolderScan {
            files, preferences, ..
        } = self.folder_files(source, preferences)?;
        let file = files
            .into_iter()
            .find(|file| folder_asset_id(&file.path) == asset_id)
            .ok_or_else(|| "Asset was not found in this source.".to_string())?;
        Ok((file, preferences))
    }
}

fn face_index_paths(scan: &FolderScan, index: &FaceIndex) -> Result<HashSet<String>, String> {
    let visible_keys: HashSet<String> =
        scan.files.iter().map(|file| path_key(&file.path)).collect();
    let mut paths = visible_keys.clone();
    for (legacy_key, current_keys) in &scan.legacy_path_keys {
        if !current_keys.iter().any(|key| visible_keys.contains(key)) {
            continue;
        }
        let legacy_exists = index.has_path(legacy_key)?;
        if current_keys.len() > 1 {
            if legacy_exists {
                return Err("Ambiguous legacy face-index path keys require manual review.".into());
            }
            continue;
        }
        let current_key = current_keys.iter().next().expect("one current key");
        match (legacy_exists, index.has_path(current_key)?) {
            (true, true) => {
                return Err(
                    "Conflicting legacy and current face-index path keys require manual review."
                        .into(),
                );
            }
            (true, false) => {
                paths.insert(legacy_key.clone());
            }
            (false, _) => {}
        }
    }
    Ok(paths)
}

fn source_id(kind: SourceKind, root: &Path) -> String {
    let digest = blake3::hash(path_key(root).as_bytes()).to_hex();
    format!("{}-{}", kind.as_str(), &digest[..32])
}

fn folder_asset_id(path: &Path) -> String {
    let digest = blake3::hash(path_key(path).as_bytes()).to_hex();
    digest[..32].to_string()
}

fn vault_asset_id(id: &ItemId) -> String {
    id.iter().map(|byte| format!("{byte:02x}")).collect()
}

fn parse_vault_asset_id(value: &str) -> Result<ItemId, String> {
    if value.len() != 32 || !value.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return Err("Invalid vault asset ID.".into());
    }
    let mut id = [0u8; 16];
    for (index, slot) in id.iter_mut().enumerate() {
        *slot = u8::from_str_radix(&value[index * 2..index * 2 + 2], 16)
            .map_err(|_| "Invalid vault asset ID.".to_string())?;
    }
    Ok(id)
}

fn is_internal_concept(concept: &str) -> bool {
    concept.starts_with(INTERNAL_PREFIX)
}

fn is_hidden_entry(entry: &Entry) -> bool {
    entry
        .concepts
        .iter()
        .any(|concept| concept == HIDDEN_CONCEPT)
}

fn visible_vault_asset(library: &Library, asset_id: &str) -> Result<Entry, String> {
    let id = parse_vault_asset_id(asset_id)?;
    library
        .find(&id)
        .filter(|entry| !is_hidden_entry(entry))
        .cloned()
        .ok_or_else(|| "Asset was not found in this source.".to_string())
}

fn asset_kind(path: &Path) -> &'static str {
    if is_supported_3d(path) {
        "3d"
    } else if is_supported_image(path) {
        "image"
    } else {
        "file"
    }
}

fn folder_asset_json(
    source: &Source,
    file: &MediaFile,
    preferences: &InspectorPreferences,
) -> Value {
    let (text, text_error) = match load_folder(&file.path) {
        Ok(text) => (text, None),
        Err(error) => (ImageText::default(), Some(error)),
    };
    let relative_path = file.path.strip_prefix(&source.root).unwrap_or(&file.path);
    let relative = display_os_str(relative_path.as_os_str());
    let name = file
        .path
        .file_name()
        .map(display_os_str)
        .unwrap_or_else(|| "?".to_string());
    json!({
        "id": folder_asset_id(&file.path),
        "source_id": source.id,
        "name": name,
        "relative_path": relative,
        "kind": asset_kind(&file.path),
        "size": file.size,
        "favorite": preferences.favorite_paths.contains(&path_key(&file.path)),
        "caption": text.caption,
        "keywords": text.keywords,
        "text_error": text_error,
    })
}

fn vault_asset_json(entry: &Entry, source_id: &str) -> Value {
    let concepts: BTreeSet<String> = entry.concepts.iter().cloned().collect();
    let (text, text_error) = match ImageText::from_concepts(&concepts) {
        Ok(text) => (text, None),
        Err(error) => (ImageText::default(), Some(error)),
    };
    let keywords: BTreeSet<String> = text
        .keywords
        .into_iter()
        .filter(|keyword| !is_internal_concept(keyword))
        .collect();
    json!({
        "id": vault_asset_id(&entry.id),
        "source_id": source_id,
        "name": entry.name,
        "relative_path": entry.name,
        "kind": asset_kind(Path::new(&entry.name)),
        "size": entry.blob_len,
        "favorite": entry.starred,
        "caption": text.caption,
        "keywords": keywords,
        "text_error": text_error,
    })
}

fn matches_query(item: &Value, query: &str) -> bool {
    if query.is_empty() {
        return true;
    }
    let haystack = format!(
        "{} {} {} {}",
        item["name"].as_str().unwrap_or_default(),
        item["relative_path"].as_str().unwrap_or_default(),
        item["caption"].as_str().unwrap_or_default(),
        item["keywords"]
            .as_array()
            .map(|keywords| {
                keywords
                    .iter()
                    .filter_map(Value::as_str)
                    .collect::<Vec<_>>()
                    .join(" ")
            })
            .unwrap_or_default(),
    )
    .to_lowercase();
    haystack.contains(query)
}

fn metadata_json(bytes: &[u8]) -> Value {
    match read_metadata_lines(bytes) {
        Ok(lines) => {
            let metadata = metadata_from_lines(&lines);
            metadata_value(
                &metadata,
                if metadata.capture_time.is_some() {
                    "ok"
                } else {
                    "missing"
                },
                None,
            )
        }
        Err(error) if is_absent_exif_error(&error) => {
            metadata_value(&LibraryMetadata::default(), "missing", None)
        }
        Err(error) => metadata_value(&LibraryMetadata::default(), "unreadable", Some(error)),
    }
}

fn metadata_value(metadata: &LibraryMetadata, status: &str, error: Option<String>) -> Value {
    json!({
        "status": status,
        "capture_time": metadata.capture_time.map(|value| value.format("%Y-%m-%dT%H:%M:%S%.f").to_string()),
        "camera": metadata.camera,
        "aperture": metadata.aperture,
        "iso": metadata.iso,
        "focal_length": metadata.focal_length,
        "error": error,
    })
}

fn validate_keywords(keywords: &[String]) -> Result<BTreeSet<String>, String> {
    let keywords: BTreeSet<String> = keywords
        .iter()
        .map(|keyword| keyword.trim().to_string())
        .collect();
    if keywords.len() > 32 {
        return Err("Use at most 32 keywords.".into());
    }
    for keyword in &keywords {
        if keyword.is_empty() {
            return Err("Keywords cannot be empty.".into());
        }
        if keyword.len() > 64 {
            return Err("Each keyword is limited to 64 UTF-8 bytes.".into());
        }
        if keyword.starts_with(CAPTION_PREFIX) || is_internal_concept(keyword) {
            return Err("Keywords cannot use reserved PrismVault prefixes.".into());
        }
    }
    Ok(keywords)
}

#[cfg(test)]
mod tests;
