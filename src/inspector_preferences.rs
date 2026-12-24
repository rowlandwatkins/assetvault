//! Inspector preferences and folder-only hidden paths. Vault favourites and
//! hidden markers use encrypted vault records instead of this plaintext file.

use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeSet,
    fs,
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
        fs::read(dir.join("assetvault/inspector.json"))
            .map(|data| Self::decode(&data))
            .unwrap_or_default()
    }

    fn decode(data: &[u8]) -> Self {
        serde_json::from_slice(data).unwrap_or_default()
    }

    pub(crate) fn save(&self) {
        let Some(dir) = dirs::config_dir() else {
            return;
        };
        let dir = dir.join("assetvault");
        let write = || -> std::io::Result<()> {
            fs::create_dir_all(&dir)?;
            let tmp = dir.join(format!("inspector-{}.tmp", std::process::id()));
            fs::write(&tmp, serde_json::to_vec_pretty(self)?)?;
            fs::rename(tmp, dir.join("inspector.json"))
        };
        if let Err(error) = write() {
            eprintln!("Cannot save inspector preferences: {error}");
        }
    }
}

pub(crate) fn path_key(path: &Path) -> String {
    fs::canonicalize(path)
        .unwrap_or_else(|_| path.to_path_buf())
        .to_string_lossy()
        .into_owned()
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
}
