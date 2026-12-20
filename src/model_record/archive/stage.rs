use super::Failure;
use crate::fsutil::{DirGuard, FileId, file_id_of_path, same_file_state};
use std::path::{Path, PathBuf};

/// Retain the directory identity from creation, not just from publication.
/// Only explicitly completed files are candidates for an additive update.
pub(super) struct Stage {
    dir: tempfile::TempDir,
    pub guard: DirGuard,
    pub files: Vec<StagedFile>,
}

pub(super) struct StagedFile {
    pub path: PathBuf,
    meta: std::fs::Metadata,
    id: FileId,
}

impl StagedFile {
    pub fn validate(&self) -> Result<(), Failure> {
        let changed = |_| Failure::error(super::update::CHANGED);
        let meta = self.path.symlink_metadata().map_err(changed)?;
        let id = file_id_of_path(&self.path).map_err(changed)?;
        if !same_file_state(&self.meta, self.id, &meta, id) {
            return Err(Failure::error(super::update::CHANGED));
        }
        Ok(())
    }
}

impl Stage {
    pub fn new(root: &Path) -> Result<Self, Failure> {
        let mut builder = tempfile::Builder::new();
        builder.prefix(".assetvault-archive-");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            builder.permissions(std::fs::Permissions::from_mode(0o700));
        }
        let mut dir = builder
            .tempdir_in(root)
            .map_err(|_| Failure::error("Cannot create archive in this folder"))?;
        // Only enable recursive cleanup when the original directory is still there.
        dir.disable_cleanup(true);
        let guard =
            DirGuard::open(dir.path()).map_err(|_| Failure::error(super::update::CHANGED))?;
        Ok(Self {
            dir,
            guard,
            files: Vec::new(),
        })
    }

    pub fn path(&self) -> &Path {
        self.dir.path()
    }

    pub fn validate(&self) -> Result<(), Failure> {
        if !self.guard.matches(self.path()) {
            return Err(Failure::error(super::update::CHANGED));
        }
        Ok(())
    }

    pub fn completed(&mut self, path: PathBuf) -> Result<(), Failure> {
        self.validate()?;
        let changed = |_| Failure::error(super::update::CHANGED);
        let meta = path.symlink_metadata().map_err(changed)?;
        if path.parent() != Some(self.path()) || !meta.is_file() || meta.len() == 0 {
            return Err(Failure::error(super::update::CHANGED));
        }
        let id = file_id_of_path(&path).map_err(changed)?;
        self.files.push(StagedFile { path, meta, id });
        Ok(())
    }
}

impl Drop for Stage {
    fn drop(&mut self) {
        if self.guard.matches(self.path()) {
            self.dir.disable_cleanup(false);
        }
    }
}
