use super::*;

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
    assert_eq!(installed(&root).files.len(), 34);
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

#[test]
#[cfg_attr(
    not(windows),
    ignore = "requires PowerShell; set AV_TEST_PWSH to run on Linux"
)]
fn helper_rechecks_and_recovers_windows_packages() {
    let shell = std::env::var_os("AV_TEST_PWSH").unwrap_or_else(|| "powershell.exe".into());
    for scenario in [
        "legacy", "upgrade", "repeat", "missing", "extra", "nested", "blocked", "second", "launch",
    ] {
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
        let script = format!(
            "{}\n{}",
            r#"function Start-Process($FilePath, $WorkingDirectory, $ErrorAction) {
            $version = [IO.File]::ReadAllText($FilePath)
            if ($env:SCENARIO -eq 'launch' -and $version -eq 'new') { throw 'launch failure' }
            [IO.File]::WriteAllText($env:LAUNCHES, $version)
        }"#,
            script
        );
        let output = std::process::Command::new(&shell)
            .args(["-NoProfile", "-NonInteractive", "-Command", &script])
            .env("AV_INSTALL_PID", "2147483647")
            .env("AV_INSTALL_SOURCE", &source)
            .env("AV_INSTALL_TARGET", &target)
            .env("AV_INSTALL_OLD", pair.installed.helper_inventory().unwrap())
            .env("AV_INSTALL_NEW", pair.candidate.helper_inventory().unwrap())
            .env("SCENARIO", scenario)
            .env("LAUNCHES", &launches)
            .output()
            .unwrap();
        let success = matches!(scenario, "legacy" | "upgrade" | "repeat");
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
        if success || matches!(scenario, "second" | "launch") {
            assert_eq!(
                fs::read(&launches).unwrap(),
                if success { b"new" } else { b"old" }
            );
        } else {
            assert!(!launches.exists());
        }
    }
}
