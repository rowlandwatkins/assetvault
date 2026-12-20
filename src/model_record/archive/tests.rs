use super::*;
use crate::ai_search::{Site, parse_models};
use serde_json::json;
use std::fs;

fn review(folder: &Path) -> Review {
    let file = |name: &str| json!({"type":"Model","name":name,"metadata":{"format":"SafeTensor"},"sizeKB":3./1024.,"hashes":{"SHA256":"BA7816BF8F01CFEA414140DE5DAE2223B00361A396177A9CB410FF61F20015AD"},"downloadUrl":"https://civitai.red/api/download/models/42?type=Model&format=SafeTensor"});
    let row=parse_models(&json!({"items":[{"id":5,"name":"Forest","modelVersions":[{"id":42,"name":"Dawn","images":[{"id":61,"url":"first","meta":{"prompt":"one"}},{"id":62,"url":"second","hasMeta":true}],"files":[file("a.safetensors"),file("b.safetensors")]},{"id":43,"name":"Night"}]}]})).remove(0);
    Review::new(row, Site::Red, 0, Some(folder.into()))
}
fn image(still: &Still) -> Result<SelectedStill, Failure> {
    Ok(SelectedStill {
        image: crate::render_image_from_rgba(2, 2, [80, 50, 0, 255].repeat(4)).unwrap(),
        number: still.number,
        image_id: still.image_id,
        fields: still.fields.clone(),
    })
}
#[test]
fn version_changes_discard_choices_and_a_record_alone_needs_no_transfer() {
    let dir = tempfile::tempdir().unwrap();
    let mut r = review(dir.path());
    r.previews.extend([0, 1]);
    r.files.insert(0);
    assert!(
        r.plan()
            .unwrap()
            .stills
            .iter()
            .all(|s| s.fields.is_empty() && s.lookup.is_none())
    );
    r.generation = true;
    let job = r.plan().unwrap();
    assert_eq!(job.stills[0].fields[0].1, "one");
    assert_eq!(job.stills[1].lookup, Some(62));
    r.change_version(1);
    let job = r.plan().unwrap();
    assert!(job.files.is_empty() && job.stills.is_empty());
    assert!(!r.generation);
    assert!(job.run(&Progress::default()).is_ok());
    let record =
        Record::load(&dir.path().join("civitai-5-43/civitai-5-43.assetvault.json")).unwrap();
    assert_eq!(record.version, "Night");
}
#[test]
fn publishes_only_a_complete_set_and_keeps_existing_archive() {
    let dir = tempfile::tempdir().unwrap();
    let mut r = review(dir.path());
    r.previews.extend([0, 1]);
    r.files.extend([0, 1]);
    let job = r.plan().unwrap();
    let p = Progress::default();
    let target = dir.path().join("civitai-5-42");
    assert!(
        job.execute(&p, image, |d| {
            assert!(!target.exists());
            d.receive(&b"abc"[..], &p)
        })
        .is_ok()
    );
    assert_eq!(p.received.load(Relaxed), 6);
    assert_eq!(p.previews_done.load(Relaxed), 2);
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(target.metadata().unwrap().permissions().mode() & 0o077, 0);
    }
    assert_eq!(target.read_dir().unwrap().count(), 4);
    for id in [61, 62] {
        let path = target.join(format!("civitai-5-42-image-{id}.assetvault.json"));
        let rec = Record::load(&path).unwrap();
        assert_eq!(rec.preview.unwrap().image_id, Some(id));
    }
    assert!(
        job.execute(&Progress::default(), |_| panic!(), |_| panic!())
            .is_err()
    );
    assert_eq!(fs::read(target.join("a.safetensors")).unwrap(), b"abc");
}
#[test]
fn failed_hash_cancel_and_preview_error_remove_staging() {
    let dir = tempfile::tempdir().unwrap();
    let mut r = review(dir.path());
    r.previews.insert(0);
    r.files.extend([0, 1]);
    let job = r.plan().unwrap();
    for cancel in [true, false] {
        let p = Progress::default();
        let result = job.execute(&p, image, |d| {
            if d.source.name == "a.safetensors" {
                d.receive(&b"abc"[..], &p)?;
                p.cancel.store(cancel, Relaxed);
                Ok(())
            } else {
                d.receive(&b"bad"[..], &p)
            }
        });
        if cancel {
            assert!(matches!(result, Err(Failure::Cancelled)));
        } else {
            assert!(matches!(result,Err(Failure::Error(s)) if s.contains("mismatch")));
        }
        assert_eq!(dir.path().read_dir().unwrap().count(), 0);
    }
    assert!(
        job.execute(
            &Progress::default(),
            |_| Err(Failure::error("offline")),
            |_| panic!()
        )
        .is_err()
    );
    assert_eq!(dir.path().read_dir().unwrap().count(), 0);
}
#[test]
fn update_reuses_verified_weights_and_only_fetches_missing_items() {
    let dir = tempfile::tempdir().unwrap();
    let mut r = review(dir.path());
    r.files.insert(0);
    r.previews.insert(0);
    let p = Progress::default();
    assert!(
        r.plan()
            .unwrap()
            .execute(&p, image, |d| d.receive(&b"abc"[..], &p))
            .is_ok()
    );
    let folder = dir.path().join("civitai-5-42");
    let original = folder.join("civitai-5-42-image-61.assetvault.json");
    let bytes = fs::read(&original).unwrap();
    fs::write(folder.join("notes.txt"), b"mine").unwrap();
    r.update = true;
    r.files.insert(1);
    r.previews.insert(1);
    let p = Progress::default();
    let job = r.plan().unwrap();
    assert!(
        job.execute(
            &p,
            |s| {
                assert_eq!(s.image_id, Some(62));
                image(s)
            },
            |d| {
                assert_eq!(d.source.name, "b.safetensors");
                d.receive(&b"abc"[..], &p)
            }
        )
        .is_ok()
    );
    assert_eq!(p.received.load(Relaxed), 6);
    assert_eq!(p.previews_done.load(Relaxed), 2);
    assert!(
        job.execute(&Progress::default(), |_| panic!(), |_| panic!())
            .is_ok()
    );
    assert_eq!(fs::read(original).unwrap(), bytes);
    assert_eq!(fs::read(folder.join("notes.txt")).unwrap(), b"mine");
    assert_eq!(folder.read_dir().unwrap().count(), 5);
}
#[test]
fn update_rejects_unknown_archive_and_conflicting_file_before_download() {
    let dir = tempfile::tempdir().unwrap();
    let mut r = review(dir.path());
    r.update = true;
    r.previews.insert(1);
    r.files.insert(0);
    let job = r.plan().unwrap();
    let attempt = || job.execute(&Progress::default(), |_| panic!(), |_| panic!());
    assert!(attempt().is_err());
    let folder = dir.path().join("civitai-5-42");
    fs::create_dir(&folder).unwrap();
    assert!(attempt().is_err());
    let mut other = job.record.clone();
    other.version_id = 99;
    let wrong = other.save(&folder).unwrap();
    assert!(attempt().is_err());
    fs::remove_file(wrong).unwrap();
    job.record.save(&folder).unwrap();
    let file = folder.join("a.safetensors");
    fs::write(&file, b"bad").unwrap();
    assert!(matches!(attempt(),Err(Failure::Error(msg)) if msg.contains("mismatch")));
    assert_eq!(fs::read(&file).unwrap(), b"bad");
    fs::remove_file(&file).unwrap();
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink("outside", &file).unwrap();
        assert!(attempt().is_err());
    }
    #[cfg(unix)]
    assert_eq!(folder.read_dir().unwrap().count(), 2);
    #[cfg(not(unix))]
    assert_eq!(folder.read_dir().unwrap().count(), 1);
}
#[test]
fn update_rejects_a_destination_replaced_during_download() {
    let dir = tempfile::tempdir().unwrap();
    let mut r = review(dir.path());
    r.update = true;
    r.files.insert(0);
    let job = r.plan().unwrap();
    let target = dir.path().join("civitai-5-42");
    let original = dir.path().join("original");
    fs::create_dir(&target).unwrap();
    job.record.save(&target).unwrap();
    let p = Progress::default();
    let result = job.execute(
        &p,
        |_| panic!(),
        |d| {
            d.receive(&b"abc"[..], &p)?;
            fs::rename(&target, &original).unwrap();
            fs::create_dir(&target).unwrap();
            // Even a matching record is not authority to switch folders.
            job.record.save(&target).unwrap();
            Ok(())
        },
    );
    assert!(matches!(result, Err(Failure::Error(s)) if s.contains("folder changed")));
    assert_eq!(p.archive_additions.load(Relaxed), 0);
    assert_eq!(target.read_dir().unwrap().count(), 1);
    assert_eq!(original.read_dir().unwrap().count(), 1);
    assert_eq!(dir.path().read_dir().unwrap().count(), 2);
}

#[test]
fn replaced_staging_directory_is_neither_published_nor_deleted() {
    let dir = tempfile::tempdir().unwrap();
    let mut r = review(dir.path());
    r.update = true;
    r.files.insert(0);
    let job = r.plan().unwrap();
    let target = dir.path().join("civitai-5-42");
    fs::create_dir(&target).unwrap();
    job.record.save(&target).unwrap();
    let mut replacement = PathBuf::new();
    let p = Progress::default();
    let result = job.execute(
        &p,
        |_| panic!(),
        |d| {
            replacement = d.folder.clone();
            d.receive(&b"abc"[..], &p)?;
            fs::rename(&replacement, dir.path().join("moved")).unwrap();
            fs::create_dir(&replacement).unwrap();
            fs::write(replacement.join("a.safetensors"), b"mine").unwrap();
            Ok(())
        },
    );
    assert!(matches!(result, Err(Failure::Error(s)) if s.contains("folder changed")));
    assert_eq!(
        fs::read(replacement.join("a.safetensors")).unwrap(),
        b"mine"
    );
    assert_eq!(target.read_dir().unwrap().count(), 1);
}

#[test]
fn changed_staged_weight_stops_update_before_any_publication() {
    let dir = tempfile::tempdir().unwrap();
    let mut r = review(dir.path());
    r.update = true;
    r.files.extend([0, 1]);
    let job = r.plan().unwrap();
    let target = dir.path().join("civitai-5-42");
    fs::create_dir(&target).unwrap();
    job.record.save(&target).unwrap();
    let p = Progress::default();
    let mut previous = None;
    let result = job.execute(
        &p,
        |_| panic!(),
        |d| {
            if let Some(path) = previous.take() {
                fs::write(path, b"changed").unwrap();
            }
            previous = Some(d.folder.join(&d.source.name));
            d.receive(&b"abc"[..], &p)
        },
    );
    assert!(matches!(result, Err(Failure::Error(s)) if s.contains("folder changed")));
    assert_eq!(target.read_dir().unwrap().count(), 1);
    assert_eq!(dir.path().read_dir().unwrap().count(), 1);
}

#[test]
fn refuses_a_directory_created_during_publication() {
    let dir = tempfile::tempdir().unwrap();
    let mut stage = Stage::new(dir.path()).ok().unwrap();
    let target = dir.path().join("existing");
    fs::create_dir(&target).unwrap();
    let file = stage.path().join("test");
    fs::write(&file, b"a").unwrap();
    assert!(stage.completed(file).is_ok());
    assert!(publish(stage, &target).is_err());
    assert_eq!(target.read_dir().unwrap().count(), 0);
}
