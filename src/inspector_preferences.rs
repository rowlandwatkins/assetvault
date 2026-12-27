//! Inspector preferences and folder-only hidden paths. Vault favourites and
//! hidden markers use encrypted vault records instead of this plaintext file.

use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeSet,
    fs,
    io::Write as _,
    path::Path,
};

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(default)]
pub(crate) struct InspectorPreferences {
    pub(crate) collapsed_sections: BTreeSet<String>,
    pub(crate) favorite_paths: BTreeSet<String>,
    pub(crate) hidden_paths: BTreeSet<String>,
}

impl Default for InspectorPreferences {
    fn default() -> Self {
        Self {
            collapsed_sections: BTreeSet::from(["Other".into(), "Storage".into()]),
            favorite_paths: BTreeSet::new(),
            hidden_paths: BTreeSet::new(),
        }
    }
}

impl InspectorPreferences {
    pub(crate) fn load() -> Self {
        let Some(dir) = dirs::config_dir() else {
            return Self::default();
        };
        Self::load_from(&dir.join("assetvault/inspector.json"))
    }

    pub(crate) fn load_from(path: &Path) -> Self {
        Self::try_load_from(path).unwrap_or_default()
    }

    pub(crate) fn try_load_from(path: &Path) -> Result<Self, String> {
        match fs::read(path) {
            Ok(data) => serde_json::from_slice(&data)
                .map_err(|error| format!("Could not decode inspector preferences: {error}")),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(Self::default()),
            Err(error) => Err(format!("Could not read inspector preferences: {error}")),
        }
    }

    #[cfg(test)]
    fn decode(data: &[u8]) -> Self {
        serde_json::from_slice(data).unwrap_or_default()
    }

    pub(crate) fn save(&self) {
        if let Err(error) = self.try_save() {
            eprintln!("Cannot save inspector preferences: {error}");
        }
    }

    pub(crate) fn try_save(&self) -> Result<(), String> {
        let Some(dir) = dirs::config_dir() else {
            return Err("Could not determine the AssetVault configuration directory.".into());
        };
        self.try_save_to(&dir.join("assetvault/inspector.json"))
    }

    pub(crate) fn try_save_to(&self, path: &Path) -> Result<(), String> {
        let parent = path
            .parent()
            .ok_or_else(|| "Inspector preferences have no parent directory.".to_string())?;
        fs::create_dir_all(parent)
            .map_err(|error| format!("Could not create preferences directory: {error}"))?;
        let data = serde_json::to_vec_pretty(self).map_err(|error| error.to_string())?;
        let mut tmp = tempfile::NamedTempFile::new_in(parent)
            .map_err(|error| format!("Could not create preferences temporary file: {error}"))?;
        tmp.write_all(&data)
            .map_err(|error| format!("Could not write preferences: {error}"))?;
        tmp.persist(path)
            .map_err(|error| format!("Could not publish preferences: {}", error.error))?;
        Ok(())
    }
}

pub(crate) fn path_key(path: &Path) -> String {
    crate::fsutil::path_key(path)
}

/// Match current raw-identity keys and legacy lossy keys. Legacy ambiguous
/// entries can over-match in the GUI, but cannot make a previously hidden file
/// visible merely because the identity encoding changed.
pub(crate) fn path_set_contains(set: &BTreeSet<String>, path: &Path) -> bool {
    let current = crate::fsutil::path_key(path);
    if set.contains(&current) {
        return true;
    }
    let legacy = crate::fsutil::legacy_path_key(path);
    current != legacy && set.contains(&legacy)
}

/// Remove both current and legacy aliases when a user explicitly changes a
/// preference. New writes always use the collision-free current key.
pub(crate) fn path_set_remove(set: &mut BTreeSet<String>, path: &Path) {
    let current = crate::fsutil::path_key(path);
    set.remove(&current);
    let legacy = crate::fsutil::legacy_path_key(path);
    if current != legacy {
        set.remove(&legacy);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn advanced_sections_start_collapsed_and_preferences_round_trip() {
        let defaults = InspectorPreferences::default();
        assert!(defaults.collapsed_sections.contains("Storage"));
        assert!(defaults.collapsed_sections.contains("Other"));
        assert!(defaults.favorite_paths.is_empty());
        assert!(defaults.hidden_paths.is_empty());
        assert_eq!(InspectorPreferences::decode(b"not json"), defaults);
        assert_eq!(InspectorPreferences::decode(b"{}"), defaults);

        let mut saved = defaults;
        saved.collapsed_sections.remove("Storage");
        saved.favorite_paths.insert("/photos/a.jpg".into());
        saved.hidden_paths.insert("/photos/hidden.jpg".into());
        let encoded = serde_json::to_vec(&saved).unwrap();
        assert_eq!(InspectorPreferences::decode(&encoded), saved);
        let text = String::from_utf8(encoded).unwrap();
        assert!(text.find("favorite_paths").unwrap() < text.find("a.jpg").unwrap());
    }

    #[cfg(unix)]
    #[test]
    fn legacy_aliases_are_safe_and_current_keys_are_distinct() {
        use std::ffi::OsString;
        use std::os::unix::ffi::OsStringExt;
        use std::path::PathBuf;

        let first = PathBuf::from(OsString::from_vec(b"nonutf8-\xff.jpg".to_vec()));
        let second = PathBuf::from(OsString::from_vec(b"nonutf8-\xfe.jpg".to_vec()));
        let legacy = crate::fsutil::legacy_path_key(&first);
        assert_eq!(legacy, crate::fsutil::legacy_path_key(&second));
        assert_ne!(path_key(&first), path_key(&second));

        let mut paths = BTreeSet::from([legacy]);
        assert!(path_set_contains(&paths, &first));
        assert!(path_set_contains(&paths, &second));
        path_set_remove(&mut paths, &first);
        assert!(paths.is_empty());

        paths.insert(path_key(&first));
        assert!(path_set_contains(&paths, &first));
        assert!(!path_set_contains(&paths, &second));
    }
}
