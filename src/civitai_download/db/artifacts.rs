//! Presence is destination-specific. Legacy history and tag statistics are not
//! evidence that a file still exists, and remain independent of this table.
use super::{TrackingDb, image_key, log};
use crate::fsutil::{file_id_of_file, open_nofollow_read};
use rusqlite::params;
use std::path::{Path, PathBuf};

fn canonical_dir(dir: &Path) -> Option<String> {
    dir.canonicalize().ok()?.into_os_string().into_string().ok()
}

// Do not follow a file symlink or accept a file in a redirected subdirectory.
fn snapshot(root: &str, path: &Path) -> Option<(String, String)> {
    let parent = path.parent()?.canonicalize().ok()?;
    if !parent.starts_with(root) {
        return None;
    }
    let file = open_nofollow_read(path).ok()?;
    let meta = file.metadata().ok()?;
    if !meta.is_file() || meta.len() == 0 {
        return None;
    }
    let (volume, id) = file_id_of_file(&file).ok()?;
    let modified = meta
        .modified()
        .ok()?
        .duration_since(std::time::UNIX_EPOCH)
        .ok()?
        .as_nanos();
    let name = parent
        .join(path.file_name()?)
        .into_os_string()
        .into_string()
        .ok()?;
    Some((name, format!("{volume}:{id}:{}:{modified}", meta.len())))
}

impl TrackingDb {
    pub fn is_downloaded(
        &self,
        image_id: &str,
        quality: &str,
        context: Option<&str>,
        dir: &Path,
    ) -> bool {
        let Some(root) = canonical_dir(dir) else {
            return false;
        };
        let key = image_key(image_id, quality, context);
        let Ok(conn) = self.conn.lock() else {
            return false;
        };
        let row = conn.query_row(
            "SELECT path, stamp FROM media_artifacts WHERE image_key=? AND root=?",
            params![key, root],
            |row| Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?)),
        );
        drop(conn);
        let Ok((path, stamp)) = row else { return false };
        snapshot(&root, Path::new(&path))
            .is_some_and(|(actual, current)| actual == path && current == stamp)
    }

    pub fn remember_media(
        &self,
        image_id: &str,
        quality: &str,
        context: Option<&str>,
        dir: &Path,
        path: &Path,
    ) {
        let Some(root) = canonical_dir(dir) else {
            return;
        };
        let Some((name, stamp)) = snapshot(&root, path) else {
            return;
        };
        let key = image_key(image_id, quality, context);
        if let Ok(conn) = self.conn.lock() && let Err(e) = conn.execute(
            "INSERT OR REPLACE INTO media_artifacts(image_key,root,path,stamp) VALUES (?,?,?,?)",
            params![key, root, name, stamp]) {
            log::warn(format!("Unable to record downloaded media: {e}"));
        }
    }

    pub fn moved_media(&self, dir: &Path, src: &Path, dst: &Path) {
        let Some(root) = canonical_dir(dir) else {
            return;
        };
        let Some((name, stamp)) = snapshot(&root, dst) else {
            return;
        };
        let Some(old) = src.file_name().map(|n| PathBuf::from(&root).join(n)) else {
            return;
        };
        if let Ok(conn) = self.conn.lock()
            && let Err(e) = conn.execute(
                "UPDATE media_artifacts SET path=? WHERE root=? AND path=? AND stamp=?",
                params![name, root, old.to_str(), stamp],
            )
        {
            log::warn(format!("Unable to update sorted media location: {e}"));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    #[test]
    fn destinations_survive_reopen_and_stale_files_do_not_skip() {
        let tmp = tempfile::tempdir().unwrap();
        let db_path = tmp.path().join("tracking.sqlite");
        let a = tmp.path().join("a");
        let b = tmp.path().join("b");
        let db = TrackingDb::open(&db_path).unwrap();
        let seen = |db: &TrackingDb, dir: &Path| db.is_downloaded("1", "hd", Some("model:4"), dir);
        for dir in [&a, &b] {
            fs::create_dir(dir).unwrap();
            let file = dir.join("1.png");
            fs::write(&file, b"test").unwrap();
            db.mark_downloaded(
                "1",
                file.to_str().unwrap(),
                "hd",
                &[],
                None,
                None,
                Some("model:4"),
            );
            assert!(!seen(&db, dir));
            db.remember_media("1", "hd", Some("model:4"), dir, &file);
            assert!(seen(&db, dir));
        }
        drop(db);
        let db = TrackingDb::open(&db_path).unwrap();
        assert!(seen(&db, &a) && seen(&db, &b));
        assert!(!db.is_downloaded("1", "sd", Some("model:4"), &a));
        assert!(!db.is_downloaded("1", "hd", Some("model:5"), &a));
        let file = a.join("1.png");
        let sorted = a.join("sorted/1.png");
        fs::create_dir(a.join("sorted")).unwrap();
        fs::rename(&file, &sorted).unwrap();
        assert!(!seen(&db, &a));
        db.moved_media(&a, &file, &sorted);
        assert!(seen(&db, &a));
        fs::write(&sorted, b"shorter?").unwrap();
        assert!(!seen(&db, &a));
        fs::remove_file(b.join("1.png")).unwrap();
        assert!(!seen(&db, &b));
    }

    #[cfg(unix)]
    #[test]
    fn rejects_links_even_to_the_recorded_file() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path();
        let db = TrackingDb::open(&dir.join("db")).unwrap();
        let path = dir.join("1.jpg");
        fs::write(&path, b"media").unwrap();
        db.remember_media("1", "hd", None, dir, &path);
        let old = dir.join("old");
        fs::rename(&path, &old).unwrap();
        std::os::unix::fs::symlink(old, path).unwrap();
        assert!(!db.is_downloaded("1", "hd", None, dir));
    }
}
