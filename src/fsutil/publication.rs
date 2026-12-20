//! Exclusive, same-volume file publication between two reviewed directories.
use super::DirGuard;
use std::{ffi::OsStr, io, path::Path};

pub(crate) struct Publication<'a> {
    source: &'a DirGuard,
    destination: &'a DirGuard,
    #[cfg(windows)]
    paths: windows::PinnedPaths,
}

impl<'a> Publication<'a> {
    pub fn open(
        source: &'a DirGuard,
        from: &Path,
        destination: &'a DirGuard,
        to: &Path,
    ) -> io::Result<Self> {
        #[cfg(windows)]
        let paths = windows::PinnedPaths::open(from, to, source, destination)?;
        if !source.matches(from) || !destination.matches(to) {
            return Err(io::Error::other("Archive directories changed"));
        }
        Ok(Self {
            source,
            destination,
            #[cfg(windows)]
            paths,
        })
    }

    /// Never accept a path that could escape either directory handle.
    pub fn move_file(&self, name: &OsStr) -> io::Result<()> {
        if Path::new(name).file_name() != Some(name) {
            return Err(io::Error::from(io::ErrorKind::InvalidInput));
        }
        #[cfg(unix)]
        {
            use rustix::fs::{RenameFlags, renameat_with};
            renameat_with(
                &self.source.file,
                name,
                &self.destination.file,
                name,
                RenameFlags::NOREPLACE,
            )?;
            Ok(())
        }
        #[cfg(windows)]
        {
            if name.to_string_lossy().contains(':')
                || !self.source.matches(&self.paths.from)
                || !self.destination.matches(&self.paths.to)
            {
                return Err(io::Error::other("Invalid archive entry or directory"));
            }
            super::rename_noreplace(&self.paths.from.join(name), &self.paths.to.join(name))
        }
        #[cfg(not(any(unix, windows)))]
        Err(io::Error::from(io::ErrorKind::Unsupported))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn refuses_traversal_and_late_collisions() {
        let root = tempfile::tempdir().unwrap();
        let from = root.path().join("from");
        let to = root.path().join("to");
        fs::create_dir(&from).unwrap();
        fs::create_dir(&to).unwrap();
        let source = DirGuard::open(&from).unwrap();
        let destination = DirGuard::open(&to).unwrap();
        let publication = Publication::open(&source, &from, &destination, &to).unwrap();
        for name in ["", ".", "..", "../file", "sub/file", "/absolute"] {
            assert_eq!(
                publication.move_file(name.as_ref()).unwrap_err().kind(),
                io::ErrorKind::InvalidInput
            );
        }
        fs::write(from.join("file"), b"new").unwrap();
        fs::write(to.join("file"), b"existing").unwrap();
        assert!(publication.move_file("file".as_ref()).is_err());
        assert_eq!(fs::read(from.join("file")).unwrap(), b"new");
        assert_eq!(fs::read(to.join("file")).unwrap(), b"existing");
    }

    #[cfg(windows)]
    #[test]
    fn publication_pins_both_windows_directories_until_drop() {
        let root = tempfile::tempdir().unwrap();
        let from = root.path().join("from");
        let to = root.path().join("to");
        fs::create_dir(&from).unwrap();
        fs::create_dir(&to).unwrap();
        let source = DirGuard::open(&from).unwrap();
        let destination = DirGuard::open(&to).unwrap();
        let publication = Publication::open(&source, &from, &destination, &to).unwrap();
        let moved = root.path().join("moved");
        assert!(fs::rename(&from, &moved).is_err());
        assert!(fs::rename(&to, &moved).is_err());
        drop(publication);
        fs::rename(&to, &moved).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn swapping_both_paths_after_preflight_cannot_redirect_a_move() {
        let root = tempfile::tempdir().unwrap();
        let from = root.path().join("from");
        let to = root.path().join("to");
        let original = root.path().join("original");
        let other = root.path().join("other");
        for path in [&from, &to, &other] {
            fs::create_dir(path).unwrap();
        }
        fs::write(from.join("file"), b"reviewed").unwrap();
        let source = DirGuard::open(&from).unwrap();
        let destination = DirGuard::open(&to).unwrap();
        let publication = Publication::open(&source, &from, &destination, &to).unwrap();
        fs::rename(&from, root.path().join("moved")).unwrap();
        fs::create_dir(&from).unwrap();
        fs::write(from.join("file"), b"unrelated").unwrap();
        fs::rename(&to, &original).unwrap();
        std::os::unix::fs::symlink(&other, &to).unwrap();
        publication.move_file("file".as_ref()).unwrap();
        assert_eq!(fs::read(original.join("file")).unwrap(), b"reviewed");
        assert_eq!(fs::read(from.join("file")).unwrap(), b"unrelated");
        assert_eq!(other.read_dir().unwrap().count(), 0);
        assert!(!destination.matches(&to));
    }
}

#[cfg(windows)]
mod windows {
    use super::*;
    use std::{
        fs::{File, OpenOptions},
        os::windows::fs::{MetadataExt, OpenOptionsExt},
        path::PathBuf,
    };
    use windows_sys::Win32::Storage::FileSystem::{
        FILE_ATTRIBUTE_REPARSE_POINT, FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OPEN_REPARSE_POINT,
        FILE_LIST_DIRECTORY, FILE_READ_ATTRIBUTES, FILE_SHARE_READ, FILE_SHARE_WRITE,
    };

    // MoveFileExW resolves absolute paths. During the short publication phase,
    // deny delete/rename sharing on the canonical parent chain and both leaves.
    // Do not hold these locks during downloads or while TempDir cleans up.
    pub(super) struct PinnedPaths {
        pub from: PathBuf,
        pub to: PathBuf,
        _locks: Vec<File>,
    }
    impl PinnedPaths {
        pub fn open(
            from: &Path,
            to: &Path,
            source: &DirGuard,
            destination: &DirGuard,
        ) -> io::Result<Self> {
            let from = from.canonicalize()?;
            let to = to.canonicalize()?;
            if from.parent().is_none() || from.parent() != to.parent() || from == to {
                return Err(io::Error::other("Expected sibling archive directories"));
            }
            let mut locks = Vec::new();
            let chain: Vec<_> = from.ancestors().collect();
            for path in chain.into_iter().rev().chain([to.as_path()]) {
                let file = OpenOptions::new()
                    .access_mode(FILE_READ_ATTRIBUTES | FILE_LIST_DIRECTORY)
                    .share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE)
                    .custom_flags(FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT)
                    .open(path)?;
                let meta = file.metadata()?;
                if !meta.is_dir() || meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
                    return Err(io::Error::other("Unsafe archive directory"));
                }
                locks.push(file);
            }
            if !source.matches(&from) || !destination.matches(&to) {
                return Err(io::Error::other("Archive directory changed"));
            }
            Ok(Self {
                from,
                to,
                _locks: locks,
            })
        }
    }
}
