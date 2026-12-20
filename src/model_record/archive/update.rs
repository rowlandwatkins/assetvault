//! Additive updates never replace an existing directory entry, including on a retry.
use super::{Archive, Failure, Progress, Record, Still};
use crate::{
    model_record::{Check, is_record},
    weights::{Source, parse_sha256},
};
use std::{collections::HashSet, path::Path, sync::atomic::Ordering::Relaxed};

pub(super) const CHANGED: &str = "Archive folder changed · review the destination again";
const CONFLICT: &str = "Archive does not match this model and version";

pub(super) struct Plan<'a> {
    pub files: Vec<&'a Source>,
    pub stills: Vec<&'a Still>,
    pub metadata: bool,
    pub checks: Vec<Check>,
    folder: Option<crate::fsutil::DirGuard>,
}
impl<'a> Plan<'a> {
    pub fn prepare(job: &'a Archive, target: &Path, progress: &Progress) -> Result<Self, Failure> {
        let mut plan = Self {
            files: job.files.iter().collect(),
            stills: job.stills.iter().collect(),
            metadata: job.stills.is_empty(),
            checks: vec![],
            folder: None,
        };
        if !job.update {
            match target.symlink_metadata() {
                Ok(_) => {
                    return Err(Failure::error(
                        "Archive exists · select Add missing items to update it",
                    ));
                }
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(plan),
                Err(_) => return Err(Failure::error("Cannot inspect archive destination")),
            }
        }
        let folder = crate::fsutil::DirGuard::open(target)
            .map_err(|_| Failure::error("Select the library containing the existing archive"))?;
        let mut found = false;
        let mut images = HashSet::new();
        let entries = target.read_dir().map_err(|_| Failure::error(CHANGED))?;
        for entry in entries {
            progress.check()?;
            let path = entry.map_err(|_| Failure::error(CHANGED))?.path();
            if !is_record(&path) {
                continue;
            }
            let record = Record::load(&path)
                .map_err(|_| Failure::error("Unreadable record in archive · update stopped"))?;
            if record.model_id != job.record.model_id || record.version_id != job.record.version_id
            {
                return Err(Failure::error(CONFLICT));
            }
            found = true;
            if let Some(id) = record.preview.and_then(|p| p.image_id) {
                images.insert(id);
            }
        }
        if !found {
            return Err(Failure::error(CONFLICT));
        }
        // Both schema versions already contain the complete metadata snapshot.
        plan.metadata = false;
        plan.stills
            .retain(|s| !s.image_id.is_some_and(|id| images.contains(&id)));
        progress
            .previews_done
            .store(job.stills.len() - plan.stills.len(), Relaxed);
        plan.files.clear();
        for source in &job.files {
            let path = target.join(&source.name);
            match path.symlink_metadata() {
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => plan.files.push(source),
                Ok(meta) if meta.is_file() => {
                    // Compare with the current provider listing, not the archived JSON.
                    let listed = job
                        .record
                        .files
                        .iter()
                        .find(|f| {
                            f.name == source.name
                                && f.sha256.as_deref().and_then(parse_sha256) == Some(source.sha256)
                        })
                        .ok_or_else(|| Failure::error(CONFLICT))?;
                    plan.checks
                        .push(listed.inspect(target).map_err(Failure::error)?);
                }
                _ => {
                    return Err(Failure::error(
                        "Cannot reuse this local file · expected a regular file",
                    ));
                }
            }
        }
        plan.folder = Some(folder);
        plan.validate(target)?;
        Ok(plan)
    }
    pub fn validate(&self, target: &Path) -> Result<(), Failure> {
        if let Some(folder) = &self.folder
            && !folder.matches(target)
        {
            return Err(Failure::error(CHANGED));
        }
        for check in &self.checks {
            check.check_path()?;
        }
        Ok(())
    }
    pub fn publish(self, mut stage: super::Stage, target: &Path) -> Result<(), Failure> {
        self.validate(target)?;
        let Some(folder) = &self.folder else {
            return super::publish(stage, target);
        };
        let publication =
            crate::fsutil::Publication::open(&stage.guard, stage.path(), folder, target)
                .map_err(|_| Failure::error(CHANGED))?;
        // Detect known collisions before publishing anything. NOREPLACE also
        // protects against a new conflict after this check.
        for file in &stage.files {
            file.validate()?;
            let name = file
                .path
                .file_name()
                .ok_or_else(|| Failure::error(CHANGED))?;
            if !matches!(
                target.join(name).symlink_metadata(),
                Err(e) if e.kind() == std::io::ErrorKind::NotFound
            ) {
                return Err(Failure::error(
                    "Update conflict · an item with this name already exists",
                ));
            }
        }
        stage.files.sort_by_key(|file| is_record(&file.path));
        for file in &stage.files {
            stage.validate()?;
            file.validate()?;
            if !folder.matches(target) {
                return Err(Failure::error(CHANGED));
            }
            let name = file
                .path
                .file_name()
                .ok_or_else(|| Failure::error(CHANGED))?;
            publication.move_file(name).map_err(|_| {
                Failure::error("Update interrupted · refresh Library and review existing files")
            })?;
        }
        self.validate(target)
    }
}
