//! One reviewed version per job. Stage all content before publishing.
mod review;
mod stage;
use stage::Stage;
#[cfg(test)]
mod tests;
mod update;
use super::{Record, SelectedStill};
use crate::{
    ai_browser, ai_search,
    weights::{self, Download, Failure, Progress, Source},
};
pub(crate) use review::Review;
use std::{
    path::{Path, PathBuf},
    sync::atomic::Ordering::Relaxed,
};

struct Still {
    number: usize,
    image_id: Option<u64>,
    url: String,
    fields: ai_search::Generation,
    lookup: Option<u64>,
}
pub(crate) struct Archive {
    record: Record,
    pub root: PathBuf,
    update: bool,
    files: Vec<Source>,
    stills: Vec<Still>,
}
fn folder_name(model: u64, version: u64) -> String {
    format!("civitai-{model}-{version}")
}
impl Archive {
    pub fn label(&self) -> String {
        format!(
            "{} · {} · {}",
            if self.update { "Update" } else { "Archive" },
            self.record.title,
            self.record.version
        )
    }
    pub fn bytes(&self) -> u64 {
        self.files
            .iter()
            .fold(0u64, |n, file| n.saturating_add(file.bytes))
    }
    pub fn previews(&self) -> usize {
        self.stills.len()
    }
    pub fn summary(&self, progress: &Progress) -> String {
        let mut s = if self.update {
            match progress.archive_additions.load(Relaxed) {
                0 => "Already up to date".into(),
                1 => "Added 1 item".into(),
                n => format!("Added {n} items"),
            }
        } else {
            format!(
                "Saved {}",
                folder_name(self.record.model_id, self.record.version_id)
            )
        };
        if !self.update && !self.stills.is_empty() {
            s.push_str(&format!(
                " · {} preview{}",
                self.previews(),
                if self.previews() == 1 { "" } else { "s" }
            ));
        }
        if !self.files.is_empty() {
            s.push_str(&format!(" · {} SHA-256 verified", self.files.len()));
        }
        s
    }
    pub fn run(&self, progress: &Progress) -> Result<(), Failure> {
        self.execute(
            progress,
            |still| {
                let image = ai_browser::fetch_preview(&still.url, 1600).ok_or_else(|| {
                    Failure::error(format!("Could not download preview {}", still.number))
                })?;
                progress.check()?;
                let fields = if let Some(id) = still.lookup {
                    ai_search::fetch_generation(self.record.site, id, ai_search::Ratings::PG)
                        .map_err(|_| {
                            Failure::error(format!(
                                "Generation lookup failed for preview {}",
                                still.number
                            ))
                        })?
                } else {
                    still.fields.clone()
                };
                Ok(SelectedStill {
                    image,
                    number: still.number,
                    image_id: still.image_id,
                    fields,
                })
            },
            |job| job.run(progress),
        )
    }
    fn execute(
        &self,
        progress: &Progress,
        mut fetch: impl FnMut(&Still) -> Result<SelectedStill, Failure>,
        mut download: impl FnMut(Download) -> Result<(), Failure>,
    ) -> Result<(), Failure> {
        progress.check()?;
        let target = self
            .root
            .join(folder_name(self.record.model_id, self.record.version_id));
        let plan = update::Plan::prepare(self, &target, progress)?;
        let record_budget = if plan.metadata {
            super::METADATA_LIMIT
        } else {
            super::LIMIT.saturating_mul(plan.stills.len() as u64)
        };
        let needed = plan
            .files
            .iter()
            .fold(record_budget, |n, file| n.saturating_add(file.bytes));
        if needed > 0 {
            weights::check_space(&self.root, needed)?;
        }
        progress
            .checking_existing
            .store(!plan.checks.is_empty(), Relaxed);
        for check in &plan.checks {
            check.run(progress)?;
        }
        progress.checking_existing.store(false, Relaxed);
        progress.check()?;
        if needed == 0 {
            return plan.validate(&target);
        }
        let mut stage = Stage::new(&self.root)?;
        let mut record = self.record.clone();
        record.saved_at = chrono::Utc::now().to_rfc3339();
        if plan.metadata {
            stage.completed(record.save(stage.path()).map_err(Failure::error)?)?;
        }
        for &still in &plan.stills {
            progress.check()?;
            let selected = fetch(still)?;
            progress.check()?;
            record.attach(selected).map_err(Failure::error)?;
            stage.validate()?;
            stage.completed(record.save(stage.path()).map_err(Failure::error)?)?;
            progress.previews_done.fetch_add(1, Relaxed);
        }
        for &source in &plan.files {
            progress.check()?;
            stage.validate()?;
            download(Download {
                source: source.clone(),
                folder: stage.path().to_owned(),
            })?;
            stage.completed(stage.path().join(&source.name))?;
        }
        progress.check()?;
        let added = plan.stills.len() + plan.files.len() + usize::from(plan.metadata);
        plan.publish(stage, &target)?;
        progress.archive_additions.store(added, Relaxed);
        Ok(())
    }
}
fn publish(stage: Stage, target: &Path) -> Result<(), Failure> {
    stage.validate()?;
    for file in &stage.files {
        file.validate()?;
    }
    let entries = stage
        .path()
        .read_dir()
        .map_err(|_| Failure::error(update::CHANGED))?;
    if entries.count() != stage.files.len() {
        return Err(Failure::error(update::CHANGED));
    }
    // An ordinary rename could replace a directory created after preflight.
    crate::fsutil::rename_noreplace(stage.path(), target)
        .map_err(|_| Failure::error("Cannot publish archive without replacing existing data"))?;
    Ok(())
}
