//! Exchange complete bundles on a single filesystem. Never fall back to removing
//! the running installation. The path used for staging becomes the backup.
use rustix::fs::{CWD, RenameFlags, renameat_with};
use std::path::Path;

fn exchange(target: &Path, staged: &Path) -> std::io::Result<()> {
    renameat_with(CWD, target, CWD, staged, RenameFlags::EXCHANGE).map_err(Into::into)
}

pub(super) fn install(
    target: &Path,
    staged: &Path,
    launch_helper: impl FnOnce() -> Result<(), String>,
) -> Result<(), String> {
    exchange(target, staged).map_err(|error| format!("Cannot exchange app bundles: {error}"))?;
    if let Err(error) = launch_helper() {
        exchange(target, staged).map_err(|rollback| {
            format!(
                "{error}. Cannot roll back: {rollback}. Previous app: {}",
                staged.display()
            )
        })?;
        return Err(error);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn missing_replacement_and_failed_helper_leave_original_intact() {
        let dir = tempfile::tempdir().unwrap();
        let old = dir.path().join("Installed.app");
        let new = dir.path().join("Replacement.app");
        fs::create_dir(&old).unwrap();
        fs::write(old.join("old"), b"one").unwrap();
        assert!(install(&old, &new, || panic!()).is_err());
        fs::create_dir(&new).unwrap();
        fs::write(new.join("new"), b"two").unwrap();
        assert!(
            install(&old, &new, || {
                assert!(old.join("new").is_file());
                Err("helper unavailable".into())
            })
            .is_err()
        );
        assert_eq!(fs::read(old.join("old")).unwrap(), b"one");
        install(&old, &new, || Ok(())).unwrap();
        assert_eq!(fs::read(old.join("new")).unwrap(), b"two");
        assert_eq!(fs::read(new.join("old")).unwrap(), b"one");
    }
}
