//! Low-level positioned file I/O used by the vault format.

use std::fs::File;
use std::io;
use std::path::{Path, PathBuf};

pub fn read_exact_at(file: &File, buffer: &mut [u8], offset: u64) -> io::Result<()> {
    #[cfg(unix)]
    {
        std::os::unix::fs::FileExt::read_exact_at(file, buffer, offset)
    }

    #[cfg(windows)]
    {
        use std::os::windows::fs::FileExt;

        let mut written = 0;
        while written < buffer.len() {
            let read = file.seek_read(&mut buffer[written..], offset + written as u64)?;
            if read == 0 {
                return Err(io::Error::from(io::ErrorKind::UnexpectedEof));
            }
            written += read;
        }
        Ok(())
    }
}

pub fn write_all_at(file: &File, buffer: &[u8], offset: u64) -> io::Result<()> {
    #[cfg(unix)]
    {
        std::os::unix::fs::FileExt::write_all_at(file, buffer, offset)
    }

    #[cfg(windows)]
    {
        use std::os::windows::fs::FileExt;

        let mut written = 0;
        while written < buffer.len() {
            let count = file.seek_write(&buffer[written..], offset + written as u64)?;
            if count == 0 {
                return Err(io::Error::from(io::ErrorKind::WriteZero));
            }
            written += count;
        }
        Ok(())
    }
}

/// Keep the module warning-free: path helpers the vault may use later.
#[allow(dead_code)]
pub fn config_dir() -> Option<PathBuf> {
    dirs::config_dir()
}

#[allow(dead_code)]
pub fn exists(path: &Path) -> bool {
    path.exists()
}
