//! Small cross-platform filesystem primitives shared by model records and
//! archives. Unix uses openat-style no-follow semantics; Windows uses the
//! equivalent symlink checks, file identity and MoveFileExW without replace.
mod publication;
pub(crate) use publication::Publication;
use std::ffi::OsStr;
use std::fmt::Write as _;
use std::fs::{File, Metadata};
use std::io;
use std::path::{Path, PathBuf};

pub type FileId = (u64, u64);

const PATH_KEY_PREFIX: &str = "~assetvault:";
const DISPLAY_MARKER: char = '§';

fn push_hex(bytes: &[u8], output: &mut String) {
    for byte in bytes {
        write!(output, "{byte:02x}").expect("writing to a String cannot fail");
    }
}

fn valid_path_key(text: &str) -> String {
    if text.starts_with(PATH_KEY_PREFIX) {
        let mut key = String::from(PATH_KEY_PREFIX);
        key.push_str("utf8:");
        push_hex(text.as_bytes(), &mut key);
        key
    } else {
        text.to_owned()
    }
}

#[cfg(unix)]
fn os_str_path_key(value: &OsStr) -> String {
    use std::os::unix::ffi::OsStrExt;

    if let Some(text) = value.to_str() {
        return valid_path_key(text);
    }
    let mut key = String::from(PATH_KEY_PREFIX);
    key.push_str("unix:");
    push_hex(value.as_bytes(), &mut key);
    key
}

#[cfg(windows)]
fn os_str_path_key(value: &OsStr) -> String {
    use std::os::windows::ffi::OsStrExt;

    if let Some(text) = value.to_str() {
        return valid_path_key(text);
    }
    let mut key = String::from(PATH_KEY_PREFIX);
    key.push_str("utf16:");
    for unit in value.encode_wide() {
        write!(key, "{unit:04x}").expect("writing to a String cannot fail");
    }
    key
}

#[cfg(not(any(unix, windows)))]
fn os_str_path_key(value: &OsStr) -> String {
    if let Some(text) = value.to_str() {
        return valid_path_key(text);
    }
    let mut key = String::from(PATH_KEY_PREFIX);
    key.push_str("debug:");
    push_hex(format!("{value:?}").as_bytes(), &mut key);
    key
}

/// Collision-free, stable identity for a canonical path. Ordinary valid UTF-8
/// paths retain their historical keys. Other paths use tagged, reversible
/// bytes instead of a lossy Unicode replacement character.
pub fn path_key(path: &Path) -> String {
    let canonical = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    os_str_path_key(canonical.as_os_str())
}

/// Reversible text form of a path for settings files. Unlike `path_key` this
/// never touches the filesystem, so paths on offline volumes keep their spelling.
pub fn encode_path(path: &Path) -> String {
    os_str_path_key(path.as_os_str())
}

/// Reverse `encode_path`. `None` means a damaged entry or another platform's.
pub fn decode_path(text: &str) -> Option<PathBuf> {
    let Some(tagged) = text.strip_prefix(PATH_KEY_PREFIX) else {
        return Some(PathBuf::from(text));
    };
    let (kind, hex) = tagged.split_once(':')?;
    if !hex.is_ascii() || !hex.len().is_multiple_of(2) {
        return None;
    }
    let bytes = (0..hex.len())
        .step_by(2)
        .map(|at| u8::from_str_radix(&hex[at..at + 2], 16).ok())
        .collect::<Option<Vec<u8>>>()?;
    match kind {
        "utf8" => String::from_utf8(bytes).ok().map(PathBuf::from),
        #[cfg(unix)]
        "unix" => {
            use std::os::unix::ffi::OsStringExt;
            Some(std::ffi::OsString::from_vec(bytes).into())
        }
        #[cfg(windows)]
        "utf16" if bytes.len().is_multiple_of(2) => {
            use std::os::windows::ffi::OsStringExt;
            let units: Vec<u16> = bytes
                .chunks_exact(2)
                .map(|pair| u16::from_be_bytes([pair[0], pair[1]]))
                .collect();
            Some(std::ffi::OsString::from_wide(&units).into())
        }
        _ => None,
    }
}

/// The pre-raw-identity key, retained only to detect and migrate legacy data.
pub fn legacy_path_key(path: &Path) -> String {
    std::fs::canonicalize(path)
        .unwrap_or_else(|_| path.to_path_buf())
        .to_string_lossy()
        .into_owned()
}

fn push_valid_display(text: &str, output: &mut String) {
    for character in text.chars() {
        if character == DISPLAY_MARKER {
            output.push(DISPLAY_MARKER);
            output.push('_');
        } else {
            output.push(character);
        }
    }
}

#[cfg(unix)]
fn display_os_str_into(value: &OsStr, output: &mut String) {
    use std::os::unix::ffi::OsStrExt;

    let mut remaining = value.as_bytes();
    while !remaining.is_empty() {
        match std::str::from_utf8(remaining) {
            Ok(text) => {
                push_valid_display(text, output);
                break;
            }
            Err(error) => {
                let valid = error.valid_up_to();
                if valid > 0 {
                    // `valid_up_to` guarantees this prefix is UTF-8.
                    let text = unsafe { std::str::from_utf8_unchecked(&remaining[..valid]) };
                    push_valid_display(text, output);
                }
                let invalid_end = error
                    .error_len()
                    .map(|length| valid + length)
                    .unwrap_or(remaining.len());
                for byte in &remaining[valid..invalid_end] {
                    write!(output, "{DISPLAY_MARKER}x{byte:02X};")
                        .expect("writing to a String cannot fail");
                }
                remaining = &remaining[invalid_end..];
            }
        }
    }
}

#[cfg(windows)]
fn display_os_str_into(value: &OsStr, output: &mut String) {
    use std::os::windows::ffi::OsStrExt;

    for result in char::decode_utf16(value.encode_wide()) {
        match result {
            Ok(character) => {
                let mut buffer = [0; 4];
                push_valid_display(character.encode_utf8(&mut buffer), output);
            }
            Err(error) => {
                write!(
                    output,
                    "{DISPLAY_MARKER}u{:04X};",
                    error.unpaired_surrogate()
                )
                .expect("writing to a String cannot fail");
            }
        }
    }
}

#[cfg(not(any(unix, windows)))]
fn display_os_str_into(value: &OsStr, output: &mut String) {
    if let Some(text) = value.to_str() {
        push_valid_display(text, output);
    } else {
        for byte in format!("{value:?}").as_bytes() {
            write!(output, "{DISPLAY_MARKER}x{byte:02X};")
                .expect("writing to a String cannot fail");
        }
    }
}

/// Valid Unicode for JSON and search without conflating distinct OS paths.
/// Valid text is unchanged except that `§` becomes `§_`. Invalid Unix bytes
/// become `§xNN;`; unpaired Windows UTF-16 units become `§uNNNN;`. The marker
/// forms cannot occur in encoded valid text, so byte-exact searches do not
/// also match a valid filename containing the same literal escape text.
pub fn display_os_str(value: &OsStr) -> String {
    let mut output = String::new();
    display_os_str_into(value, &mut output);
    output
}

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
        let ok = unsafe { GetFileInformationByHandle(file.as_raw_handle() as _, &mut info) };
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
            BY_HANDLE_FILE_INFORMATION, CreateFileW, FILE_FLAG_BACKUP_SEMANTICS,
            FILE_FLAG_OPEN_REPARSE_POINT, FILE_SHARE_DELETE, FILE_SHARE_READ, FILE_SHARE_WRITE,
            GetFileInformationByHandle, OPEN_EXISTING,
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
        let err = if ok == 0 {
            Some(io::Error::last_os_error())
        } else {
            None
        };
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
pub fn same_file_state(old: &Metadata, old_id: FileId, now: &Metadata, now_id: FileId) -> bool {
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
        if !opened.is_file() || file_id_of_file(&file)? != file_id_of_path(path)? {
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

#[cfg(test)]
mod path_identity_tests {
    use super::*;

    #[test]
    fn valid_utf8_keys_and_display_remain_compatible() {
        assert_eq!(valid_path_key("photos/a.jpg"), "photos/a.jpg");
        assert_eq!(
            display_os_str(OsStr::new("photos/\\xFF-�-§.jpg")),
            "photos/\\xFF-�-§_.jpg"
        );

        let reserved = "~assetvault:unix:ff";
        let mut expected = String::from("~assetvault:utf8:");
        push_hex(reserved.as_bytes(), &mut expected);
        assert_eq!(valid_path_key(reserved), expected);
        assert_ne!(valid_path_key(reserved), reserved);
    }

    #[test]
    fn encoded_paths_round_trip_and_damaged_entries_are_refused() {
        let mut paths = vec![
            PathBuf::from("photos/été.pvlib"),
            PathBuf::from("~assetvault:unix:ff"),
        ];
        #[cfg(unix)]
        {
            use std::os::unix::ffi::OsStrExt;
            paths.push(OsStr::from_bytes(b"/offline/v\xff.pvlib").into());
            paths.push(OsStr::from_bytes(b"/offline/v\xfe.pvlib").into());
        }
        #[cfg(windows)]
        {
            use std::os::windows::ffi::OsStringExt;
            paths.push(std::ffi::OsString::from_wide(&[0x43, 0x3a, 0x5c, 0xd800, 0x61]).into());
        }
        for path in paths {
            assert_eq!(decode_path(&encode_path(&path)), Some(path));
        }
        assert_eq!(encode_path(Path::new("a/b.pvlib")), "a/b.pvlib");
        for damaged in ["", "unix", "unix:f", "unix:zz", "unix:é", "other:ff"] {
            assert_eq!(decode_path(&format!("{PATH_KEY_PREFIX}{damaged}")), None);
        }
    }

    #[cfg(unix)]
    fn decode_unix_display(text: &str) -> Vec<u8> {
        let mut output = Vec::new();
        let mut characters = text.chars().peekable();
        while let Some(character) = characters.next() {
            if character != DISPLAY_MARKER {
                let mut buffer = [0; 4];
                output.extend_from_slice(character.encode_utf8(&mut buffer).as_bytes());
                continue;
            }
            match characters.next().expect("marker must have a suffix") {
                '_' => output.extend_from_slice(DISPLAY_MARKER.encode_utf8(&mut [0; 4]).as_bytes()),
                'x' => {
                    let high = characters.next().expect("missing high hex digit");
                    let low = characters.next().expect("missing low hex digit");
                    assert_eq!(characters.next(), Some(';'));
                    let digits = format!("{high}{low}");
                    output.push(u8::from_str_radix(&digits, 16).unwrap());
                }
                suffix => panic!("unknown display suffix {suffix:?}"),
            }
        }
        output
    }

    #[cfg(unix)]
    #[test]
    fn non_utf8_display_is_reversible_and_unambiguous() {
        use std::ffi::OsString;
        use std::os::unix::ffi::OsStringExt;

        let first = OsString::from_vec(b"nonutf8-\xff.jpg".to_vec());
        let second = OsString::from_vec(b"nonutf8-\xfe.jpg".to_vec());
        let literal = OsString::from("nonutf8-§xFF;.jpg");

        assert_eq!(display_os_str(&first), "nonutf8-§xFF;.jpg");
        assert_eq!(display_os_str(&second), "nonutf8-§xFE;.jpg");
        assert_eq!(display_os_str(&literal), "nonutf8-§_xFF;.jpg");
        assert!(!display_os_str(&literal).contains("§xFF;"));
        assert_ne!(os_str_path_key(&first), os_str_path_key(&second));
        assert_eq!(
            legacy_path_key(Path::new(&first)),
            legacy_path_key(Path::new(&second))
        );

        for value in [&first, &second, &literal] {
            use std::os::unix::ffi::OsStrExt;
            assert_eq!(
                decode_unix_display(&display_os_str(value)),
                value.as_bytes()
            );
        }
    }

    #[cfg(windows)]
    #[test]
    fn unpaired_utf16_display_and_keys_are_unambiguous() {
        use std::os::windows::ffi::OsStringExt;

        let first = std::ffi::OsString::from_wide(&[b'n' as u16, 0xd800]);
        let second = std::ffi::OsString::from_wide(&[b'n' as u16, 0xdfff]);
        assert_eq!(display_os_str(&first), "n§uD800;");
        assert_eq!(display_os_str(&second), "n§uDFFF;");
        assert_ne!(os_str_path_key(&first), os_str_path_key(&second));
        assert_eq!(display_os_str(OsStr::new("§xFF;")), "§_xFF;");
    }
}
