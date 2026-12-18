use super::*;
use serde_json::json;
use std::fs;

pub(super) fn sample() -> Record {
    let data = json!({"items":[{"id":12,"name":"Glacier","allowNoCredit":false,"allowCommercialUse":"{Image,RentCivit}","creator":{"username":"TestUser"},"tags":["ice"],"modelVersions":[{"id":37,"name":"Old"},{"id":42,"name":"Blue","baseModel":"Krea 2","trainedWords":["frost"],"files":[{"name":"blue.safetensors","sizeKB":1,"hashes":{"SHA256":"example"},"downloadUrl":"https://example.org/private-token"}],"images":[{"url":"https://example.org/private-preview"}]}]}]});
    let rows = ai_search::parse_models(&data);
    assert!(Record::capture(&rows[0], 2, Site::Com).is_none());
    Record::capture(&rows[0], 1, Site::Com).unwrap()
}
#[test]
fn selected_version_round_trips_without_network_fields() {
    let d = tempfile::tempdir().unwrap();
    let record = sample();
    let path = record.save(d.path()).unwrap();
    assert_eq!(path.file_name().unwrap(), "civitai-12-42.assetvault.json");
    let data = fs::read_to_string(&path).unwrap();
    assert!(
        !data.contains("private-")
            && !data.contains("Old")
            && !data.contains(d.path().to_str().unwrap())
    );
    let restored = Record::load(&path).unwrap();
    assert_eq!(restored.version_id, 42);
    assert_eq!(restored.site, Site::Com);
    assert_eq!(restored.triggers, ["frost"]);
    assert_eq!(restored.permissions.no_credit, Some(false));
    assert_eq!(restored.permissions.derivatives, None);
    assert_eq!(
        restored.permissions.commercial_use.unwrap(),
        ["Image", "RentCivit"]
    );
    let other = tempfile::tempdir().unwrap();
    let moved = other.path().join("renamed.assetvault.json");
    fs::rename(path, &moved).unwrap();
    assert!(View::read(moved).is_ok());
}
#[test]
fn still_and_generation_survive_a_move_without_replacing_metadata() {
    let d = tempfile::tempdir().unwrap();
    let mut record = sample();
    let first = record.save(d.path()).unwrap();
    let image = render_image_from_rgba(16, 12, [237, 12, 8, 255].repeat(16 * 12)).unwrap();
    record
        .attach(SelectedStill {
            number: 2,
            image_id: Some(123),
            image,
            fields: vec![("Prompt", "snow\nforest".into()), ("Seed", "0".into())],
        })
        .unwrap();
    let path = record.save(d.path()).unwrap();
    assert_eq!(
        path.file_name().unwrap(),
        "civitai-12-42-image-123.assetvault.json"
    );
    assert!(record.save(d.path()).is_err());
    assert!(View::read(first).unwrap().image.is_none());
    let other = tempfile::tempdir().unwrap();
    let moved = other.path().join("example.assetvault.json");
    fs::rename(path, &moved).unwrap();
    let view = View::read(moved).unwrap();
    let image = view.image.unwrap();
    assert_eq!(image.size(0).width.0, 16);
    let bgra = image.as_bytes(0).unwrap();
    assert!(bgra[2] > 220 && bgra[0] < 20);
    assert!(
        view.entries
            .iter()
            .any(|e| matches!(e,MetaEntry::Row(k,v) if k=="Prompt"&&v=="snow\nforest"))
    );
    assert!(
        view.entries
            .iter()
            .any(|e| matches!(e,MetaEntry::Row(k,v) if k=="Image ID"&&v=="123"))
    );
}
#[test]
fn schema_and_preview_must_match() {
    let mut record = sample();
    record.schema = 2;
    assert!(record.validate().is_err());
    let image = render_image_from_rgba(1, 1, vec![0, 0, 0, 255]).unwrap();
    record
        .attach(SelectedStill {
            number: 3,
            image_id: None,
            image,
            fields: vec![],
        })
        .unwrap();
    assert_eq!(record.preview.as_ref().unwrap().suffix(), "-preview-3");
    record.schema = 1;
    assert!(record.validate().is_err());
}
#[test]
fn no_overwrite_and_rejected_input() {
    let d = tempfile::tempdir().unwrap();
    let mut record = sample();
    let path = record.save(d.path()).unwrap();
    record.title = "New title".into();
    assert!(record.save(d.path()).is_err());
    assert_eq!(Record::load(&path).unwrap().title, "Glacier");
    record.schema = 999;
    fs::write(&path, serde_json::to_vec(&record).unwrap()).unwrap();
    assert!(matches!(Record::load(&path), Err(INVALID)));
    fs::write(&path, b"{").unwrap();
    assert!(matches!(Record::load(&path), Err(INVALID)));
    fs::File::create(&path).unwrap().set_len(LIMIT + 1).unwrap();
    assert!(matches!(Record::load(&path), Err(LARGE)));
}
#[test]
fn companion_status_checks_local_regular_files_only() {
    let d = tempfile::tempdir().unwrap();
    let folder = d.path();
    let mut f = sample().files.remove(0);
    let path = folder.join(&f.name);
    assert_eq!(f.inspect(folder).err(), Some("Not in this folder"));
    fs::write(&path, b"abc").unwrap();
    assert_eq!(f.inspect(folder).err(), Some("Size mismatch"));
    fs::write(&path, [0; 1024]).unwrap();
    assert_eq!(
        f.inspect(folder).err(),
        Some("Present · no valid SHA-256 in record")
    );
    f.sha256 = None;
    assert!(f.inspect(folder).is_err());
    f.sha256 = Some("00".repeat(32));
    assert!(f.inspect(folder).is_ok());
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(&path, folder.join("link")).unwrap();
        f.name = "link".into();
        assert_eq!(f.inspect(folder).err(), Some("Not a regular file"));
    }
    for name in [
        "../file",
        "/etc/passwd",
        "C:\\folder\\file",
        "nested/file",
        ".hidden",
    ] {
        f.name = name.into();
        assert_eq!(
            f.inspect(folder).err(),
            Some("Unsafe filename · not checked")
        );
    }
}
