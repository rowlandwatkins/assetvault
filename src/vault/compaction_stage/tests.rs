use super::*;

#[test]
fn late_target_substitution_is_restored_not_deleted() {
    let root = tempfile::tempdir().unwrap();
    let path = root.path().join("test.pvlib");
    let moved = root.path().join("moved.pvlib");
    fs::write(&path, b"vault").unwrap();
    let source = File::open(&path).unwrap();
    let (mut stage, replacement) = Stage::new(&path).unwrap();
    check_file(&path, &source).unwrap();
    fs::rename(&path, &moved).unwrap();
    fs::write(&path, b"personal").unwrap();
    // Exercise the actual publication primitive after the last path check.
    assert!(stage.publish(&source, &replacement).is_err());
    drop(stage);
    assert_eq!(fs::read(&path).unwrap(), b"personal");
    assert_eq!(fs::read(&moved).unwrap(), b"vault");
}

#[test]
fn unknown_scratch_contents_are_not_cleaned_up() {
    let root = tempfile::tempdir().unwrap();
    let path = root.path().join("test.pvlib");
    fs::write(&path, b"vault").unwrap();
    let source = File::open(&path).unwrap();
    let (stage, replacement) = Stage::new(&path).unwrap();
    let scratch = stage.scratch.clone();
    fs::rename(&scratch, root.path().join("moved")).unwrap();
    fs::write(&scratch, b"personal").unwrap();
    assert!(stage.install(&source, &replacement).is_err());
    assert_eq!(fs::read(scratch).unwrap(), b"personal");
    assert_eq!(fs::read(path).unwrap(), b"vault");
}

#[test]
fn replaced_staging_directory_is_not_removed() {
    let root = tempfile::tempdir().unwrap();
    let path = root.path().join("test.pvlib");
    fs::write(&path, b"vault").unwrap();
    let source = File::open(&path).unwrap();
    let (stage, replacement) = Stage::new(&path).unwrap();
    let scratch = stage.scratch.clone();
    let moved = root.path().join("moved");
    if let Err(e) = fs::rename(&stage.dir, &moved) {
        // Some Windows filesystems pin a folder with an open child.
        assert!(cfg!(windows) && e.kind() == io::ErrorKind::PermissionDenied);
        return;
    }
    fs::create_dir(&stage.dir).unwrap();
    fs::write(&scratch, b"personal").unwrap();
    assert!(stage.install(&source, &replacement).is_err());
    assert_eq!(fs::read(scratch).unwrap(), b"personal");
    assert_eq!(fs::read(path).unwrap(), b"vault");
    assert!(moved.join("replacement").is_file());
}

#[cfg(unix)]
#[test]
fn symlink_back_to_original_is_not_a_publication_target() {
    let root = tempfile::tempdir().unwrap();
    let path = root.path().join("test.pvlib");
    let alias = root.path().join("alias.pvlib");
    fs::write(&path, b"vault").unwrap();
    std::os::unix::fs::symlink(&path, &alias).unwrap();
    assert!(check_file(&alias, &File::open(&path).unwrap()).is_err());
}
