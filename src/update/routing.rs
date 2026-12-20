//! Installer generation, not the archive filename or the playback profile.
use std::collections::HashMap;

const MAC: &str = "macos-arm64-v2";
const WINDOWS: &str = "windows-x86_64-v2";
const LINUX: &str = "linux-x86_64-v2";

pub(super) fn select<'a, T>(
    platforms: &'a HashMap<String, T>,
    os: &str,
    arch: &str,
) -> Option<&'a T> {
    // Mixed manifests would also offer the release to unsafe legacy installers.
    if platforms.len() != 3
        || ![MAC, WINDOWS, LINUX]
            .iter()
            .all(|key| platforms.contains_key(*key))
    {
        return None;
    }
    platforms.get(match (os, arch) {
        ("macos", "aarch64") => MAC,
        ("windows", "x86_64") => WINDOWS,
        ("linux", "x86_64") => LINUX,
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_complete_v2_routes_on_supported_targets() {
        let mut routes = HashMap::from([
            ("macos-arm64-v2".to_owned(), 1),
            ("windows-x86_64-v2".to_owned(), 2),
            ("linux-x86_64-v2".to_owned(), 3),
        ]);
        assert_eq!(select(&routes, "macos", "aarch64"), Some(&1));
        assert_eq!(select(&routes, "windows", "x86_64"), Some(&2));
        assert_eq!(select(&routes, "linux", "x86_64"), Some(&3));
        assert_eq!(select(&routes, "linux", "aarch64"), None);
        assert_eq!(select(&routes, "macos", "x86_64"), None);
        assert_eq!(select(&routes, "windows", "aarch64"), None);
        routes.insert("windows-x86_64".into(), 4);
        assert_eq!(select(&routes, "linux", "x86_64"), None);
        routes.remove(WINDOWS);
        assert_eq!(select(&routes, "windows", "x86_64"), None);
        routes.remove("windows-x86_64");
        assert_eq!(select(&routes, "linux", "x86_64"), None);
    }
}
