//! Signed release manifest check, core-archive download and self-update.
//!
//! Full release archives remain self-contained (including tag models). Update
//! archives (`*-core-*`) omit the large tag ONNX models; the updater preserves
//! the installed models when their hashes match the manifest, otherwise it
//! downloads the full archive. The manifest is Ed25519-signed with
//! `ASSETVAULT_UPDATE_SIGNING_KEY` in the release workflow and verified against
//! the public key below.
#[cfg(any(target_os = "macos", target_os = "linux"))]
mod exchange;
#[cfg(any(target_os = "linux", target_os = "windows"))]
mod portable;
mod recovery;
mod routing;
use super::*;
use base64::Engine as _;
use ed25519_dalek::{Signature, Verifier as _, VerifyingKey};
use serde::Deserialize;
use sha2::{Digest as _, Sha256};
use std::collections::HashMap;
use std::io::{Read, Write};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

const UPDATE_PUBLIC_KEY_HEX: &str =
    "b72e8be4251125f2a998def31de806dbd9043e97971208652ce0213fe48c70fa";
const RELEASE_BASE: &str = "https://github.com/rowlandwatkins/prismvault/releases";
const LATEST_MANIFEST: &str =
    "https://github.com/rowlandwatkins/prismvault/releases/latest/download/latest.json";
const LATEST_SIGNATURE: &str =
    "https://github.com/rowlandwatkins/prismvault/releases/latest/download/latest.json.sig";

const LEGACY_APPIMAGE_MESSAGE: &str = "AppImage releases are discontinued. Install the portable Linux tarball, .deb, or pacman package from GitHub Releases and migrate this installation manually.";

#[cfg(any(windows, all(test, target_os = "linux")))]
const MSI_MARKER: &str = "assetvault-msi.txt";
#[cfg(any(windows, all(test, target_os = "linux")))]
const MSI_UPDATE_MESSAGE: &str = "This installation is managed by Windows Installer. Run a newer PrismVault Setup.exe or MSI to update it.";

#[cfg(any(windows, all(test, target_os = "linux")))]
fn is_msi_install(target: &std::path::Path) -> bool {
    // Treat any entry at the marker path, even an unreadable one, as managed.
    match target.join(MSI_MARKER).symlink_metadata() {
        Ok(_) => true,
        Err(error) => error.kind() != std::io::ErrorKind::NotFound,
    }
}

/// Message and optional release-page button for copies that cannot self-update.
fn manual_update() -> Option<(&'static str, Option<&'static str>)> {
    if crate::edition::is_store() {
        return Some((crate::edition::STORE_UPDATES, None));
    }
    #[cfg(windows)]
    if current_install_target().is_ok_and(|target| is_msi_install(&target)) {
        return Some((MSI_UPDATE_MESSAGE, Some("Open PrismVault releases")));
    }
    std::env::var_os("APPIMAGE").is_some().then_some((
        LEGACY_APPIMAGE_MESSAGE,
        Some("Open supported Linux downloads"),
    ))
}
const USER_AGENT: &str = concat!("AssetVault/", env!("CARGO_PKG_VERSION"));

#[derive(Debug, Clone, Deserialize)]
pub(crate) struct Manifest {
    pub(crate) version: String,
    pub(crate) platforms: HashMap<String, PlatformAssets>,
    #[serde(default)]
    pub(crate) tag_models: Vec<ModelHash>,
}

#[derive(Debug, Clone, Deserialize)]
pub(crate) struct PlatformAssets {
    pub(crate) core_file: String,
    pub(crate) core_sha256: String,
    pub(crate) core_size: u64,
    pub(crate) full_file: String,
    pub(crate) full_sha256: String,
    pub(crate) full_size: u64,
}

#[derive(Debug, Clone, Deserialize)]
pub(crate) struct ModelHash {
    pub(crate) file: String,
    pub(crate) sha256: String,
}

#[derive(Debug)]
pub(crate) struct PreparedUpdate {
    pub(crate) version: String,
    receipt: recovery::Receipt,
    /// Extracted replacement app bundle or directory.
    pub(crate) staged: PathBuf,
    /// Currently installed app bundle or directory.
    pub(crate) target: PathBuf,
    #[cfg(any(target_os = "linux", target_os = "windows"))]
    packages: portable::Pair,
}

#[derive(Debug, Default)]
pub(crate) struct UpdateState {
    backup: Option<recovery::Receipt>,
    pub(crate) busy: bool,
    pub(crate) phase: String,
    pub(crate) message: String,
    pub(crate) manifest: Option<Manifest>,
    pub(crate) downloaded: u64,
    pub(crate) total: u64,
    pub(crate) prepared: Option<PreparedUpdate>,
}

impl UpdateState {
    fn error(&mut self, message: impl Into<String>) {
        self.busy = false;
        self.phase = "error".into();
        self.message = message.into();
    }
}

struct SharedProgress {
    phase: String,
    downloaded: u64,
    total: u64,
    result: Option<Result<PreparedUpdate, String>>,
}

fn hex_encode(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        out.push_str(&format!("{byte:02x}"));
    }
    out
}

fn hex_decode(hex: &str) -> Option<Vec<u8>> {
    if !hex.len().is_multiple_of(2) {
        return None;
    }
    let mut out = Vec::with_capacity(hex.len() / 2);
    for pair in hex.as_bytes().as_chunks::<2>().0 {
        let s = std::str::from_utf8(pair).ok()?;
        out.push(u8::from_str_radix(s, 16).ok()?);
    }
    Some(out)
}

fn verify_manifest(bytes: &[u8], signature_b64: &str) -> Result<(), String> {
    let key_bytes = hex_decode(UPDATE_PUBLIC_KEY_HEX)
        .ok_or_else(|| "Invalid embedded update public key".to_string())?;
    let key_bytes: [u8; 32] = key_bytes
        .try_into()
        .map_err(|_| "Invalid embedded update public key length".to_string())?;
    let key = VerifyingKey::from_bytes(&key_bytes)
        .map_err(|e| format!("Invalid update public key: {e}"))?;
    let sig_bytes = base64::engine::general_purpose::STANDARD
        .decode(signature_b64.trim())
        .map_err(|e| format!("Invalid update signature encoding: {e}"))?;
    let signature =
        Signature::from_slice(&sig_bytes).map_err(|e| format!("Invalid update signature: {e}"))?;
    key.verify(bytes, &signature)
        .map_err(|_| "Update manifest signature verification failed".to_string())
}

fn fetch_manifest_blocking() -> Result<Manifest, String> {
    let client = reqwest::blocking::Client::builder()
        .user_agent(USER_AGENT)
        .timeout(Duration::from_secs(30))
        .build()
        .map_err(|e| format!("HTTP client: {e}"))?;
    let manifest_bytes = client
        .get(LATEST_MANIFEST)
        .send()
        .and_then(|r| r.error_for_status())
        .map_err(|e| format!("Could not fetch update manifest: {e}"))?
        .bytes()
        .map_err(|e| format!("Could not read update manifest: {e}"))?;
    let signature = client
        .get(LATEST_SIGNATURE)
        .send()
        .and_then(|r| r.error_for_status())
        .map_err(|e| format!("Update manifest signature is missing: {e}"))?
        .text()
        .map_err(|e| format!("Could not read update signature: {e}"))?;
    verify_manifest(&manifest_bytes, &signature)?;
    serde_json::from_slice(&manifest_bytes).map_err(|e| format!("Invalid update manifest: {e}"))
}

fn version_parts(version: &str) -> Vec<u64> {
    version
        .trim_start_matches('v')
        .split(['.', '-'])
        .map(|part| part.parse::<u64>().unwrap_or(0))
        .collect()
}

fn newer_version(candidate: &str, current: &str) -> bool {
    let a = version_parts(candidate);
    let b = version_parts(current);
    for index in 0..a.len().max(b.len()) {
        let x = a.get(index).copied().unwrap_or(0);
        let y = b.get(index).copied().unwrap_or(0);
        if x != y {
            return x > y;
        }
    }
    false
}

const INCOMPATIBLE_UPDATE: &str =
    "No compatible in-app update. Check the full installation instructions on GitHub Releases.";

impl Manifest {
    fn compatible_assets(&self) -> Option<&PlatformAssets> {
        routing::select(
            &self.platforms,
            std::env::consts::OS,
            std::env::consts::ARCH,
        )
    }
}

fn sha256_file(path: &std::path::Path) -> Result<String, String> {
    let mut file =
        std::fs::File::open(path).map_err(|e| format!("open {}: {e}", path.display()))?;
    let mut hasher = Sha256::new();
    let mut buffer = [0u8; 128 * 1024];
    loop {
        let read = file.read(&mut buffer).map_err(|e| e.to_string())?;
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read]);
    }
    Ok(hex_encode(&hasher.finalize()))
}

fn installed_tag_models_match(manifest: &Manifest, target: &std::path::Path) -> bool {
    if manifest.tag_models.is_empty() {
        return false;
    }
    // Check the same files we will copy, not an environment override or
    // developer model directory found by the inference engine.
    #[cfg(target_os = "macos")]
    let dir = target.join("Contents/Resources/tags");
    #[cfg(not(target_os = "macos"))]
    let dir = target.join("tags");
    manifest.tag_models.iter().all(|model| {
        sha256_file(&dir.join(&model.file))
            .is_ok_and(|hash| hash.eq_ignore_ascii_case(&model.sha256))
    })
}

fn current_install_target() -> Result<PathBuf, String> {
    let exe = std::env::current_exe().map_err(|e| format!("current executable: {e}"))?;
    #[cfg(target_os = "macos")]
    {
        let mut path = exe.as_path();
        while let Some(parent) = path.parent() {
            if parent.extension().and_then(|ext| ext.to_str()) == Some("app") {
                if runs_from_download(parent) {
                    return Err(
                        "Move PrismVault to your Applications folder and open it from there, then update."
                            .into(),
                    );
                }
                return Ok(parent.to_path_buf());
            }
            path = parent;
        }
        Err("Updates can only be installed from the AssetVault.app bundle.".into())
    }
    #[cfg(not(target_os = "macos"))]
    {
        exe.parent()
            .map(|dir| dir.to_path_buf())
            .ok_or_else(|| "Could not determine the install folder.".into())
    }
}

/// macOS runs a downloaded app from a read-only copy until it is moved, and a
/// disk image is read-only too. Neither can be updated in place.
#[cfg(any(target_os = "macos", test))]
fn runs_from_download(app: &std::path::Path) -> bool {
    app.components()
        .any(|part| part.as_os_str() == "AppTranslocation")
        || app.parent().is_some_and(|folder| {
            folder.parent() == Some(std::path::Path::new("/Volumes"))
                && folder.join("Applications").is_symlink()
        })
}

fn cache_dir() -> PathBuf {
    dirs::cache_dir()
        .unwrap_or_else(std::env::temp_dir)
        .join("assetvault")
        .join("updates")
}

fn installed_marker_file() -> PathBuf {
    dirs::config_dir()
        .unwrap_or_else(std::env::temp_dir)
        .join("assetvault")
        .join("update-installed.json")
}

/// Legacy version-only markers can notify, but never authorise cleanup.
fn take_installed_marker() -> Option<String> {
    let file = installed_marker_file();
    let data = std::fs::read_to_string(&file).ok()?;
    let _ = std::fs::remove_file(&file);
    confirmed_version(&data)
}

fn confirmed_version(data: &str) -> Option<String> {
    let value: serde_json::Value = serde_json::from_str(data).ok()?;
    let expected = value
        .get("version")?
        .as_str()?
        .trim()
        .trim_start_matches('v');
    (expected == env!("CARGO_PKG_VERSION")).then(|| expected.to_owned())
}

fn set_progress(shared: &Arc<Mutex<SharedProgress>>, phase: &str, downloaded: u64, total: u64) {
    if let Ok(mut p) = shared.lock() {
        p.phase = phase.to_string();
        p.downloaded = downloaded;
        p.total = total;
    }
}

fn download_file(
    url: &str,
    destination: &PathBuf,
    expected_sha: &str,
    shared: &Arc<Mutex<SharedProgress>>,
) -> Result<(), String> {
    if let Some(parent) = destination.parent() {
        std::fs::create_dir_all(parent).map_err(|e| format!("create update folder: {e}"))?;
    }
    let client = reqwest::blocking::Client::builder()
        .user_agent(USER_AGENT)
        .timeout(Duration::from_secs(3600))
        .build()
        .map_err(|e| format!("HTTP client: {e}"))?;
    let mut response = client
        .get(url)
        .send()
        .and_then(|r| r.error_for_status())
        .map_err(|e| format!("Download failed: {e}"))?;
    let total = response.content_length().unwrap_or(0);
    let mut file =
        std::fs::File::create(destination).map_err(|e| format!("create download file: {e}"))?;
    let mut hasher = Sha256::new();
    let mut downloaded = 0u64;
    let mut buffer = [0u8; 64 * 1024];
    loop {
        let read = response
            .read(&mut buffer)
            .map_err(|e| format!("Download interrupted: {e}"))?;
        if read == 0 {
            break;
        }
        file.write_all(&buffer[..read])
            .map_err(|e| format!("write update archive: {e}"))?;
        hasher.update(&buffer[..read]);
        downloaded += read as u64;
        set_progress(shared, "downloading", downloaded, total);
    }
    file.flush().map_err(|e| e.to_string())?;
    let actual = hex_encode(&hasher.finalize());
    if !actual.eq_ignore_ascii_case(expected_sha) {
        return Err(format!(
            "Update archive checksum mismatch (expected {expected_sha}, got {actual})."
        ));
    }
    Ok(())
}

fn copy_existing_tag_models(
    from_root: &std::path::Path,
    to_root: &std::path::Path,
    manifest: &Manifest,
) -> Result<(), String> {
    std::fs::create_dir_all(to_root).map_err(|e| format!("Cannot stage tag models: {e}"))?;
    for model in &manifest.tag_models {
        let src = from_root.join(&model.file);
        let dst = to_root.join(&model.file);
        if !dst.exists() {
            std::fs::copy(&src, &dst).map_err(|e| format!("Cannot copy {}: {e}", model.file))?;
        }
        if !sha256_file(&dst)?.eq_ignore_ascii_case(&model.sha256) {
            return Err(format!(
                "Staged model differs from the manifest: {}",
                model.file
            ));
        }
    }
    Ok(())
}

#[cfg(any(target_os = "macos", target_os = "linux"))]
fn run_command(mut command: std::process::Command) -> Result<(), String> {
    let output = command.output().map_err(|e| e.to_string())?;
    if output.status.success() {
        Ok(())
    } else {
        Err(String::from_utf8_lossy(&output.stderr).trim().to_string())
    }
}

#[cfg(any(target_os = "windows", test))]
fn extract_update_zip(
    archive: &std::path::Path,
    destination: &std::path::Path,
) -> Result<(), String> {
    let file = std::fs::File::open(archive).map_err(|e| e.to_string())?;
    let mut zip = zip::ZipArchive::new(file).map_err(|e| format!("open update zip: {e}"))?;
    zip.extract(destination)
        .map_err(|e| format!("Could not extract update archive: {e}"))
}

fn stage_download(
    manifest: &Manifest,
    archive: &std::path::Path,
    #[cfg(any(target_os = "linux", target_os = "windows"))] installed: portable::Package,
    target: &std::path::Path,
    use_core: bool,
) -> Result<PreparedUpdate, String> {
    let mut builder = tempfile::Builder::new();
    builder.prefix(".assetvault-update-");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        builder.permissions(std::fs::Permissions::from_mode(0o700));
    }
    let staging = builder
        .tempdir_in(target.parent().ok_or("Invalid app location")?)
        .map_err(|e| format!("Cannot stage beside the installed app: {e}"))?;
    #[cfg(not(target_os = "macos"))]
    let extract = staging.path().join("candidate");
    #[cfg(not(target_os = "macos"))]
    std::fs::create_dir(&extract).map_err(|e| format!("create staging folder: {e}"))?;
    #[cfg(target_os = "macos")]
    {
        let extract = staging.path();
        run_command({
            let mut cmd = std::process::Command::new("ditto");
            cmd.arg("-x").arg("-k").arg(archive).arg(extract);
            cmd
        })
        .map_err(|e| format!("Could not extract update archive: {e}"))?;
        let staged_app = extract
            .read_dir()
            .ok()
            .and_then(|mut entries| {
                entries.find_map(|entry| {
                    let path = entry.ok()?.path();
                    (path.extension().and_then(|e| e.to_str()) == Some("app")).then_some(path)
                })
            })
            .ok_or("Update archive did not contain AssetVault.app")?;
        if use_core {
            copy_existing_tag_models(
                &target.join("Contents/Resources/tags"),
                &staged_app.join("Contents/Resources/tags"),
                manifest,
            )?;
        }
        run_command({
            let mut cmd = std::process::Command::new("codesign");
            cmd.args(["--verify", "--deep", "--strict"])
                .arg(&staged_app);
            cmd
        })
        .map_err(|e| format!("Staged update failed codesign verification: {e}"))?;
        let receipt = recovery::Receipt::prepare(target, &staged_app, &manifest.version)?;
        // Keep the previous app outside the disposable download cache after exchange.
        let _ = staging.keep();
        Ok(PreparedUpdate {
            receipt,
            version: manifest.version.clone(),
            staged: staged_app,
            target: target.to_path_buf(),
        })
    }
    #[cfg(target_os = "linux")]
    {
        run_command({
            let mut cmd = std::process::Command::new("tar");
            cmd.arg("-xzf").arg(archive).arg("-C").arg(&extract);
            cmd
        })
        .map_err(|e| format!("Could not extract update archive: {e}"))?;
    }
    #[cfg(target_os = "windows")]
    extract_update_zip(archive, &extract)?;
    #[cfg(any(target_os = "linux", target_os = "windows"))]
    {
        #[cfg(target_os = "linux")]
        let staged_dir = extract.join("AssetVault-linux-x86_64");
        #[cfg(target_os = "windows")]
        let staged_dir = extract;
        if use_core {
            copy_existing_tag_models(&target.join("tags"), &staged_dir.join("tags"), manifest)?;
        }
        let packages = portable::Pair::prepare(installed, target, &staged_dir)?;
        let receipt = recovery::Receipt::prepare(target, &staged_dir, &manifest.version)?;
        let _ = staging.keep();
        Ok(PreparedUpdate {
            receipt,
            packages,
            version: manifest.version.clone(),
            staged: staged_dir,
            target: target.to_path_buf(),
        })
    }
}

fn download_and_stage(
    manifest: Manifest,
    assets: PlatformAssets,
    target: PathBuf,
    shared: Arc<Mutex<SharedProgress>>,
) -> Result<PreparedUpdate, String> {
    set_progress(&shared, "preparing", 0, 0);
    #[cfg(any(target_os = "linux", target_os = "windows"))]
    let installed = portable::Package::installed(&target)?;
    let use_core = installed_tag_models_match(&manifest, &target);
    let (file, sha, size) = if use_core {
        (&assets.core_file, &assets.core_sha256, assets.core_size)
    } else {
        (&assets.full_file, &assets.full_sha256, assets.full_size)
    };
    let cache = cache_dir();
    std::fs::create_dir_all(&cache).map_err(|e| format!("Cannot create update cache: {e}"))?;
    let download =
        tempfile::tempdir_in(cache).map_err(|e| format!("Cannot stage download: {e}"))?;
    let archive = download.path().join("release.archive");
    let url = format!("{RELEASE_BASE}/download/v{}/{file}", manifest.version);
    set_progress(&shared, "downloading", 0, size);
    download_file(&url, &archive, sha, &shared)?;
    set_progress(&shared, "extracting", size, size);
    stage_download(
        &manifest,
        &archive,
        #[cfg(any(target_os = "linux", target_os = "windows"))]
        installed,
        &target,
        use_core,
    )
}

impl PhotosApp {
    pub(super) fn confirm_update(&mut self, cx: &mut Context<Self>) -> Option<String> {
        // The ZIP version may share this folder; leave its update records alone.
        if crate::edition::is_store() {
            return None;
        }
        #[cfg(windows)]
        if current_install_target().is_ok_and(|target| is_msi_install(&target)) {
            return None;
        }
        let legacy = take_installed_marker();
        let Some(launch) = recovery::launch() else {
            return legacy;
        };
        self.update.backup = Some(launch.current.clone());
        if !launch.updated {
            return legacy;
        }
        // Let the UI settle. Exiting early conservatively leaves older copies alone.
        cx.spawn(async move |_, cx| {
            cx.background_executor()
                .timer(Duration::from_secs(30))
                .await;
            cx.background_executor()
                .spawn(async move { launch.retire() })
                .await;
        })
        .detach();
        Some(env!("CARGO_PKG_VERSION").into())
    }

    pub(crate) fn check_for_updates(&mut self, cx: &mut Context<Self>) {
        if let Some((message, _)) = manual_update() {
            self.update.busy = false;
            self.update.phase = "manual".into();
            self.update.message = message.into();
            self.update.manifest = None;
            self.update.prepared = None;
            cx.spawn(async move |this, cx| {
                this.update_in(cx, |_, window, cx| {
                    window.push_notification(Notification::info(message.to_owned()), cx);
                })
                .ok();
            })
            .detach();
            cx.notify();
            return;
        }
        if self.update.busy {
            return;
        }
        self.update = UpdateState {
            backup: self.update.backup.take(),
            busy: true,
            phase: "checking".into(),
            message: "Checking for updates…".into(),
            ..Default::default()
        };
        cx.notify();
        cx.spawn(async move |this, cx| {
            let result = cx
                .background_executor()
                .spawn(async move { fetch_manifest_blocking() })
                .await;
            this.update_in(cx, |app, window, cx| {
                app.update.busy = false;
                match result {
                    Ok(manifest)
                        if newer_version(&manifest.version, env!("CARGO_PKG_VERSION"))
                            && manifest.compatible_assets().is_none() =>
                    {
                        app.update.error(INCOMPATIBLE_UPDATE);
                        window.push_notification(Notification::error(INCOMPATIBLE_UPDATE), cx);
                    }
                    Ok(manifest) => {
                        if newer_version(&manifest.version, env!("CARGO_PKG_VERSION")) {
                            app.update.phase = "available".into();
                            app.update.message = format!(
                                "PrismVault {} is available (current {}).",
                                manifest.version,
                                env!("CARGO_PKG_VERSION")
                            );
                            window.push_notification(
                                Notification::info(format!(
                                    "Update available: PrismVault {}",
                                    manifest.version
                                )),
                                cx,
                            );
                            app.update.manifest = Some(manifest);
                        } else {
                            app.update.phase = "uptodate".into();
                            app.update.message =
                                format!("PrismVault {} is up to date.", env!("CARGO_PKG_VERSION"));
                            window.push_notification(
                                Notification::success(format!(
                                    "PrismVault {} is up to date",
                                    env!("CARGO_PKG_VERSION")
                                )),
                                cx,
                            );
                        }
                    }
                    Err(error) => {
                        window.push_notification(
                            Notification::error(format!("Update check failed: {error}")),
                            cx,
                        );
                        app.update.error(error);
                    }
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    pub(crate) fn start_update_download(&mut self, cx: &mut Context<Self>) {
        if let Some((message, _)) = manual_update() {
            self.update.busy = false;
            self.update.phase = "manual".into();
            self.update.message = message.into();
            cx.notify();
            return;
        }
        if self.update.busy {
            return;
        }
        let Some(manifest) = self.update.manifest.clone() else {
            return;
        };
        let Some(assets) = manifest.compatible_assets().cloned() else {
            self.update.error(INCOMPATIBLE_UPDATE);
            cx.notify();
            return;
        };
        let target = match current_install_target() {
            Ok(target) => target,
            Err(error) => {
                self.update.error(error);
                cx.notify();
                return;
            }
        };
        let shared = Arc::new(Mutex::new(SharedProgress {
            phase: "preparing".into(),
            downloaded: 0,
            total: 0,
            result: None,
        }));
        self.update.busy = true;
        self.update.phase = "downloading".into();
        self.update.message = "Preparing update…".into();
        self.update.downloaded = 0;
        self.update.total = 0;
        self.update.prepared = None;
        cx.notify();

        let worker_shared = Arc::clone(&shared);
        std::thread::spawn(move || {
            let outcome = download_and_stage(manifest, assets, target, Arc::clone(&worker_shared));
            if let Ok(mut progress) = worker_shared.lock() {
                progress.result = Some(outcome);
            }
        });
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(200))
                    .await;
                let (phase, downloaded, total, done) = {
                    let Ok(progress) = shared.lock() else {
                        return;
                    };
                    (
                        progress.phase.clone(),
                        progress.downloaded,
                        progress.total,
                        progress.result.is_some(),
                    )
                };
                let mut result = None;
                if done
                    && let Ok(mut progress) = shared.lock()
                {
                    result = progress.result.take();
                }
                let keep_going = this
                    .update_in(cx, |app, window, cx| {
                        if let Some(result) = result {
                            app.update.busy = false;
                            match result {
                                Ok(prepared) => {
                                    app.update.phase = "ready".into();
                                    app.update.message = format!(
                                        "PrismVault {} downloaded and verified. Restart to install.",
                                        prepared.version
                                    );
                                    window.push_notification(
                                        Notification::success(format!(
                                            "Update ready: PrismVault {} — restart to install",
                                            prepared.version
                                        )),
                                        cx,
                                    );
                                    app.update.downloaded = app.update.total;
                                    app.update.prepared = Some(prepared);
                                }
                                Err(error) => {
                                    window.push_notification(
                                        Notification::error(format!("Update failed: {error}")),
                                        cx,
                                    );
                                    app.update.error(error);
                                }
                            }
                            cx.notify();
                            false
                        } else {
                            app.update.downloaded = downloaded;
                            app.update.total = total;
                            app.update.phase = phase.clone();
                            app.update.message = match phase.as_str() {
                                "preparing" => "Checking installed models…".into(),
                                "downloading" => "Downloading update…".into(),
                                "extracting" => "Extracting and verifying update…".into(),
                                other => format!("{other}…"),
                            };
                            cx.notify();
                            true
                        }
                    })
                    .unwrap_or(false);
                if !keep_going {
                    break;
                }
            }
        })
        .detach();
    }

    pub(crate) fn install_prepared_update(&mut self, cx: &mut Context<Self>) {
        let Some(prepared) = self.update.prepared.take() else {
            return;
        };
        match spawn_install_helper(&prepared) {
            Ok(()) => {
                prepared.receipt.record(&prepared.target);
                cx.quit();
            }
            Err(error) => {
                self.update.prepared = Some(prepared);
                self.update.error(error);
                cx.notify();
            }
        }
    }

    pub(super) fn update_settings_ui(&self, cx: &mut Context<Self>) -> gpui_kit::AnyElement {
        let state = &self.update;
        let version = env!("CARGO_PKG_VERSION");
        let manual = manual_update();
        let introduction = if let Some((message, _)) = manual {
            message.to_owned()
        } else {
            format!(
                "Current version v{version}. Updates are downloaded from GitHub Releases and verified with SHA-256 and a signed manifest."
            )
        };
        let mut content = v_flex().w_full().gap_2().child(
            div()
                .text_xs()
                .text_color(cx.theme().muted_foreground)
                .child(introduction),
        );
        if let Some(backup) = &state.backup {
            let backup = backup.clone();
            content = content
                .child(div().text_xs().text_color(cx.theme().muted_foreground)
                    .child(format!("Recovery · v{} retained. Quit PrismVault before restoring the previous installation.", backup.previous)))
                .child(Button::new("reveal-update-backup").small().outline()
                    .label("Show previous installation")
                    .on_click(cx.listener(move |app, _, _, cx| {
                        if current_install_target().is_ok_and(|target| backup.available(&target)) {
                            cx.reveal_path(&backup.backup);
                        } else {
                            app.update.backup = None;
                            app.update.message = "The previous installation is no longer available.".into();
                            cx.notify();
                        }
                    })));
        }
        if !state.message.is_empty() {
            content = content.child(
                div()
                    .text_xs()
                    .text_color(cx.theme().foreground)
                    .child(state.message.clone()),
            );
        }
        if state.phase == "downloading" || state.phase == "extracting" || state.phase == "preparing"
        {
            let progress = if state.total > 0 {
                format!(
                    "{} / {} ({:.0}%)",
                    format_size(state.downloaded),
                    format_size(state.total),
                    state.downloaded as f64 * 100.0 / state.total as f64
                )
            } else {
                "Preparing…".into()
            };
            content = content.child(
                div()
                    .text_xs()
                    .text_color(cx.theme().muted_foreground)
                    .child(progress),
            );
        }
        let (label, enabled, handler): (&str, bool, u8) = match state.phase.as_str() {
            "available" => ("Download update", !state.busy, 1),
            "ready" => ("Restart & Install", !state.busy, 2),
            "checking" => ("Checking…", false, 0),
            "downloading" | "extracting" | "preparing" => ("Downloading…", false, 0),
            _ => ("Check for Updates", !state.busy, 0),
        };
        if let Some((_, label)) = manual {
            content = content.children(label.map(|label| {
                Button::new("update-release-page")
                    .outline()
                    .small()
                    .label(label)
                    .on_click(cx.listener(|_, _, _, cx| cx.open_url(RELEASE_BASE)))
            }));
        } else {
            content = content.child(
                Button::new("update-action")
                    .outline()
                    .small()
                    .label(label)
                    .disabled(!enabled)
                    .on_click(cx.listener(move |app, _, _, cx| match handler {
                        1 => app.start_update_download(cx),
                        2 => app.install_prepared_update(cx),
                        _ => app.check_for_updates(cx),
                    })),
            );
        }
        content.into_any_element()
    }
}

fn spawn_install_helper(prepared: &PreparedUpdate) -> Result<(), String> {
    let pid = std::process::id();
    let target = &prepared.target;
    let staged = &prepared.staged;
    if !prepared.receipt.ready(target, staged) {
        return Err("Installation or staged update changed. Download the update again.".into());
    }
    #[cfg(target_os = "macos")]
    {
        let script = r#"while kill -0 "$1" 2>/dev/null; do sleep 0.2; done
/usr/bin/open "$2" || /usr/bin/open "$3"
"#;
        exchange::install(target, staged, || {
            std::process::Command::new("/bin/sh")
                .arg("-c")
                .arg(script)
                .arg("sh")
                .arg(pid.to_string())
                .arg(target)
                .arg(staged)
                .stdin(std::process::Stdio::null())
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::null())
                .spawn()
                .map_err(|e| format!("Could not start update helper: {e}"))?;
            Ok(())
        })
    }
    #[cfg(any(target_os = "linux", target_os = "windows"))]
    {
        prepared.packages.check(target, staged)?;
        #[cfg(windows)]
        return portable::install(pid, target, staged, &prepared.packages);
        #[cfg(target_os = "linux")]
        portable::install(pid, target, staged)
    }
    #[cfg(not(any(target_os = "macos", target_os = "linux", target_os = "windows")))]
    {
        let _ = (pid, target, staged);
        Err("Self-update is not supported on this platform.".into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_mac_download_must_be_moved_before_updating() {
        use std::path::Path;
        assert!(runs_from_download(Path::new(
            "/private/var/folders/x/AppTranslocation/ABC/d/PrismVault.app"
        )));
        assert!(!runs_from_download(Path::new("/Applications/PrismVault.app")));
        // An external drive is fine; only a disk image has the shortcut.
        assert!(!runs_from_download(Path::new(
            "/Volumes/No such drive/PrismVault.app"
        )));
    }

    #[test]
    fn store_edition_never_offers_a_download() {
        assert_eq!(
            crate::edition::as_store(manual_update),
            Some((crate::edition::STORE_UPDATES, None))
        );
    }

    #[test]
    fn notification_requires_the_running_version() {
        let running = env!("CARGO_PKG_VERSION");
        let data = serde_json::json!({"version":running}).to_string();
        assert_eq!(confirmed_version(&data).as_deref(), Some(running));
        assert!(confirmed_version(r#"{"version":"999.0.0"}"#).is_none());
        assert!(confirmed_version("invalid").is_none());
    }

    #[test]
    fn core_update_requires_a_complete_matching_model() {
        let temp = tempfile::tempdir().unwrap();
        let target = temp.path().join("staged");
        let file = temp.path().join("model.onnx");
        std::fs::write(&file, b"test").unwrap();
        let manifest = Manifest {
            version: "1".into(),
            platforms: HashMap::new(),
            tag_models: vec![ModelHash {
                file: "model.onnx".into(),
                sha256: sha256_file(&file).unwrap(),
            }],
        };
        assert!(!installed_tag_models_match(&manifest, &target));
        #[cfg(target_os = "macos")]
        let tags = target.join("Contents/Resources/tags");
        #[cfg(not(target_os = "macos"))]
        let tags = target.join("tags");
        copy_existing_tag_models(temp.path(), &tags, &manifest).unwrap();
        assert!(installed_tag_models_match(&manifest, &target));
        copy_existing_tag_models(temp.path(), &target, &manifest).unwrap();
        std::fs::write(target.join("model.onnx"), b"bad").unwrap();
        assert!(copy_existing_tag_models(temp.path(), &target, &manifest).is_err());
        std::fs::remove_file(file).unwrap();
        assert!(
            copy_existing_tag_models(temp.path(), &temp.path().join("empty"), &manifest).is_err()
        );
    }

    #[test]
    fn discontinued_appimage_message_offers_supported_linux_packages() {
        assert!(LEGACY_APPIMAGE_MESSAGE.contains("discontinued"));
        assert!(LEGACY_APPIMAGE_MESSAGE.contains("portable Linux tarball"));
        assert!(LEGACY_APPIMAGE_MESSAGE.contains(".deb"));
        assert!(LEGACY_APPIMAGE_MESSAGE.contains("pacman"));
        assert!(!LEGACY_APPIMAGE_MESSAGE.contains("latest full AppImage"));
    }

    #[test]
    fn version_comparison_handles_prerelease_and_missing_parts() {
        assert!(newer_version("0.5.0", "0.4.0"));
        assert!(!newer_version("0.4.0", "0.4.0"));
        assert!(!newer_version("0.3.9", "0.4.0"));
        assert!(newer_version("1.0.0-beta", "0.9.9"));
        assert!(newer_version("0.4.10", "0.4.9"));
    }

    #[test]
    fn published_manifest_still_verifies_and_modified_bytes_do_not() {
        // Public release assets, not a test-only verifier or signing key.
        let bytes = include_bytes!("../tests/fixtures/v0.5.2/latest.json");
        let signature = include_str!("../tests/fixtures/v0.5.2/latest.json.sig");
        verify_manifest(bytes, signature).unwrap();
        let manifest: Manifest = serde_json::from_slice(bytes).unwrap();
        assert_eq!(manifest.version, "0.5.2");
        assert_eq!(manifest.platforms.len(), 3);
        assert!(manifest.compatible_assets().is_none());
        let mut changed = bytes.to_vec();
        changed.push(b' '); // Still valid JSON, but not the signed bytes.
        assert!(verify_manifest(&changed, signature).is_err());
    }

    #[test]
    fn windows_update_zip_extracts_nested_resources_and_rejects_truncation() {
        use zip::{CompressionMethod, ZipWriter, write::SimpleFileOptions};
        let tmp = tempfile::tempdir().unwrap();
        let archive = tmp.path().join("release.zip");
        let mut zip = ZipWriter::new(std::fs::File::create(&archive).unwrap());
        let options = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
        let files = [
            "assetvault.exe",
            "tags/labels.txt",
            "faces/licenses/test.txt",
        ];
        for name in files {
            zip.start_file(name, options).unwrap();
            zip.write_all(name.as_bytes()).unwrap();
        }
        drop(zip.finish().unwrap());
        let dest = tmp.path().join("candidate");
        std::fs::create_dir(&dest).unwrap();
        extract_update_zip(&archive, &dest).unwrap();
        for name in files {
            assert_eq!(std::fs::read(dest.join(name)).unwrap(), name.as_bytes());
        }
        std::fs::write(&archive, b"PK").unwrap();
        assert!(extract_update_zip(&archive, &tmp.path().join("invalid")).is_err());
    }

    #[test]
    fn manifest_signature_verification_rejects_bad_signature() {
        let bytes = br#"{"version":"1.0.0","platforms":{},"tag_models":[]}"#;
        assert!(verify_manifest(bytes, "AAAA").is_err());
        assert!(verify_manifest(bytes, "not-base64!!").is_err());
        // Valid public key + structurally valid but wrong signature.
        let bad_sig = base64::engine::general_purpose::STANDARD.encode([0u8; 64]);
        assert!(verify_manifest(bytes, &bad_sig).is_err());
    }
}
