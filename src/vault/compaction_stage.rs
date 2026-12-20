//! Private same-volume compaction staging. A writer lease protects an open
//! file, not the directory entry that used to point to it.
use super::LibraryError;
use crate::fsutil::{DirGuard, FileId, file_id_of_file, file_id_of_path};
use std::{
    fs::{self, File},
    io,
    path::{Path, PathBuf},
};

fn changed() -> io::Error {
    io::Error::other("Vault or staging path changed. Check the vault folder before reopening.")
}

pub(super) fn check_file(path: &Path, file: &File) -> io::Result<()> {
    if !path.symlink_metadata()?.is_file() || file_id_of_path(path)? != file_id_of_file(file)? {
        return Err(changed());
    }
    Ok(())
}

pub(super) struct Stage<'a> {
    target: &'a Path,
    parent: &'a Path,
    parent_guard: DirGuard,
    dir: PathBuf,
    guard: DirGuard,
    scratch: PathBuf,
    cleanup: Option<FileId>,
}

impl<'a> Stage<'a> {
    pub fn new(target: &'a Path) -> Result<(Self, File), LibraryError> {
        let parent = target
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or(Path::new("."));
        let parent_guard = DirGuard::open(parent)?;
        // Never allow recursive TempDir cleanup: the directory can hold a
        // displaced file, or its name may have been reused by another process.
        let dir = tempfile::Builder::new()
            .prefix(".assetvault-compact-")
            .tempdir_in(parent)?
            .keep();
        let guard = DirGuard::open(&dir)?;
        let scratch = dir.join("replacement");
        let mut stage = Self {
            target,
            parent,
            parent_guard,
            dir,
            guard,
            scratch,
            cleanup: None,
        };
        let file = super::open_writer(&stage.scratch, true)?;
        stage.cleanup = Some(file_id_of_file(&file)?);
        Ok((stage, file))
    }

    fn matches(&self) -> bool {
        self.parent_guard.matches(self.parent) && self.guard.matches(&self.dir)
    }

    pub fn install(mut self, original: &File, replacement: &File) -> io::Result<()> {
        if !self.matches() {
            return Err(changed());
        }
        check_file(&self.scratch, replacement)?;
        check_file(self.target, original)?;
        self.publish(original, replacement)
    }

    #[cfg(unix)]
    fn publish(&mut self, original: &File, replacement: &File) -> io::Result<()> {
        use rustix::fs::{RenameFlags, renameat_with};
        let name = self.target.file_name().ok_or_else(changed)?;
        let exchange = || -> io::Result<()> {
            renameat_with(
                self.parent_guard.handle(),
                name,
                self.guard.handle(),
                "replacement",
                RenameFlags::EXCHANGE,
            )?;
            Ok(())
        };
        exchange()?;
        self.cleanup = None;
        // Even a last-instant substitution is displaced, never overwritten.
        if !self.matches() {
            return Err(changed());
        }
        let installed = check_file(self.target, replacement).is_ok();
        let displaced = check_file(&self.scratch, original).is_ok();
        if !installed || !displaced {
            // Reverse a one-sided substitution. If neither identity is
            // recognised, leave both entries untouched for manual recovery.
            if installed || displaced {
                exchange()?;
                self.cleanup = Some(file_id_of_file(replacement)?);
            }
            return Err(changed());
        }
        self.cleanup = Some(file_id_of_file(original)?);
        Ok(())
    }

    #[cfg(windows)]
    fn publish(&mut self, original: &File, replacement: &File) -> io::Result<()> {
        use crate::fsutil::rename_noreplace;
        // Windows has no exchange. Keep the original under a distinct name
        // until publication succeeds. Never overwrite a new arrival on rollback.
        let previous = self.dir.join("previous.pvlib");
        rename_noreplace(self.target, &previous)?;
        let result = (|| {
            if !self.matches() {
                return Err(changed());
            }
            check_file(&previous, original)?;
            check_file(&self.scratch, replacement)?;
            rename_noreplace(&self.scratch, self.target)
        })();
        if let Err(error) = result {
            if !self.matches() || rename_noreplace(&previous, self.target).is_err() {
                return Err(io::Error::other(
                    "Compaction interrupted. Check previous.pvlib in the .assetvault-compact- folder before reopening.",
                ));
            }
            return Err(error);
        }
        self.cleanup = None;
        check_file(self.target, replacement)?;
        if self.matches() && check_file(&previous, original).is_ok() {
            let _ = fs::remove_file(previous);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests;

impl Drop for Stage<'_> {
    fn drop(&mut self) {
        if !self.matches() {
            return;
        }
        if let Some(id) = self.cleanup
            && file_id_of_path(&self.scratch).ok() == Some(id)
        {
            let _ = fs::remove_file(&self.scratch);
        }
        let _ = fs::remove_dir(&self.dir);
    }
}
