//! Small cross-platform filesystem primitives shared by model records and
//! archives. Unix uses openat-style no-follow semantics; Windows uses the
//! equivalent symlink checks, file identity and MoveFileExW without replace.
mod publication;
pub(crate) use publication::Publication;
use std::fs::{File, Metadata};
use std::io;
use std::path::Path;

pub type FileId = (u64, u64);

/// Stable identity for an already-open file handle. Unix uses (device, inode);
/// Windows uses (volume serial, file index) from GetFileInformationByHandle.
pub fn file_id_of_file(file: &File) -> io::Result<FileId> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        let meta = file.metadata()?;
        Ok((meta.dev(), meta.ino()))
    }
    #[cfg(windows)]
    {
        use std::os::windows::io::AsRawHandle;
        use windows_sys::Win32::Storage::FileSystem::{
            BY_HANDLE_FILE_INFORMATION, GetFileInformationByHandle,
        };
        let mut info: BY_HANDLE_FILE_INFORMATION = unsafe { std::mem::zeroed() };
        let ok = unsafe {
            GetFileInformationByHandle(file.as_raw_handle() as _, &mut info)
        };
        if ok == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok((
            info.dwVolumeSerialNumber as u64,
            ((info.nFileIndexHigh as u64) << 32) | info.nFileIndexLow as u64,
        ))
    }
    #[cfg(not(any(unix, windows)))]
    {
        Ok((0, file.metadata()?.len()))
    }
}

/// Stable identity for a path without following a final symlink.
pub fn file_id_of_path(path: &Path) -> io::Result<FileId> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        let meta = path.symlink_metadata()?;
        Ok((meta.dev(), meta.ino()))
    }
    #[cfg(windows)]
    {
        use std::os::windows::ffi::OsStrExt;
        use windows_sys::Win32::Foundation::CloseHandle;
        use windows_sys::Win32::Storage::FileSystem::{
            BY_HANDLE_FILE_INFORMATION, FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OPEN_REPARSE_POINT,
            FILE_SHARE_DELETE, FILE_SHARE_READ, FILE_SHARE_WRITE, GetFileInformationByHandle,
            OPEN_EXISTING, CreateFileW,
        };
        let wide: Vec<u16> = path.as_os_str().encode_wide().chain(Some(0)).collect();
        let handle = unsafe {
            CreateFileW(
                wide.as_ptr(),
                0,
                FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
                std::ptr::null(),
                OPEN_EXISTING,
                FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT,
                std::ptr::null_mut(),
            )
        };
        if handle == windows_sys::Win32::Foundation::INVALID_HANDLE_VALUE {
            return Err(io::Error::last_os_error());
        }
        let mut info: BY_HANDLE_FILE_INFORMATION = unsafe { std::mem::zeroed() };
        let ok = unsafe { GetFileInformationByHandle(handle, &mut info) };
        let err = if ok == 0 { Some(io::Error::last_os_error()) } else { None };
        unsafe {
            CloseHandle(handle);
        }
        if let Some(err) = err {
            return Err(err);
        }
        Ok((
            info.dwVolumeSerialNumber as u64,
            ((info.nFileIndexHigh as u64) << 32) | info.nFileIndexLow as u64,
        ))
    }
    #[cfg(not(any(unix, windows)))]
    {
        Ok((0, path.symlink_metadata()?.len()))
    }
}

/// Whether two metadata + identity snapshots describe the same unchanged
/// regular file.
pub fn same_file_state(
    old: &Metadata,
    old_id: FileId,
    now: &Metadata,
    now_id: FileId,
) -> bool {
    if !now.is_file() || old.len() != now.len() || old_id != now_id {
        return false;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        if old.mtime() != now.mtime()
            || old.mtime_nsec() != now.mtime_nsec()
            || old.ctime() != now.ctime()
            || old.ctime_nsec() != now.ctime_nsec()
        {
            return false;
        }
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        if old.last_write_time() != now.last_write_time()
            || old.creation_time() != now.creation_time()
        {
            return false;
        }
    }
    true
}

/// Open a regular file for reading without following a final symlink. On Unix
/// this uses O_NOFOLLOW | O_NONBLOCK | O_NOCTTY; on Windows the entry is
/// checked as a regular non-symlink and the opened handle identity is verified.
pub fn open_nofollow_read(path: &Path) -> io::Result<File> {
    #[cfg(unix)]
    {
        use rustix::fs::{Mode, OFlags, open};
        let flags =
            OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::CLOEXEC | OFlags::NONBLOCK | OFlags::NOCTTY;
        Ok(File::from(open(path, flags, Mode::empty())?))
    }
    #[cfg(windows)]
    {
        let entry = std::fs::symlink_metadata(path)?;
        if !entry.is_file() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "not a regular file",
            ));
        }
        let file = File::open(path)?;
        let opened = file.metadata()?;
        if !opened.is_file()
            || file_id_of_file(&file)? != file_id_of_path(path)?
        {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "file changed while opening",
            ));
        }
        Ok(file)
    }
    #[cfg(not(any(unix, windows)))]
    {
        let meta = std::fs::symlink_metadata(path)?;
        if !meta.is_file() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "not a regular file",
            ));
        }
        File::open(path)
    }
}

/// A handle/identity guard for a directory that must not be replaced while an
/// archive update is in progress.
pub struct DirGuard {
    file: File,
}

impl DirGuard {
    #[cfg(unix)]
    pub(crate) fn handle(&self) -> &File {
        &self.file
    }

    pub fn open(path: &Path) -> io::Result<Self> {
        let meta = path.symlink_metadata()?;
        if !meta.is_dir() || meta.file_type().is_symlink() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "not a directory",
            ));
        }
        #[cfg(unix)]
        {
            use rustix::fs::{Mode, OFlags, open};
            let flags = OFlags::RDONLY | OFlags::DIRECTORY | OFlags::CLOEXEC | OFlags::NOFOLLOW;
            let file = File::from(open(path, flags, Mode::empty())?);
            Ok(Self { file })
        }
        #[cfg(windows)]
        {
            use std::os::windows::fs::{MetadataExt, OpenOptionsExt};
            use windows_sys::Win32::Storage::FileSystem::{
                FILE_ATTRIBUTE_REPARSE_POINT, FILE_FLAG_BACKUP_SEMANTICS,
                FILE_FLAG_OPEN_REPARSE_POINT, FILE_READ_ATTRIBUTES,
            };
            let file = File::options()
                .access_mode(FILE_READ_ATTRIBUTES)
                .custom_flags(FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT)
                .open(path)?;
            let meta = file.metadata()?;
            if !meta.is_dir() || meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
                return Err(io::Error::other("Unsafe archive directory"));
            }
            Ok(Self { file })
        }
        #[cfg(not(any(unix, windows)))]
        Err(io::Error::from(io::ErrorKind::Unsupported))
    }

    pub fn matches(&self, path: &Path) -> bool {
        let Ok(now) = path.symlink_metadata() else {
            return false;
        };
        if !now.is_dir() || now.file_type().is_symlink() {
            return false;
        }
        let Ok(id) = file_id_of_file(&self.file) else {
            return false;
        };
        file_id_of_path(path).is_ok_and(|current| current == id)
    }
}

/// Free space available to the current user on the volume containing `folder`.
pub fn available_space(folder: &Path) -> io::Result<u64> {
    #[cfg(unix)]
    {
        let fs = rustix::fs::statvfs(folder)?;
        Ok(fs.f_bavail.saturating_mul(fs.f_frsize))
    }
    #[cfg(windows)]
    {
        use std::os::windows::ffi::OsStrExt;
        use windows_sys::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;
        let wide: Vec<u16> = folder.as_os_str().encode_wide().chain(Some(0)).collect();
        let mut available: u64 = 0;
        let ok = unsafe {
            GetDiskFreeSpaceExW(
                wide.as_ptr(),
                &mut available,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            )
        };
        if ok == 0 {
            Err(io::Error::last_os_error())
        } else {
            Ok(available)
        }
    }
    #[cfg(not(any(unix, windows)))]
    {
        let _ = folder;
        Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "free-space check unavailable",
        ))
    }
}

/// Move a file/directory only when the destination does not already exist.
pub fn rename_noreplace(from: &Path, to: &Path) -> io::Result<()> {
    #[cfg(unix)]
    {
        use rustix::fs::{CWD, RenameFlags, renameat_with};
        renameat_with(CWD, from, CWD, to, RenameFlags::NOREPLACE).map_err(io::Error::from)
    }
    #[cfg(windows)]
    {
        use std::os::windows::ffi::OsStrExt;
        use windows_sys::Win32::Storage::FileSystem::MoveFileExW;
        let from_w: Vec<u16> = from.as_os_str().encode_wide().chain(Some(0)).collect();
        let to_w: Vec<u16> = to.as_os_str().encode_wide().chain(Some(0)).collect();
        // No MOVEFILE_REPLACE_EXISTING: an existing destination fails.
        let ok = unsafe { MoveFileExW(from_w.as_ptr(), to_w.as_ptr(), 0) };
        if ok == 0 {
            Err(io::Error::last_os_error())
        } else {
            Ok(())
        }
    }
    #[cfg(not(any(unix, windows)))]
    {
        if to.symlink_metadata().is_ok() {
            return Err(io::Error::new(
                io::ErrorKind::AlreadyExists,
                "destination exists",
            ));
        }
        std::fs::rename(from, to)
    }
}
