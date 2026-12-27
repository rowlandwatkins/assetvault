use super::*;

#[cfg(windows)]
fn helper_output(command: &mut std::process::Command, scenario: &str) -> std::process::Output {
    use std::os::windows::process::CommandExt;
    let mut child = command
        .creation_flags(WINDOWS_HELPER_CREATION_FLAGS)
        .spawn()
        .unwrap();
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
    loop {
        if child.try_wait().unwrap().is_some() {
            return child.wait_with_output().unwrap();
        }
        if std::time::Instant::now() >= deadline {
            let _ = child.kill();
            let _ = child.wait();
            panic!("{scenario}: PowerShell helper timed out");
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
}

fn windows(root: &Path, content: &str, split: bool) {
    fixture(root, content, WINDOWS);
    if split {
        for name in PLAYBACK.lines() {
            fs::write(root.join(name), content).unwrap();
        }
    }
}

fn installed(root: &Path) -> Package {
    Package::inspect(root, false, true).unwrap()
}

#[test]
fn windows_layout_transitions_and_core_restoration() {
    for (old_split, new_split) in [(false, false), (false, true), (true, true), (true, false)] {
        let tmp = tempfile::tempdir().unwrap();
        let target = tmp.path().join("app");
        let staged = tmp.path().join("candidate");
        windows(&target, "old", old_split);
        windows(&staged, "new", new_split);
        if !old_split {
            fs::remove_file(target.join(NOTICES)).unwrap();
        }
        let prepare = || Pair::prepare(installed(&target), &target, &staged);
        let allowed = !old_split || new_split;
        assert_eq!(prepare().is_ok(), allowed);
        for model in MODELS {
            fs::remove_file(staged.join(model)).unwrap();
        }
        for model in MODELS {
            assert!(prepare().is_err());
            fs::copy(target.join(model), staged.join(model)).unwrap();
        }
        assert_eq!(prepare().is_ok(), allowed);
        if allowed {
            let pair = prepare().unwrap();
            pair.check(&target, &staged).unwrap();
            fs::write(staged.join("libmpv-2.dll"), "changed").unwrap();
            assert!(pair.check(&target, &staged).is_err());
        }
    }
}

#[test]
fn windows_split_zip_requires_verified_core_models() {
    use crate::update::{
        Manifest, ModelHash, copy_existing_tag_models, extract_update_zip, sha256_file,
    };
    use std::io::Write;
    use zip::{ZipWriter, write::SimpleFileOptions};

    let tmp = tempfile::tempdir().unwrap();
    let target = tmp.path().join("old");
    let source = tmp.path().join("new");
    let staged = tmp.path().join("staged");
    windows(&target, "old", false);
    windows(&source, "new", true);
    let manifest = Manifest {
        version: "2".into(),
        platforms: Default::default(),
        tag_models: MODELS
            .iter()
            .map(|path| ModelHash {
                file: path.strip_prefix("tags/").unwrap().to_owned(),
                sha256: sha256_file(&target.join(path)).unwrap(),
            })
            .collect(),
    };
    let archive = tmp.path().join("core.zip");
    let mut zip = ZipWriter::new(fs::File::create(&archive).unwrap());
    for path in installed(&source).files.keys() {
        let name = path.to_str().unwrap().replace('\\', "/");
        if !MODELS.contains(&name.as_str()) {
            zip.start_file(name, SimpleFileOptions::default()).unwrap();
            zip.write_all(b"new").unwrap();
        }
    }
    drop(zip.finish().unwrap());
    fs::create_dir(&staged).unwrap();
    extract_update_zip(&archive, &staged).unwrap();
    assert!(Pair::prepare(installed(&target), &target, &staged).is_err());
    let restore =
        || copy_existing_tag_models(&target.join("tags"), &staged.join("tags"), &manifest);
    fs::write(staged.join(MODELS[0]), b"wrong").unwrap();
    assert!(restore().is_err());
    fs::remove_file(staged.join(MODELS[0])).unwrap();
    restore().unwrap();
    let pair = Pair::prepare(installed(&target), &target, &staged).unwrap();
    pair.check(&target, &staged).unwrap();
    assert_eq!(fs::read(staged.join(MODELS[0])).unwrap(), b"old");
    assert_eq!(fs::read(staged.join("avcodec-63.dll")).unwrap(), b"new");
}

#[test]
fn windows_runtime_is_all_or_nothing() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("app");
    windows(&root, "test", true);
    assert_eq!(installed(&root).files.len(), 35);
    for dll in PLAYBACK.lines() {
        let path = root.join(dll);
        fs::remove_file(&path).unwrap();
        assert!(Package::inspect(&root, false, true).is_err(), "{dll}");
        assert!(Package::inspect(&root, true, true).is_err(), "{dll}");
        fs::write(&path, "").unwrap();
        assert!(Package::inspect(&root, true, true).is_err());
        fs::write(path, "test").unwrap();
    }
    for extra in ["unrelated.dll", "faces/other.dll", "personal.pvlib"] {
        let path = root.join(extra);
        fs::write(&path, "private").unwrap();
        assert!(Package::inspect(&root, false, true).is_err());
        assert_eq!(fs::read(&path).unwrap(), b"private");
        fs::remove_file(path).unwrap();
    }
    fs::remove_file(root.join(NOTICES)).unwrap();
    assert!(Package::inspect(&root, false, true).is_err());
}

#[cfg(windows)]
struct AclGuard(PathBuf);

#[cfg(windows)]
impl AclGuard {
    fn deny_write(path: &Path) -> Self {
        let output = std::process::Command::new("icacls")
            .arg(path)
            .args(["/inheritance:r", "/deny", "*S-1-1-0:(W)"])
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "icacls deny failed: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        Self(path.to_path_buf())
    }
}

#[cfg(windows)]
impl Drop for AclGuard {
    fn drop(&mut self) {
        // Restore inheritance before tempfile attempts to remove the tree.
        eprintln!("helper ACL reset start: {}", self.0.display());
        let _ = std::process::Command::new("icacls")
            .arg(&self.0)
            .arg("/reset")
            .status();
        eprintln!("helper ACL reset done: {}", self.0.display());
    }
}

#[test]
#[cfg_attr(
    not(windows),
    ignore = "requires PowerShell; set AV_TEST_PWSH to run on Linux"
)]
fn helper_rechecks_and_recovers_windows_packages() {
    let shell = std::env::var_os("AV_TEST_PWSH").unwrap_or_else(|| "powershell.exe".into());
    for scenario in [
        "legacy",
        "upgrade",
        "repeat",
        "missing",
        "extra",
        "nested",
        "blocked",
        "second",
        "launch",
        "locked",
        "junction",
        "restricted",
        "running",
    ] {
        #[cfg(not(windows))]
        if matches!(scenario, "locked" | "junction" | "restricted" | "running") {
            eprintln!("helper scenario skip (native Windows only): {scenario}");
            continue;
        }
        eprintln!("helper scenario start: {scenario}");
        let tmp = tempfile::tempdir().unwrap();
        let target = tmp.path().join("app ' & [test]");
        let source = tmp.path().join("candidate");
        let backup = tmp.path().join("previous");
        let launches = tmp.path().join("launched");
        windows(&target, "old", scenario == "repeat");
        if scenario != "repeat" {
            fs::remove_file(target.join(NOTICES)).unwrap();
        }
        windows(&source, "new", scenario != "legacy");
        let pair = Pair::prepare(installed(&target), &target, &source).unwrap();
        let mut script = include_str!("../../portable.ps1").to_owned();
        // Interfere only after Rust has approved both packages.
        match scenario {
            "missing" => fs::remove_file(source.join("avutil-61.dll")).unwrap(),
            "extra" => fs::write(target.join("extra.dll"), "private").unwrap(),
            "nested" => fs::write(source.join("tags/labels.bin"), "altered").unwrap(),
            "blocked" | "second" => {
                let action = if scenario == "blocked" {
                    "[IO.File]::WriteAllText($target, 'private')"
                } else {
                    "throw 'second move failed'"
                };
                let publish = "[IO.Directory]::Move($source, $target)";
                assert!(script.contains(publish));
                script = script.replace(publish, &format!("{action}\n    {publish}"));
            }
            _ => {}
        }

        #[cfg(windows)]
        let _locked_file = if scenario == "locked" {
            use std::os::windows::fs::OpenOptionsExt;
            Some(
                fs::OpenOptions::new()
                    .read(true)
                    .share_mode(0)
                    .open(source.join("assetvault.exe"))
                    .unwrap(),
            )
        } else {
            None
        };

        #[cfg(windows)]
        eprintln!("helper scenario lock-ready: {scenario}");
        #[cfg(windows)]
        if scenario == "junction" {
            let actual = tmp.path().join("actual-tags");
            fs::rename(source.join("tags"), &actual).unwrap();
            let link = source.join("tags");
            let output = std::process::Command::new("powershell.exe")
                .args(["-NoProfile", "-NonInteractive", "-Command"])
                .arg(format!(
                    "New-Item -ItemType Junction -Path '{}' -Target '{}'",
                    link.display(),
                    actual.display()
                ))
                .output()
                .unwrap();
            assert!(
                output.status.success(),
                "New-Item Junction failed: {}",
                String::from_utf8_lossy(&output.stderr)
            );
        }

        #[cfg(windows)]
        eprintln!("helper scenario junction-ready: {scenario}");
        #[cfg(windows)]
        let (source, _acl) = if scenario == "restricted" {
            let parent = tmp.path().join("restricted");
            fs::create_dir(&parent).unwrap();
            let moved = parent.join("candidate");
            fs::rename(&source, &moved).unwrap();
            (moved, Some(AclGuard::deny_write(&parent)))
        } else {
            (source, None)
        };

        let script = format!(
            "{}\n{}",
            r#"function Start-Process($FilePath, $WorkingDirectory, $ErrorAction) {
            $version = [IO.File]::ReadAllText($FilePath)
            if ($env:SCENARIO -eq 'launch' -and $version -eq 'new') { throw 'launch failure' }
            [IO.File]::WriteAllText($env:LAUNCHES, $version)
        }"#,
            script
        );

        #[cfg(windows)]
        eprintln!("helper scenario acl-ready: {scenario}");
        #[cfg(windows)]
        let (owner_pid, owner) = if scenario == "running" {
            let child = std::process::Command::new("cmd")
                .arg("/C")
                .arg("ping -n 3 127.0.0.1 >NUL")
                .spawn()
                .unwrap();
            (child.id(), Some(child))
        } else {
            (2147483647, None)
        };
        #[cfg(not(windows))]
        let owner_pid = 2147483647;
        #[cfg(windows)]
        let started = std::time::Instant::now();
        eprintln!("helper scenario command: {scenario}");
        let mut command = std::process::Command::new(&shell);
        command
            .args(["-NoProfile", "-NonInteractive", "-Command", &script])
            .env("AV_INSTALL_PID", owner_pid.to_string())
            .env("AV_INSTALL_SOURCE", &source)
            .env("AV_INSTALL_TARGET", &target)
            .env("AV_INSTALL_OLD", pair.installed.helper_inventory().unwrap())
            .env("AV_INSTALL_NEW", pair.candidate.helper_inventory().unwrap())
            .env("SCENARIO", scenario)
            .env("LAUNCHES", &launches);
        #[cfg(windows)]
        let output = helper_output(&mut command, scenario);
        #[cfg(not(windows))]
        let output = command.output().unwrap();
        #[cfg(windows)]
        if let Some(mut child) = owner {
            child.wait().unwrap();
        }
        #[cfg(windows)]
        if scenario == "running" {
            assert!(started.elapsed() >= std::time::Duration::from_secs(1));
        }
        #[cfg(windows)]
        drop(_locked_file);

        let success = matches!(scenario, "legacy" | "upgrade" | "repeat" | "running");
        assert_eq!(
            output.status.success(),
            success,
            "{scenario}: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        if scenario == "blocked" {
            assert_eq!(fs::read(&target).unwrap(), b"private");
        }
        let retained = if success || scenario == "blocked" {
            &backup
        } else {
            &target
        };
        pair.installed.check(retained).unwrap_or_else(|err| {
            if scenario != "extra" {
                panic!("{scenario}: {err}")
            }
            assert_eq!(fs::read(target.join("extra.dll")).unwrap(), b"private");
        });
        let candidate = if success { &target } else { &source };
        assert_eq!(fs::read(candidate.join("assetvault.exe")).unwrap(), b"new");
        match scenario {
            "junction" | "restricted" => assert!(!launches.exists()),
            "locked" => {
                assert_eq!(fs::read(&launches).unwrap(), b"old");
            }
            _ if success || matches!(scenario, "second" | "launch") => {
                assert_eq!(
                    fs::read(&launches).unwrap(),
                    if success { b"new" } else { b"old" }
                );
            }
            _ => assert!(!launches.exists()),
        }
    }
}
