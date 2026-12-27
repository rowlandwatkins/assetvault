use super::*;

const PLATFORM: &[&str] = if cfg!(windows) { WINDOWS } else { LINUX };

fn package(root: &Path, content: &str) {
    fixture(root, content, PLATFORM);
}

fn fixture(root: &Path, content: &str, platform: &[&str]) {
    for file in platform
        .iter()
        .chain(COMMON)
        .chain(MODELS)
        .chain([&NOTICES, &SOURCE_OFFER])
    {
        let path = root.join(file);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, content).unwrap();
    }
    #[cfg(target_os = "linux")]
    if platform == LINUX {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(root.join("assetvault"), fs::Permissions::from_mode(0o755)).unwrap();
    }
}

#[test]
fn refuses_msi_owned_windows_folders_without_blocking_a_portable_copy() {
    use super::super::{MSI_MARKER, MSI_UPDATE_MESSAGE};

    let tmp = tempfile::tempdir().unwrap();
    let target = tmp.path().join("installed");
    let portable = tmp.path().join("portable");
    fixture(&target, "before", WINDOWS);
    fixture(&portable, "before", WINDOWS);
    let inspected = Package::inspect(&target, false, true).unwrap();
    let marker = target.join(MSI_MARKER);
    fs::write(&marker, "Windows Installer ownership").unwrap();
    assert_eq!(
        Package::inspect(&target, false, true).unwrap_err(),
        MSI_UPDATE_MESSAGE
    );
    assert_eq!(inspected.check(&target).unwrap_err(), MSI_UPDATE_MESSAGE);
    assert!(Package::inspect(&portable, false, true).is_ok());
}

#[test]
fn upgrades_legacy_and_current_packages_but_requires_staged_notices() {
    let tmp = tempfile::tempdir().unwrap();
    let target = tmp.path().join("old");
    let staged = tmp.path().join("new");
    package(&target, "old");
    package(&staged, "new");
    let prepare = || Pair::prepare(Package::installed(&target).unwrap(), &target, &staged);
    let current = prepare().unwrap();
    fs::remove_file(target.join(NOTICES)).unwrap();
    assert!(current.check(&target, &staged).is_err());
    let legacy = prepare().unwrap();
    fs::remove_file(staged.join(NOTICES)).unwrap();
    assert!(legacy.check(&target, &staged).is_err());
    assert!(prepare().is_err());
    fs::write(staged.join(NOTICES), "").unwrap();
    assert!(prepare().is_err());
    fs::write(staged.join(NOTICES), "notices").unwrap();
    fs::write(staged.join("personal.txt"), "private").unwrap();
    assert!(prepare().is_err());
}

#[test]
fn source_offer_is_optional_for_candidates_and_legacy_installs() {
    let tmp = tempfile::tempdir().unwrap();
    let target = tmp.path().join("old");
    let staged = tmp.path().join("new");
    package(&target, "old");
    package(&staged, "new");
    fs::remove_file(target.join(SOURCE_OFFER)).unwrap();
    let installed = Package::installed(&target).unwrap();
    fs::remove_file(staged.join(SOURCE_OFFER)).unwrap();
    let pair = Pair::prepare(installed, &target, &staged).unwrap();
    pair.check(&target, &staged).unwrap();
    fs::write(staged.join(SOURCE_OFFER), "source information").unwrap();
    let pair = Pair::prepare(Package::installed(&target).unwrap(), &target, &staged).unwrap();
    pair.check(&target, &staged).unwrap();
}

#[test]
fn refuses_shared_folder_and_unexpected_nested_files() {
    let tmp = tempfile::tempdir().unwrap();
    let target = tmp.path().join("Downloads");
    package(&target, "before");
    let installed = Package::installed(&target).unwrap();
    for name in ["personal.pvlib", "tags/my-data", "faces/licenses/notes"] {
        let unrelated = target.join(name);
        fs::write(&unrelated, "private").unwrap();
        assert!(installed.check(&target).is_err());
        assert_eq!(fs::read_to_string(&unrelated).unwrap(), "private");
        fs::remove_file(unrelated).unwrap();
    }
}

#[test]
fn requires_complete_replacement_and_rechecks_both_trees() {
    let tmp = tempfile::tempdir().unwrap();
    let target = tmp.path().join("app");
    let staged = tmp.path().join("new");
    package(&target, "old");
    package(&staged, "new");
    fs::remove_file(target.join(MODELS[0])).unwrap();
    fs::remove_file(staged.join(MODELS[0])).unwrap();
    let prepare = || Pair::prepare(Package::installed(&target).unwrap(), &target, &staged);
    assert!(prepare().is_err());
    fs::write(staged.join(MODELS[0]), "restored").unwrap();
    let pair = prepare().unwrap();
    pair.check(&target, &staged).unwrap();
    fs::write(staged.join(PLATFORM[0]), "changed").unwrap();
    assert!(pair.check(&target, &staged).is_err());
    let pair = prepare().unwrap();
    fs::rename(&target, tmp.path().join("moved")).unwrap();
    package(&target, "old");
    assert!(pair.check(&target, &staged).is_err());
}

#[cfg(target_os = "linux")]
#[test]
fn refuses_redirected_resources_and_non_executable_candidates() {
    let tmp = tempfile::tempdir().unwrap();
    let target = tmp.path().join("app");
    package(&target, "old");
    let file = target.join(PLATFORM[0]);
    fs::remove_file(&file).unwrap();
    fs::write(&file, "not executable").unwrap();
    assert!(Package::installed(&target).is_err());
    package(&target, "old");
    fs::rename(target.join("tags"), tmp.path().join("tags")).unwrap();
    std::os::unix::fs::symlink(tmp.path().join("tags"), target.join("tags")).unwrap();
    assert!(Package::installed(&target).is_err());
}

#[cfg(target_os = "linux")]
#[test]
fn stages_real_tar_and_exchanges_whole_portable_installation() {
    use super::super::{Manifest, ModelHash, sha256_file, stage_download};
    let tmp = tempfile::tempdir().unwrap();
    let target = tmp.path().join("test app");
    let source = tmp.path().join("AssetVault-linux-x86_64");
    let archive = tmp.path().join("release.archive");
    package(&target, "old");
    package(&source, "new");
    let mut manifest = Manifest {
        version: "2".into(),
        platforms: Default::default(),
        tag_models: vec![],
    };
    for name in MODELS {
        fs::remove_file(source.join(name)).unwrap();
        manifest.tag_models.push(ModelHash {
            file: name.strip_prefix("tags/").unwrap().into(),
            sha256: sha256_file(&target.join(name)).unwrap(),
        });
    }
    assert!(
        std::process::Command::new("tar")
            .arg("-czf")
            .arg(&archive)
            .arg("-C")
            .arg(tmp.path())
            .arg(source.file_name().unwrap())
            .status()
            .unwrap()
            .success()
    );
    let prepared = stage_download(
        &manifest,
        &archive,
        Package::installed(&target).unwrap(),
        &target,
        true,
    )
    .unwrap();
    prepared.packages.check(&target, &prepared.staged).unwrap();
    assert_eq!(fs::read(target.join("assetvault")).unwrap(), b"old");
    super::super::exchange::install(&target, &prepared.staged, || Ok(())).unwrap();
    assert_eq!(fs::read(target.join("assetvault")).unwrap(), b"new");
    assert_eq!(fs::read(target.join("libonnxruntime.so")).unwrap(), b"new");
    assert_eq!(fs::read(target.join(MODELS[0])).unwrap(), b"old");
    assert_eq!(
        fs::read(prepared.staged.join("assetvault")).unwrap(),
        b"old"
    );
    assert!(prepared.packages.check(&target, &prepared.staged).is_err());
}

#[cfg(target_os = "linux")]
#[test]
fn relaunch_handles_spaces_and_falls_back_on_exec_failure() {
    let tmp = tempfile::tempdir().unwrap();
    let target = tmp.path().join("app ' & test");
    let backup = tmp.path().join("previous app");
    package(&target, "#!/bin/sh\necho new > launched\n");
    package(&backup, "#!/bin/sh\necho old > launched\n");
    let mut owner = std::process::Command::new("/bin/true").spawn().unwrap();
    let pid = owner.id();
    owner.wait().unwrap();
    assert!(
        relaunch(pid, &target, &backup)
            .unwrap()
            .wait()
            .unwrap()
            .success()
    );
    assert!(target.join("launched").exists());
    assert!(!backup.join("launched").exists());
    fs::remove_file(target.join("assetvault")).unwrap();
    assert!(
        relaunch(pid, &target, &backup)
            .unwrap()
            .wait()
            .unwrap()
            .success()
    );
    assert!(backup.join("launched").exists());
}

mod windows;
