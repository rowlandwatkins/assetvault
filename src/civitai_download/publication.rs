//! Media, sidecars and reports must not replace pre-existing files, even on retry.
use std::{
    io::{self, Write},
    path::{Path, PathBuf},
};
use tempfile::{NamedTempFile, TempPath};
use tokio::io::AsyncWriteExt;

fn stage(destination: &Path) -> io::Result<NamedTempFile> {
    let parent = destination.parent().ok_or(io::ErrorKind::InvalidInput)?;
    tempfile::Builder::new()
        .prefix(".assetvault-media-")
        .suffix(".part")
        .tempfile_in(parent)
}

pub(super) struct Transfer {
    file: tokio::fs::File,
    path: TempPath,
}

impl Transfer {
    pub fn new(destination: &Path) -> io::Result<Self> {
        let (file, path) = stage(destination)?.into_parts();
        Ok(Self {
            file: tokio::fs::File::from_std(file),
            path,
        })
    }
    pub async fn write(&mut self, bytes: &[u8]) -> io::Result<()> {
        self.file.write_all(bytes).await
    }
    pub async fn publish(
        mut self,
        destination: &Path,
        cancelled: impl Fn() -> bool,
    ) -> io::Result<()> {
        self.file.flush().await?;
        self.file.sync_all().await?;
        drop(self.file);
        if cancelled() {
            return Err(io::Error::new(io::ErrorKind::Interrupted, "Cancelled"));
        }
        self.path
            .persist_noclobber(destination)
            .map_err(|e| e.error)
    }
}

fn text(destination: &Path, content: &str) -> io::Result<NamedTempFile> {
    let mut temp = stage(destination)?;
    temp.write_all(content.as_bytes())?;
    temp.as_file().sync_all()?;
    Ok(temp)
}

/// Retry only exclusive publication, not the write or sync. Bound the work
/// even in a directory full of collisions. The original name counts as #1.
pub(super) fn report(dir: &Path, stem: &str, content: &str) -> io::Result<PathBuf> {
    let guard = crate::fsutil::DirGuard::open(dir)?;
    let mut path = dir.join(format!("{stem}.csv"));
    let mut temp = text(&path, content)?;
    for n in 1..=1000 {
        if n > 1 {
            path = dir.join(format!("{stem}-{n}.csv"));
        }
        if !guard.matches(dir) {
            return Err(io::Error::other("Report directory changed"));
        }
        match temp.persist_noclobber(&path) {
            Ok(_) => return Ok(path),
            Err(e) if e.error.kind() == io::ErrorKind::AlreadyExists => {
                temp = e.file;
            }
            Err(e) => return Err(e.error),
        }
    }
    Err(io::Error::new(
        io::ErrorKind::AlreadyExists,
        "Too many reports",
    ))
}

pub(super) fn sidecar(destination: &Path, content: &str) -> io::Result<()> {
    text(destination, content)?
        .persist_noclobber(destination)
        .map(|_| ())
        .map_err(|e| e.error)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn concurrent_reports_preserve_edits_and_publish_complete_files() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        let original = report(root, "summary", "original").unwrap();
        assert_eq!(original, root.join("summary.csv"));
        fs::write(&original, "edited").unwrap();
        let start = std::sync::Barrier::new(8);
        std::thread::scope(|scope| {
            for i in 0..8 {
                let start = &start;
                scope.spawn(move || {
                    let content = format!("row {i}\n").repeat(1024);
                    start.wait();
                    let path = report(root, "summary", &content).unwrap();
                    assert_eq!(fs::read_to_string(path).unwrap(), content);
                });
            }
        });
        assert_eq!(fs::read_to_string(original).unwrap(), "edited");
        assert_eq!(fs::read_dir(root).unwrap().count(), 9);
        for n in 2..=9 {
            assert!(root.join(format!("summary-{n}.csv")).is_file());
        }
    }

    #[test]
    fn failed_report_publication_cleans_up_the_staged_file() {
        let tmp = tempfile::tempdir().unwrap();
        let stem = "x".repeat(512);
        assert!(report(tmp.path(), &stem, "complete").is_err());
        assert_eq!(fs::read_dir(tmp.path()).unwrap().count(), 0);
    }

    #[cfg(unix)]
    #[test]
    fn reports_skip_links_and_reject_redirected_tag_directories() {
        use std::os::unix::fs::symlink;
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        let target = root.join("personal");
        fs::write(&target, "mine").unwrap();
        symlink(&target, root.join("summary.csv")).unwrap();
        symlink(root.join("missing"), root.join("summary-2.csv")).unwrap();
        assert_eq!(
            report(root, "summary", "new").unwrap(),
            root.join("summary-3.csv")
        );
        assert_eq!(fs::read_to_string(target).unwrap(), "mine");
        assert!(!root.join("missing").exists());
        symlink(root, root.join("tag")).unwrap();
        assert!(report(&root.join("tag"), "other", "new").is_err());
        assert!(!root.join("other.csv").exists());
    }

    #[tokio::test]
    async fn partial_cancelled_and_conflicting_downloads_never_replace_data() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("photo.jpg");
        let mut failed = Transfer::new(&path).unwrap();
        failed.write(b"partial").await.unwrap();
        assert!(!path.exists());
        drop(failed);
        let mut cancelled = Transfer::new(&path).unwrap();
        cancelled.write(b"cancelled").await.unwrap();
        assert!(cancelled.publish(&path, || true).await.is_err());
        assert!(!path.exists());
        let mut download = Transfer::new(&path).unwrap();
        download.write(b"new").await.unwrap();
        fs::write(&path, b"mine").unwrap();
        assert!(download.publish(&path, || false).await.is_err());
        assert_eq!(fs::read(&path).unwrap(), b"mine");
        assert_eq!(dir.path().read_dir().unwrap().count(), 1);
    }

    #[tokio::test]
    async fn publishes_complete_media_and_preserves_existing_sidecars() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("example.mp4");
        let mut download = Transfer::new(&path).unwrap();
        download.write(b"video").await.unwrap();
        download.write(b" bytes").await.unwrap();
        download.publish(&path, || false).await.unwrap();
        assert_eq!(fs::read(&path).unwrap(), b"video bytes");
        let text = dir.path().join("example_meta.txt");
        sidecar(&text, "original").unwrap();
        assert!(sidecar(&text, "other").is_err());
        assert_eq!(fs::read_to_string(text).unwrap(), "original");
    }
}
