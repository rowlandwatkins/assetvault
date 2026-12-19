//! Local-only checks. A record supplies a filename and reported digest, never a path.
use super::ListedFile;
use crate::weights::{Failure, Progress, parse_sha256};
use sha2::{Digest, Sha256};
use std::{
    fs::{File, Metadata},
    io::Read,
    path::{Path, PathBuf},
    sync::atomic::Ordering::Relaxed,
};

const CHANGED: &str = "File changed · reopen the record to check again";
const MISSING: &str = "Not in this folder";
const NOT_FILE: &str = "Not a regular file";
const BLOCK: usize = 256 * 1024;

pub(crate) struct Check {
    path: PathBuf,
    original: Metadata,
    original_id: crate::fsutil::FileId,
    expected: [u8; 32],
}

impl ListedFile {
    pub(super) fn local_file(&self, folder: &Path) -> Result<(PathBuf, Metadata), &'static str> {
        let name = &self.name;
        if name.is_empty()
            || name.starts_with('.')
            || name.contains(['/', '\\', ':'])
            || name.chars().any(char::is_control)
            || name.len() > 255
        {
            return Err("Unsafe filename · not checked");
        }
        let path = folder.join(name);
        let original = path.symlink_metadata().map_err(|e| {
            if e.kind() == std::io::ErrorKind::NotFound {
                MISSING
            } else {
                "Cannot check file"
            }
        })?;
        if !original.is_file() {
            return Err(NOT_FILE);
        }
        if self.bytes.is_some_and(|n| n != original.len()) {
            return Err("Size mismatch");
        }
        Ok((path, original))
    }
    pub(super) fn inspect(&self, folder: &Path) -> Result<Check, &'static str> {
        let (path, original) = self.local_file(folder)?;
        let expected = self
            .sha256
            .as_deref()
            .and_then(parse_sha256)
            .ok_or("Present · no valid SHA-256 in record")?;
        let original_id = crate::fsutil::file_id_of_path(&path)
            .map_err(|_| "Cannot check file")?;
        Ok(Check {
            path,
            original,
            original_id,
            expected,
        })
    }
}
impl Check {
    pub fn name(&self) -> &str {
        self.path
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("Local file")
    }
    pub fn bytes(&self) -> u64 {
        self.original.len()
    }
    fn unchanged(&self, now: &Metadata, now_id: crate::fsutil::FileId) -> Result<(), Failure> {
        if !crate::fsutil::same_file_state(&self.original, self.original_id, now, now_id) {
            return Err(Failure::error(CHANGED));
        }
        Ok(())
    }
    pub(super) fn check_path(&self) -> Result<(), Failure> {
        let meta = self.path.symlink_metadata().map_err(|e| {
            Failure::error(if e.kind() == std::io::ErrorKind::NotFound {
                MISSING
            } else {
                "Cannot inspect file"
            })
        })?;
        let id = crate::fsutil::file_id_of_path(&self.path)
            .map_err(|_| Failure::error("Cannot inspect file"))?;
        self.unchanged(&meta, id)
    }
    pub fn run(&self, progress: &Progress) -> Result<(), Failure> {
        progress.check()?;
        self.check_path()?;
        // Recheck the opened descriptor: a queued file might have become a link or FIFO.
        let mut file = crate::fsutil::open_nofollow_read(&self.path)
            .map_err(|_| Failure::error("Cannot open local file for reading"))?;
        let check_file = |file: &File| {
            let meta = file
                .metadata()
                .map_err(|_| Failure::error("Cannot inspect open file"))?;
            let id = crate::fsutil::file_id_of_file(file)
                .map_err(|_| Failure::error("Cannot inspect open file"))?;
            self.unchanged(&meta, id)
        };
        check_file(&file)?;
        let digest = hash(&mut file, self.bytes(), progress)?;
        check_file(&file)?;
        self.check_path()?;
        progress.check()?;
        if digest != self.expected {
            return Err(Failure::error(
                "SHA-256 mismatch · file differs from record",
            ));
        }
        Ok(())
    }
}
fn hash(mut input: impl Read, len: u64, progress: &Progress) -> Result<[u8; 32], Failure> {
    let mut hasher = Sha256::new();
    let mut buf = vec![0; BLOCK];
    let mut done = 0;
    while done < len {
        progress.check()?;
        let n = (len - done).min(BLOCK as u64) as usize;
        input
            .read_exact(&mut buf[..n])
            .map_err(|_| Failure::error("File changed or could not be read"))?;
        hasher.update(&buf[..n]);
        done += n as u64;
        progress.received.fetch_add(n as u64, Relaxed);
    }
    progress.check()?;
    Ok(hasher.finalize().into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    fn listed(bytes: &[u8]) -> ListedFile {
        ListedFile {
            name: "local.safetensors".into(),
            bytes: Some(bytes.len() as u64),
            format: None,
            sha256: Some(
                Sha256::digest(bytes)
                    .iter()
                    .map(|b| format!("{b:02X}"))
                    .collect(),
            ),
        }
    }
    #[test]
    fn verifies_multiple_blocks_and_rejects_wrong_digest_without_writes() {
        let dir = tempfile::tempdir().unwrap();
        let data = vec![7; BLOCK * 2 + 17];
        let mut f = listed(&data);
        let path = dir.path().join(&f.name);
        fs::write(&path, &data).unwrap();
        let p = Progress::default();
        assert!(f.inspect(dir.path()).unwrap().run(&p).is_ok());
        assert_eq!(p.received.load(Relaxed), data.len() as u64);
        f.sha256 = Some("00".repeat(32));
        assert!(
            matches!(f.inspect(dir.path()).unwrap().run(&Progress::default()),Err(Failure::Error(msg)) if msg.contains("mismatch"))
        );
        assert_eq!(fs::read(path).unwrap(), data);
        assert_eq!(dir.path().read_dir().unwrap().count(), 1);
    }
    #[test]
    fn stale_checks_reject_replacement_symlink_and_missing_file() {
        let dir = tempfile::tempdir().unwrap();
        let f = listed(b"abc");
        let path = dir.path().join(&f.name);
        fs::write(&path, b"abc").unwrap();
        let check = f.inspect(dir.path()).unwrap();
        let backup = dir.path().join("other");
        fs::rename(&path, &backup).unwrap();
        let p = Progress::default();
        assert!(matches!(check.run(&p),Err(Failure::Error(msg)) if msg==MISSING));
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(&backup, &path).unwrap();
            assert!(check.run(&p).is_err());
            fs::remove_file(&path).unwrap();
        }
        #[cfg(not(unix))]
        let _ = &backup;
        fs::write(&path, b"abc").unwrap();
        assert!(check.run(&p).is_err());
        assert_eq!(p.received.load(Relaxed), 0);
    }
    #[test]
    fn can_cancel_between_blocks() {
        struct Cancel<'a>(&'a Progress);
        impl Read for Cancel<'_> {
            fn read(&mut self, b: &mut [u8]) -> std::io::Result<usize> {
                self.0.cancel.store(true, Relaxed);
                Ok(b.len())
            }
        }
        let p = Progress::default();
        assert!(matches!(
            hash(Cancel(&p), 2 * BLOCK as u64, &p),
            Err(Failure::Cancelled)
        ));
        assert_eq!(p.received.load(Relaxed), BLOCK as u64);
    }
}
