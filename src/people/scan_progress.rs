//! Vault scan accounting follows successful writes, not the size of the input chunk.
use super::{ItemId, MlState, VaultFaceIndex, VaultScanReport};
use crate::faces::vault::VaultFaceRecord;

#[derive(Default)]
pub(super) struct Progress {
    pub saved: usize,
    pub faces: usize,
    pub new_faces: usize,
    pub known_faces: usize,
    pub skipped: usize,
    pub error: Option<String>,
}

impl Progress {
    pub fn commit_chunk(
        &mut self,
        index: &mut VaultFaceIndex,
        report: VaultScanReport,
        mut persist: impl FnMut(ItemId, &[VaultFaceRecord]) -> Result<(), String>,
    ) {
        self.skipped += report.errors;
        for item in report.items {
            match index
                .commit_scan_report(item.id, &item.faces, |records| persist(item.id, records))
            {
                Ok(assignment) => {
                    self.saved += 1;
                    self.faces += assignment.faces;
                    self.new_faces += assignment.new_faces;
                    self.known_faces += assignment.known_faces;
                }
                Err(error) => {
                    self.error = Some(error);
                    break;
                }
            }
        }
    }

    pub fn state(&self) -> MlState {
        if self.error.is_none() && self.skipped == 0 {
            MlState::Completed
        } else if self.saved > 0 {
            MlState::Partial
        } else {
            MlState::Failed
        }
    }

    pub fn summary(&self, total: usize) -> String {
        let mut text = format!(
            "{}/{total} saved · {} faces ({} new, {} known)",
            self.saved, self.faces, self.new_faces, self.known_faces
        );
        if self.skipped > 0 {
            text.push_str(&format!(" · {} could not be analysed", self.skipped));
        }
        if self.error.is_some() {
            text.push_str(" · Scan stopped");
        }
        if self.state() != MlState::Completed {
            text.push_str(" · Scan again to retry");
        }
        text
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::faces::vault::VaultScannedItem;

    fn report(ids: &[u8], errors: usize) -> VaultScanReport {
        VaultScanReport {
            items: ids
                .iter()
                .map(|&id| VaultScannedItem {
                    id: [id; 16],
                    faces: vec![],
                })
                .collect(),
            errors,
        }
    }

    #[test]
    fn failed_empty_bundle_stops_the_chunk_and_leaves_the_tail_retryable() {
        let mut index = VaultFaceIndex::default();
        let mut progress = Progress::default();
        progress.commit_chunk(&mut index, report(&[1, 2, 3], 0), |id, records| {
            assert!(records.is_empty());
            match id[0] {
                1 => Ok(()),
                2 => Err("write failed".into()),
                _ => panic!("continued after failure"),
            }
        });
        assert_eq!(progress.state(), MlState::Partial);
        assert_eq!(progress.saved, 1);
        assert_eq!(progress.faces, 0);
        assert_eq!(index.scanned, [[1; 16]].into());
        let mut retry = Progress::default();
        retry.commit_chunk(&mut index, report(&[2, 3], 0), |_, _| Ok(()));
        assert_eq!(retry.state(), MlState::Completed);
        assert_eq!(index.scanned.len(), 3);
    }

    #[test]
    fn decode_failures_accumulate_without_marking_photos_scanned() {
        let mut index = VaultFaceIndex::default();
        let mut progress = Progress::default();
        progress.commit_chunk(&mut index, report(&[], 2), |_, _| panic!());
        assert_eq!(progress.state(), MlState::Failed);
        progress.commit_chunk(&mut index, report(&[3], 1), |_, _| Ok(()));
        assert_eq!(progress.state(), MlState::Partial);
        assert_eq!(progress.skipped, 3);
        assert_eq!(progress.saved, 1);
        assert_eq!(index.scanned.len(), 1);
        assert!(progress.summary(4).contains("1/4 saved"));
    }
}
