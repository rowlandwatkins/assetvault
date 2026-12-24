use super::*;
use crate::vault::{Library, crypto::KdfParams};
use std::fs;

fn library(path: &Path, padded: bool) -> Library {
    Library::create_with(
        path,
        "test",
        KdfParams {
            m_cost: 8,
            t_cost: 1,
            ..Default::default()
        },
        padded,
    )
    .unwrap()
}

#[test]
fn background_import_keeps_reader_live_and_reopens_with_thumbnail() {
    for padded in [false, true] {
        let dir = tempfile::tempdir().unwrap();
        let vault = dir.path().join("test.pvlib");
        let photo = dir.path().join("test.png");
        image::RgbImage::from_pixel(16, 12, image::Rgb([10, 60, 200]))
            .save(&photo)
            .unwrap();
        let original = fs::read(&photo).unwrap();
        let mut lib = library(&vault, padded);
        let old = lib.add("previous", 1, b"original").unwrap();
        let reader = lib.reader().unwrap();
        let mut writer = lib.import_writer().unwrap();
        let source = photo.clone();
        let (writer, item, counts) = std::thread::spawn(move || {
            let mut counts = Counts::default();
            let cancel = AtomicBool::new(false);
            let item = import_one(&mut writer, &source, &cancel, &mut counts).unwrap();
            assert!(import_one(&mut writer, &source, &cancel, &mut counts).is_none());
            assert!(
                import_one(
                    &mut writer,
                    &source.with_extension("missing"),
                    &cancel,
                    &mut counts
                )
                .is_none()
            );
            (writer, item, counts)
        })
        .join()
        .unwrap();
        assert_eq!(
            (counts.added, counts.duplicates, counts.unreadable),
            (1, 1, 1)
        );
        assert_eq!(counts.state(false), MlState::Partial);
        assert!(!counts.detail(3).contains("test.png"));
        lib.accept_import(&reader, item);
        let id = lib.entries()[1].id;
        assert_eq!(reader.bytes(&old).unwrap(), b"original");
        assert_eq!(reader.bytes(&id).unwrap(), original);
        let thumb = reader.thumbnail_bytes(&id).unwrap();
        assert!(image::load_from_memory(&thumb).is_ok());
        drop(writer);
        drop(lib);
        let reopened = Library::unlock(&vault, "test").unwrap();
        assert_eq!(reopened.len(), 2);
        assert_eq!(reopened.blob(&id).unwrap(), original);
        assert_eq!(
            reopened.reader().unwrap().thumbnail_bytes(&id).unwrap(),
            thumb
        );
        assert_eq!(fs::read(&photo).unwrap(), original);
    }
}

#[test]
fn batch_progress_tracks_completed_and_newly_added_paths() {
    let cancel = Arc::new(AtomicBool::new(false));
    let mut batch = Batch {
        pending: VecDeque::from([PathBuf::from("second")]),
        cancel,
        processed: 0,
        total: 2,
    };
    batch.record_progress(1, 2);
    assert_eq!(batch.processed, 1);
    assert_eq!(batch.total, 2);
    batch.extend(vec![PathBuf::from("third")]);
    assert_eq!(batch.total, 3);
    batch.pending.pop_front();
    batch.record_progress(2, 3);
    assert_eq!(batch.processed, 2);
    assert_eq!(batch.total, 3);
}

#[test]
fn cancellation_retains_only_committed_items_and_releases_pending_paths() {
    let dir = tempfile::tempdir().unwrap();
    let vault = dir.path().join("test.pvlib");
    let mut lib = library(&vault, false);
    let mut writer = lib.import_writer().unwrap();
    let cancel = Arc::new(AtomicBool::new(false));
    let batch = Batch {
        pending: VecDeque::from([dir.path().join("pending")]),
        cancel: cancel.clone(),
        processed: 0,
        total: 1,
    };
    let first = writer
        .import("first".into(), 0, b"one".to_vec(), |_| None, &cancel)
        .unwrap()
        .unwrap();
    let reader = lib.reader().unwrap();
    lib.accept_import(&reader, first);
    assert!(
        writer
            .import(
                "second".into(),
                0,
                b"two".to_vec(),
                |_| {
                    drop(batch);
                    None
                },
                &cancel
            )
            .unwrap()
            .is_none()
    );
    assert!(cancel.load(Relaxed));
    assert!(matches!(read_source(&vault, &cancel), Err(Skip::Cancelled)));
    drop(writer);
    drop(lib);
    let reopened = Library::unlock(&vault, "test").unwrap();
    assert_eq!(reopened.len(), 1);
    assert_eq!(reopened.entries()[0].name, "first");
}

#[test]
fn compaction_waits_for_committed_import_before_rewriting() {
    let dir = tempfile::tempdir().unwrap();
    let vault = dir.path().join("pending.pvlib");
    let mut lib = library(&vault, true);
    let reader = lib.reader().unwrap();
    let mut writer = lib.import_writer().unwrap();
    let item = writer
        .import(
            "pending".into(),
            1,
            b"original".to_vec(),
            |_| Some(b"preview".to_vec()),
            &AtomicBool::new(false),
        )
        .unwrap()
        .unwrap();
    let before = fs::read(&vault).unwrap();
    assert!(
        matches!(lib.compact(), Err(vault::LibraryError::Io(e)) if e.kind() == std::io::ErrorKind::WouldBlock)
    );
    assert_eq!(fs::read(&vault).unwrap(), before);
    assert!(lib.is_empty());
    lib.accept_import(&reader, item);
    let id = lib.entries()[0].id;
    lib.compact().unwrap();
    drop(writer);
    drop(lib);
    let reopened = Library::unlock(&vault, "test").unwrap();
    assert_eq!(reopened.blob(&id).unwrap(), b"original");
    assert_eq!(
        reopened.reader().unwrap().thumbnail_bytes(&id).unwrap(),
        b"preview"
    );
    assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
}

#[test]
fn compaction_refuses_a_second_vault_at_the_original_path() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("vault.pvlib");
    let moved = dir.path().join("moved.pvlib");
    let mut lib = library(&path, false);
    let id = lib.add("first", 1, b"first").unwrap();
    let before = fs::read(&path).unwrap();
    fs::rename(&path, &moved).unwrap();
    assert!(lib.compact().is_err());
    assert!(!path.exists());
    let mut other = library(&path, false);
    other.add("second", 2, b"second").unwrap();
    drop(other);
    let second = fs::read(&path).unwrap();
    assert!(lib.compact().is_err());
    assert_eq!(fs::read(&path).unwrap(), second);
    assert_eq!(fs::read(&moved).unwrap(), before);
    assert_eq!(lib.blob(&id).unwrap(), b"first");
}

#[test]
fn existing_content_and_stale_writers_do_not_append() {
    let dir = tempfile::tempdir().unwrap();
    let vault = dir.path().join("test.pvlib");
    let mut lib = library(&vault, false);
    lib.add("first", 0, b"original").unwrap();
    let mut writer = lib.import_writer().unwrap();
    let cancel = AtomicBool::new(false);
    let len = lib.file_len();
    assert!(
        writer
            .import(
                "duplicate".into(),
                0,
                b"original".to_vec(),
                |_| panic!(),
                &cancel
            )
            .unwrap()
            .is_none()
    );
    assert_eq!(lib.file_len(), len);
    lib.compact().unwrap();
    assert!(matches!(
        writer.import("new".into(), 0, b"new".to_vec(), |_| None, &cancel),
        Err(vault::LibraryError::StaleWriter)
    ));
    assert_eq!(lib.len(), 1);
}

#[test]
fn outcomes_distinguish_failed_partial_cancelled_and_duplicate_only_batches() {
    let mut counts = Counts {
        duplicates: 2,
        ..Default::default()
    };
    assert_eq!(counts.state(false), MlState::Completed);
    counts.oversized = 1;
    assert_eq!(counts.state(false), MlState::Failed);
    counts.added = 1;
    assert_eq!(counts.state(false), MlState::Partial);
    assert_eq!(counts.state(true), MlState::Cancelled);
    counts.write_error = true;
    assert_eq!(counts.state(true), MlState::Partial);
    assert!(counts.detail(10).contains("Write failed"));
}

#[test]
fn input_limits_are_checked_before_reading_the_file() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("large.png");
    fs::File::create(&file)
        .unwrap()
        .set_len(MAX_ORIGINAL + 1)
        .unwrap();
    let cancel = AtomicBool::new(false);
    assert!(matches!(read_source(&file, &cancel), Err(Skip::Oversized)));
    assert!(matches!(
        read_source(dir.path(), &cancel),
        Err(Skip::Unreadable)
    ));
    #[cfg(unix)]
    {
        let alias = dir.path().join("alias.png");
        std::os::unix::fs::symlink(&file, &alias).unwrap();
        assert!(matches!(
            read_source(&alias, &cancel),
            Err(Skip::Unreadable)
        ));
    }
}
