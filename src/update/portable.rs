//! Portable packages are whole directories, not arbitrary folders containing
//! an executable. Refuse mixed-use folders rather than displacing user files.
use crate::fsutil::{FileId, file_id_of_path};
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
    time::SystemTime,
};

const UNSAFE: &str = "Self-update requires a dedicated, unmodified PrismVault portable folder. Install the full release in a separate folder.";
const CHANGED: &str = "The installation or staged update changed. Download the update again.";
const WINDOWS: &[&str] = &["assetvault.exe", "libmpv-2.dll", "onnxruntime.dll"];
const PLAYBACK: &str = include_str!("windows-playback.txt");
const LINUX: &[&str] = &[
    "assetvault",
    "libonnxruntime.so",
    "AssetVault.desktop",
    "assetvault.png",
];
// Older installs predate the notice file. All incoming releases require it.
// SOURCE-OFFER.md is optional source information, not a licence requirement.
const NOTICES: &str = "THIRD_PARTY_NOTICES.txt";
const SOURCE_OFFER: &str = "SOURCE-OFFER.md";
const COMMON: &[&str] = &[
    "README.md",
    "LICENSE",
    "faces/README.md",
    "faces/NOTICES.md",
    "faces/face_detection_yunet_2026may.onnx",
    "faces/face_recognition_sface_2021dec_int8.onnx",
    "faces/licenses/sface-LICENSE.txt",
    "faces/licenses/yunet-LICENSE.txt",
    "tags/licenses/wd-vit-tagger-v3-LICENSE.txt",
    "tags/labels.bin",
    "tags/danbooru_tags.csv",
    "tags/labels.txt",
    "tags/README.md",
];

const MODELS: &[&str] = &["tags/vision_model_fp16.onnx", "tags/wd-vit-tagger-v3.onnx"];

#[derive(Debug, PartialEq)]
pub(super) struct Package {
    windows: bool,
    root: FileId,
    files: BTreeMap<PathBuf, (FileId, u64, SystemTime)>,
}

fn metadata(path: &Path) -> Result<fs::Metadata, String> {
    let meta = path.symlink_metadata().map_err(|_| UNSAFE)?;
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        if meta.file_attributes()
            & windows_sys::Win32::Storage::FileSystem::FILE_ATTRIBUTE_REPARSE_POINT
            != 0
        {
            return Err(UNSAFE.into());
        }
    }
    if meta.is_symlink() {
        return Err(UNSAFE.into());
    }
    Ok(meta)
}

impl Package {
    pub fn installed(root: &Path) -> Result<Self, String> {
        Self::inspect(root, false, cfg!(windows))
    }
    fn inspect(root: &Path, complete: bool, windows: bool) -> Result<Self, String> {
        #[cfg(any(windows, test))]
        if windows && super::is_msi_install(root) {
            return Err(super::MSI_UPDATE_MESSAGE.into());
        }
        let platform = if windows { WINDOWS } else { LINUX };
        if root.parent().is_none() || !metadata(root)?.is_dir() {
            return Err(UNSAFE.into());
        }
        let mut files = BTreeMap::new();
        let mut dirs = vec![PathBuf::new()];
        while let Some(dir) = dirs.pop() {
            let entries = root.join(&dir).read_dir().map_err(|_| UNSAFE)?;
            for entry in entries {
                let entry = entry.map_err(|_| UNSAFE)?;
                let relative = dir.join(entry.file_name());
                let path = entry.path();
                let meta = metadata(&path)?;
                if meta.is_dir()
                    && ["faces", "tags", "faces/licenses", "tags/licenses"]
                        .iter()
                        .any(|p| relative == Path::new(p))
                {
                    dirs.push(relative);
                    continue;
                }
                let known = platform
                    .iter()
                    .chain(COMMON)
                    .chain(MODELS)
                    .chain([&NOTICES, &SOURCE_OFFER])
                    .any(|p| relative == Path::new(p))
                    || (windows && PLAYBACK.lines().any(|p| relative == Path::new(p)));
                if !known || !meta.is_file() || meta.len() == 0 {
                    return Err(UNSAFE.into());
                }
                #[cfg(target_os = "linux")]
                if relative == Path::new("assetvault") {
                    use std::os::unix::fs::PermissionsExt;
                    if meta.permissions().mode() & 0o111 == 0 {
                        return Err(UNSAFE.into());
                    }
                }
                files.insert(
                    relative,
                    (
                        file_id_of_path(&path).map_err(|_| UNSAFE)?,
                        meta.len(),
                        meta.modified().map_err(|_| UNSAFE)?,
                    ),
                );
            }
        }
        if !platform
            .iter()
            .chain(COMMON)
            .all(|p| files.contains_key(Path::new(p)))
        {
            return Err(UNSAFE.into());
        }
        // libmpv-2.dll is mandatory in both layouts. Any additional playback
        // DLL commits the package to the entire reviewed set, never a subset.
        let split = windows
            && PLAYBACK
                .lines()
                .any(|p| p != "libmpv-2.dll" && files.contains_key(Path::new(p)));
        if split && !PLAYBACK.lines().all(|p| files.contains_key(Path::new(p))) {
            return Err("Incomplete Windows playback runtime".into());
        }
        if (complete || split) && !files.contains_key(Path::new(NOTICES)) {
            return Err("Update is missing third-party notices".into());
        }
        if complete && !MODELS.iter().all(|p| files.contains_key(Path::new(p))) {
            return Err("Update is missing a tag model".into());
        }
        Ok(Self {
            windows,
            root: file_id_of_path(root).map_err(|_| UNSAFE)?,
            files,
        })
    }

    pub fn check(&self, root: &Path) -> Result<(), String> {
        if &Self::inspect(root, false, self.windows)? != self {
            return Err(CHANGED.into());
        }
        Ok(())
    }
}

#[derive(Debug)]
pub(super) struct Pair {
    installed: Package,
    candidate: Package,
}
impl Pair {
    pub fn prepare(installed: Package, target: &Path, staged: &Path) -> Result<Self, String> {
        installed.check(target)?;
        let candidate = Package::inspect(staged, true, installed.windows)?;
        if installed.root == candidate.root
            || installed
                .files
                .keys()
                .any(|path| !candidate.files.contains_key(path))
        {
            return Err(UNSAFE.into());
        }
        Ok(Self {
            installed,
            candidate,
        })
    }
    pub fn check(&self, target: &Path, staged: &Path) -> Result<(), String> {
        self.installed.check(target)?;
        self.candidate.check(staged)
    }
}

#[cfg(target_os = "linux")]
fn relaunch(pid: u32, target: &Path, backup: &Path) -> Result<std::process::Child, String> {
    use std::process::{Command, Stdio};
    // The exchange is already complete. Exit codes 126/127 cover an executable
    // that cannot be started (including a missing dynamic loader).
    Command::new("/bin/sh")
        .arg("-c")
        .arg(
            r#"while kill -0 "$1" 2>/dev/null; do sleep 0.2; done
cd "$2" || exit 1
./assetvault
case $? in 126|127) cd "$3" && exec ./assetvault ;; esac"#,
        )
        .arg("sh")
        .arg(pid.to_string())
        .arg(target)
        .arg(backup)
        .current_dir("/")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("Could not start update helper: {e}"))
}

#[cfg(target_os = "linux")]
pub(super) fn install(pid: u32, target: &Path, staged: &Path) -> Result<(), String> {
    super::exchange::install(target, staged, || relaunch(pid, target, staged).map(|_| ()))
}

// The helper runs after the app exits. Pass only the exact allowlisted leaf
// names and metadata checked by Rust, not a second, looser PowerShell allowlist.
#[cfg(any(windows, test))]
impl Package {
    fn helper_inventory(&self) -> Result<String, String> {
        let mut rows = Vec::new();
        for (path, (_, size, modified)) in &self.files {
            let time = modified
                .duration_since(std::time::UNIX_EPOCH)
                .map_err(|_| CHANGED)?;
            let ticks = time.as_nanos() / 100 + 621_355_968_000_000_000; // .NET UTC ticks
            rows.push(format!(
                "{}|{size}|{ticks}",
                path.to_str().ok_or(UNSAFE)?.replace('\\', "/")
            ));
        }
        Ok(rows.join(";"))
    }
}

/// Keep PowerShell headless; DETACHED_PROCESS can make Windows PowerShell
/// 5.1 exit successfully without executing the helper.
#[cfg(windows)]
const WINDOWS_HELPER_CREATION_FLAGS: u32 = 0x08000000; // CREATE_NO_WINDOW

#[cfg(target_os = "windows")]
pub(super) fn install(
    pid: u32,
    target: &Path,
    staged: &Path,
    packages: &Pair,
) -> Result<(), String> {
    use std::{
        os::windows::process::CommandExt,
        process::{Command, Stdio},
    };
    let work = staged.parent().ok_or(UNSAFE)?;
    let shell = PathBuf::from(std::env::var_os("SystemRoot").ok_or("Missing SystemRoot")?)
        .join(r"System32\WindowsPowerShell\v1.0\powershell.exe");
    Command::new(shell)
        .args([
            "-NoProfile",
            "-NonInteractive",
            "-Command",
            include_str!("portable.ps1"),
        ])
        .env("AV_INSTALL_OLD", packages.installed.helper_inventory()?)
        .env("AV_INSTALL_NEW", packages.candidate.helper_inventory()?)
        .env("AV_INSTALL_PID", pid.to_string())
        .env("AV_INSTALL_SOURCE", staged)
        .env("AV_INSTALL_TARGET", target)
        .current_dir(work)
        .creation_flags(WINDOWS_HELPER_CREATION_FLAGS)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("Could not start update helper: {e}"))?;
    Ok(())
}

#[cfg(test)]
mod tests;
