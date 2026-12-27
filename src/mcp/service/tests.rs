use super::*;
use crate::faces::Face;
use crate::faces::vault::{VaultFaceRecord, persist_item};
use crate::vault::crypto::KdfParams;
use serde_json::Value;

const CAMERA: &[u8] =
    include_bytes!("../../../assets/guide/provenance/examples/06-camera-exif.jpg");
const LONDON: &[u8] = include_bytes!("../../../assets/guide/provenance/examples/01-london.jpg");

fn write(path: &Path, bytes: &[u8]) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, bytes).unwrap();
}

#[cfg(unix)]
fn invalid_photo_name(byte: u8) -> std::ffi::OsString {
    use std::os::unix::ffi::OsStringExt;

    std::ffi::OsString::from_vec(vec![
        b'n', b'o', b'n', b'u', b't', b'f', b'8', b'-', byte, b'.', b'j', b'p', b'g',
    ])
}

fn test_service(root: &Path, dir: &Path, allow_mutations: bool) -> Service {
    Service::with_test_paths(
        vec![root.to_path_buf()],
        allow_mutations,
        dir.join("config/inspector.json"),
        dir.join("faces.sqlite"),
    )
    .unwrap()
}

fn source_id(service: &Service) -> String {
    service.list_sources().unwrap()["sources"][0]["id"]
        .as_str()
        .unwrap()
        .to_string()
}

fn asset_named<'a>(result: &'a Value, name: &str) -> &'a Value {
    result["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|item| item["name"] == name)
        .unwrap()
}

fn face(direction: f32) -> Face {
    let mut embedding = vec![0.0; crate::faces::EMBEDDING_DIM];
    embedding[0] = direction;
    Face {
        bbox: [1.0, 2.0, 30.0, 40.0],
        landmarks: [[0.0; 2]; 5],
        score: 0.9,
        embedding,
    }
}

fn vault_face(person_id: u64) -> VaultFaceRecord {
    let mut embedding = vec![0.0; crate::faces::EMBEDDING_DIM];
    embedding[0] = 1.0;
    VaultFaceRecord {
        bbox: [1.0, 2.0, 30.0, 40.0],
        score: 0.9,
        person_id,
        label: Some("Ada".into()),
        embedding,
        crop_jpeg: CAMERA.to_vec(),
    }
}

#[test]
fn folder_search_metadata_mutations_and_people_are_persistent_and_scoped() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().join("Photos");
    let ada = root.join("ada.jpg");
    let other = root.join("other.jpg");
    write(&ada, CAMERA);
    write(&other, LONDON);
    write(&root.join(".hidden.jpg"), CAMERA);
    write(&root.join("notes.txt"), b"not an asset");

    #[cfg(unix)]
    {
        let outside = temp.path().join("outside.jpg");
        write(&outside, CAMERA);
        std::os::unix::fs::symlink(&outside, root.join("link.jpg")).unwrap();
    }

    let service = test_service(&root, temp.path(), true);
    let sources = service.list_sources().unwrap();
    assert!(sources["sources"][0].get("root").is_none(), "{sources}");
    assert!(
        !sources
            .to_string()
            .contains(&root.to_string_lossy().to_string())
    );
    let source = source_id(&service);
    let limited = service.search_assets(&source, None, false, 1).unwrap();
    assert_eq!(limited["total"], 2, "{limited}");
    assert_eq!(limited["count"], 1);
    assert_eq!(limited["truncated"], true);

    let all = service.search_assets(&source, None, false, 100).unwrap();
    assert_eq!(all["total"], 2, "{all}");
    assert!(
        all["items"]
            .as_array()
            .unwrap()
            .iter()
            .all(|item| { item["name"] != ".hidden.jpg" && item["name"] != "link.jpg" })
    );
    let ada_id = asset_named(&all, "ada.jpg")["id"]
        .as_str()
        .unwrap()
        .to_string();

    let metadata = service.get_asset_metadata(&source, &ada_id).unwrap();
    assert_eq!(metadata["metadata"]["camera"], "Sample Camera X1");
    assert_eq!(metadata["metadata"]["status"], "ok");
    assert!(metadata["metadata"]["capture_time"].is_string());

    let mut initial = ImageText {
        caption: "Keep this caption".into(),
        ..Default::default()
    };
    initial.keywords.insert("old".into());
    save_folder(&ada, &initial).unwrap();
    service
        .set_keywords(&source, &ada_id, &["new".into(), "tags".into()])
        .unwrap();
    let metadata = service.get_asset_metadata(&source, &ada_id).unwrap();
    assert_eq!(metadata["asset"]["caption"], "Keep this caption");
    assert_eq!(metadata["asset"]["keywords"], json!(["new", "tags"]));
    assert_eq!(load_folder(&ada).unwrap().caption, "Keep this caption");
    assert!(
        service
            .set_keywords(&source, &ada_id, &["assetvault:hidden".into()])
            .is_err()
    );

    service.set_favorite(&source, &ada_id, true).unwrap();
    let favorites = service.search_assets(&source, None, true, 100).unwrap();
    assert_eq!(favorites["total"], 1);
    assert_eq!(asset_named(&favorites, "ada.jpg")["favorite"], true);
    let saved = InspectorPreferences::load_from(&service.preferences_path);
    assert!(saved.favorite_paths.contains(&path_key(&ada)));
    service.set_favorite(&source, &ada_id, false).unwrap();
    assert_eq!(
        service.search_assets(&source, None, true, 100).unwrap()["total"],
        0
    );

    let mut index = FaceIndex::open(&service.face_index_path).unwrap();
    index
        .store_file_faces(&path_key(&ada), 1, CAMERA.len() as i64, &[face(1.0)])
        .unwrap();
    index
        .store_file_faces(
            &path_key(&root.join(".hidden.jpg")),
            1,
            CAMERA.len() as i64,
            &[face(1.0)],
        )
        .unwrap();
    let person = index.people().unwrap()[0].id;
    index.rename_person(person, Some("Ada")).unwrap();
    drop(index);
    let people = service.list_people(&source).unwrap();
    assert_eq!(people["people"].as_array().unwrap().len(), 1, "{people}");
    assert_eq!(people["people"][0]["name"], "Ada");
    assert_eq!(people["people"][0]["face_count"], 1);
    assert_eq!(people["people"][0]["photo_count"], 1);

    assert!(service.get_asset_metadata(&source, "not-an-asset").is_err());
    assert!(service.search_assets(&source, None, false, 0).is_err());
    assert!(service.search_assets(&source, None, false, 101).is_err());
}

#[cfg(unix)]
#[cfg_attr(
    target_os = "macos",
    ignore = "macOS APFS rejects non-UTF-8 fixture names with Errno 92"
)]
#[test]
fn non_utf8_search_metadata_and_mutations_are_distinct() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().join("Photos");
    let first = root.join(invalid_photo_name(0xff));
    let second = root.join(invalid_photo_name(0xfe));
    let literal = root.join("nonutf8-§xFF;.jpg");
    for path in [&first, &second, &literal] {
        write(path, CAMERA);
    }

    let service = test_service(&root, temp.path(), true);
    let source = source_id(&service);
    let all = service.search_assets(&source, None, false, 100).unwrap();
    assert_eq!(all["total"], 3, "{all}");
    let items = all["items"].as_array().unwrap();
    let ids: std::collections::HashSet<&str> = items
        .iter()
        .map(|item| item["id"].as_str().unwrap())
        .collect();
    let names: std::collections::HashSet<&str> = items
        .iter()
        .map(|item| item["name"].as_str().unwrap())
        .collect();
    assert_eq!(ids.len(), 3, "{all}");
    assert_eq!(
        names,
        std::collections::HashSet::from([
            "nonutf8-§xFF;.jpg",
            "nonutf8-§xFE;.jpg",
            "nonutf8-§_xFF;.jpg",
        ])
    );

    let first_item = asset_named(&all, "nonutf8-§xFF;.jpg");
    let second_item = asset_named(&all, "nonutf8-§xFE;.jpg");
    let literal_item = asset_named(&all, "nonutf8-§_xFF;.jpg");
    let first_id = first_item["id"].as_str().unwrap().to_string();
    let second_id = second_item["id"].as_str().unwrap().to_string();
    let literal_id = literal_item["id"].as_str().unwrap().to_string();
    assert_ne!(first_id, second_id);
    assert_ne!(first_id, literal_id);

    for (query, expected_id) in [
        ("§xFF;", &first_id),
        ("§XFF;", &first_id),
        ("§xFE;", &second_id),
        ("§_xFF;", &literal_id),
    ] {
        let result = service
            .search_assets(&source, Some(query.to_string()), false, 100)
            .unwrap();
        assert_eq!(result["total"], 1, "query {query}: {result}");
        assert_eq!(result["items"][0]["id"], json!(expected_id));
    }

    for (item, expected_name) in [
        (first_item, "nonutf8-§xFF;.jpg"),
        (second_item, "nonutf8-§xFE;.jpg"),
        (literal_item, "nonutf8-§_xFF;.jpg"),
    ] {
        let id = item["id"].as_str().unwrap();
        let metadata = service.get_asset_metadata(&source, id).unwrap();
        assert_eq!(metadata["asset"]["id"], json!(id));
        assert_eq!(metadata["asset"]["name"], json!(expected_name));
        assert_eq!(metadata["metadata"]["camera"], "Sample Camera X1");
    }

    service
        .set_keywords(&source, &first_id, &["first".into()])
        .unwrap();
    service
        .set_keywords(&source, &second_id, &["second".into()])
        .unwrap();
    service
        .set_keywords(&source, &literal_id, &["literal".into()])
        .unwrap();
    for (id, expected) in [
        (&first_id, "first"),
        (&second_id, "second"),
        (&literal_id, "literal"),
    ] {
        let metadata = service.get_asset_metadata(&source, id).unwrap();
        assert_eq!(metadata["asset"]["keywords"], json!([expected]));
    }
    assert!(load_folder(&first).unwrap().keywords.contains("first"));
    assert!(load_folder(&second).unwrap().keywords.contains("second"));
    assert!(load_folder(&literal).unwrap().keywords.contains("literal"));
    let sidecars = std::collections::HashSet::from([
        crate::image_text::sidecar_path(&first),
        crate::image_text::sidecar_path(&second),
        crate::image_text::sidecar_path(&literal),
    ]);
    assert_eq!(sidecars.len(), 3);
    assert!(sidecars.iter().all(|path| path.is_file()));

    service.set_favorite(&source, &first_id, true).unwrap();
    let favorites = service.search_assets(&source, None, true, 100).unwrap();
    assert_eq!(favorites["total"], 1, "{favorites}");
    assert_eq!(favorites["items"][0]["id"], json!(first_id));
    let saved = InspectorPreferences::load_from(&service.preferences_path);
    assert!(saved.favorite_paths.contains(&path_key(&first)));
    assert!(!saved.favorite_paths.contains(&path_key(&second)));
    assert!(!saved.favorite_paths.contains(&legacy_path_key(&first)));

    let mut preferences = InspectorPreferences::load_from(&service.preferences_path);
    preferences.hidden_paths.insert(path_key(&second));
    preferences.try_save_to(&service.preferences_path).unwrap();
    let visible = service.search_assets(&source, None, false, 100).unwrap();
    assert_eq!(visible["total"], 2, "{visible}");
    assert!(
        visible["items"]
            .as_array()
            .unwrap()
            .iter()
            .all(|item| item["id"] != json!(second_id))
    );
    assert!(service.get_asset_metadata(&source, &second_id).is_err());

    for path in [&first, &second, &literal] {
        assert_eq!(fs::read(path).unwrap(), CAMERA);
    }
}

#[cfg(unix)]
#[cfg_attr(
    target_os = "macos",
    ignore = "macOS APFS rejects non-UTF-8 fixture names with Errno 92"
)]
#[test]
fn legacy_non_utf8_preferences_migrate_or_fail_closed() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().join("One");
    let photo = root.join(invalid_photo_name(0xff));
    write(&photo, CAMERA);
    let service = test_service(&root, temp.path(), true);
    let source = source_id(&service);
    let legacy = legacy_path_key(&photo);
    let mut preferences = InspectorPreferences::default();
    preferences.favorite_paths.insert(legacy.clone());
    preferences.try_save_to(&service.preferences_path).unwrap();

    let favorites = service.search_assets(&source, None, true, 100).unwrap();
    assert_eq!(favorites["total"], 1, "{favorites}");
    assert_eq!(favorites["items"][0]["favorite"], true);

    let mut preferences = InspectorPreferences::load_from(&service.preferences_path);
    preferences.hidden_paths.insert(legacy);
    preferences.try_save_to(&service.preferences_path).unwrap();
    let hidden = service.search_assets(&source, None, false, 100).unwrap();
    assert_eq!(hidden["total"], 0, "{hidden}");

    let ambiguous_temp = tempfile::tempdir().unwrap();
    let ambiguous_root = ambiguous_temp.path().join("Two");
    let first = ambiguous_root.join(invalid_photo_name(0xff));
    let second = ambiguous_root.join(invalid_photo_name(0xfe));
    write(&first, CAMERA);
    write(&second, CAMERA);
    assert_eq!(legacy_path_key(&first), legacy_path_key(&second));
    let ambiguous = test_service(&ambiguous_root, ambiguous_temp.path(), true);
    let ambiguous_source = source_id(&ambiguous);
    let mut preferences = InspectorPreferences::default();
    preferences.hidden_paths.insert(legacy_path_key(&first));
    preferences
        .try_save_to(&ambiguous.preferences_path)
        .unwrap();
    let error = ambiguous
        .search_assets(&ambiguous_source, None, false, 100)
        .unwrap_err();
    assert!(
        error.contains("Ambiguous legacy path preferences"),
        "{error}"
    );

    let mut preferences = InspectorPreferences::default();
    preferences.favorite_paths.insert(legacy_path_key(&first));
    preferences
        .try_save_to(&ambiguous.preferences_path)
        .unwrap();
    let error = ambiguous
        .search_assets(&ambiguous_source, None, true, 100)
        .unwrap_err();
    assert!(
        error.contains("Ambiguous legacy path preferences"),
        "{error}"
    );
}

#[cfg(unix)]
#[cfg_attr(
    target_os = "macos",
    ignore = "macOS APFS rejects non-UTF-8 fixture names with Errno 92"
)]
#[test]
fn non_utf8_roots_have_distinct_identities() {
    use std::ffi::OsString;
    use std::os::unix::ffi::OsStringExt;

    let temp = tempfile::tempdir().unwrap();
    let first = temp.path().join(OsString::from_vec(b"root-\xff".to_vec()));
    let second = temp.path().join(OsString::from_vec(b"root-\xfe".to_vec()));
    write(&first.join("ada.jpg"), CAMERA);
    write(&second.join("ada.jpg"), CAMERA);
    let service = Service::with_test_paths(
        vec![first.clone(), second.clone()],
        false,
        temp.path().join("config/inspector.json"),
        temp.path().join("faces.sqlite"),
    )
    .unwrap();
    let sources = service.list_sources().unwrap();
    let rows = sources["sources"].as_array().unwrap();
    assert_eq!(rows.len(), 2, "{sources}");
    assert_ne!(rows[0]["id"], rows[1]["id"]);
    let names: std::collections::HashSet<&str> = rows
        .iter()
        .map(|row| row["name"].as_str().unwrap())
        .collect();
    assert_eq!(
        names,
        std::collections::HashSet::from(["root-§xFF;", "root-§xFE;"])
    );
    assert!(rows.iter().all(|row| row.get("root").is_none()));
    assert!(
        !sources
            .to_string()
            .contains(&first.to_string_lossy().to_string())
    );
    assert!(
        !sources
            .to_string()
            .contains(&second.to_string_lossy().to_string())
    );
}

#[cfg(unix)]
#[cfg_attr(
    target_os = "macos",
    ignore = "macOS APFS rejects non-UTF-8 fixture names with Errno 92"
)]
#[test]
fn non_utf8_face_index_keys_are_scoped_and_legacy_ambiguity_fails() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().join("Photos");
    let first = root.join(invalid_photo_name(0xff));
    let second = root.join(invalid_photo_name(0xfe));
    write(&first, CAMERA);
    write(&second, CAMERA);
    let service = test_service(&root, temp.path(), true);
    let source = source_id(&service);
    let mut index = FaceIndex::open(&service.face_index_path).unwrap();
    index
        .store_file_faces(&path_key(&first), 1, CAMERA.len() as i64, &[face(1.0)])
        .unwrap();
    index
        .store_file_faces(&path_key(&second), 2, CAMERA.len() as i64, &[face(-1.0)])
        .unwrap();
    let people = index.people().unwrap();
    assert_eq!(people.len(), 2, "{people:?}");
    index.rename_person(people[0].id, Some("First")).unwrap();
    index.rename_person(people[1].id, Some("Second")).unwrap();
    drop(index);

    let result = service.list_people(&source).unwrap();
    let rows = result["people"].as_array().unwrap();
    assert_eq!(rows.len(), 2, "{result}");
    let names: std::collections::HashSet<&str> = rows
        .iter()
        .map(|row| row["name"].as_str().unwrap())
        .collect();
    assert_eq!(names, std::collections::HashSet::from(["First", "Second"]));
    assert!(
        rows.iter()
            .all(|row| row["face_count"] == 1 && row["photo_count"] == 1)
    );

    let legacy_temp = tempfile::tempdir().unwrap();
    let legacy_root = legacy_temp.path().join("Legacy");
    let legacy_photo = legacy_root.join(invalid_photo_name(0xff));
    write(&legacy_photo, CAMERA);
    let legacy_service = test_service(&legacy_root, legacy_temp.path(), true);
    let legacy_source = source_id(&legacy_service);
    let legacy_key = legacy_path_key(&legacy_photo);
    let mut index = FaceIndex::open(&legacy_service.face_index_path).unwrap();
    index
        .store_file_faces(&legacy_key, 1, CAMERA.len() as i64, &[face(1.0)])
        .unwrap();
    let person = index.people().unwrap()[0].id;
    index.rename_person(person, Some("Legacy")).unwrap();
    drop(index);
    let result = legacy_service.list_people(&legacy_source).unwrap();
    assert_eq!(result["people"].as_array().unwrap().len(), 1, "{result}");
    assert_eq!(result["people"][0]["name"], "Legacy");

    let mut index = FaceIndex::open(&legacy_service.face_index_path).unwrap();
    index
        .store_file_faces(
            &path_key(&legacy_photo),
            2,
            CAMERA.len() as i64,
            &[face(-1.0)],
        )
        .unwrap();
    drop(index);
    let error = legacy_service.list_people(&legacy_source).unwrap_err();
    assert!(
        error.contains("Conflicting legacy and current face-index"),
        "{error}"
    );

    let ambiguous_temp = tempfile::tempdir().unwrap();
    let ambiguous_root = ambiguous_temp.path().join("Ambiguous");
    let first = ambiguous_root.join(invalid_photo_name(0xff));
    let second = ambiguous_root.join(invalid_photo_name(0xfe));
    write(&first, CAMERA);
    write(&second, CAMERA);
    let ambiguous_service = test_service(&ambiguous_root, ambiguous_temp.path(), true);
    let ambiguous_source = source_id(&ambiguous_service);
    let legacy_key = legacy_path_key(&first);
    let mut index = FaceIndex::open(&ambiguous_service.face_index_path).unwrap();
    index
        .store_file_faces(&legacy_key, 1, CAMERA.len() as i64, &[face(1.0)])
        .unwrap();
    drop(index);
    let error = ambiguous_service
        .list_people(&ambiguous_source)
        .unwrap_err();
    assert!(error.contains("Ambiguous legacy face-index"), "{error}");
}

#[test]
fn mutations_are_opt_in_and_duplicate_roots_are_rejected() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().join("Photos");
    let photo = root.join("ada.jpg");
    write(&photo, CAMERA);
    let service = test_service(&root, temp.path(), false);
    let source = source_id(&service);
    let all = service.search_assets(&source, None, false, 100).unwrap();
    let asset = all["items"][0]["id"].as_str().unwrap();
    assert!(service.set_favorite(&source, asset, true).is_err());
    assert!(
        service
            .set_keywords(&source, asset, &["tag".into()])
            .is_err()
    );
    assert!(service.unlock_vault(&source, "guide").is_err());
    assert!(Service::new(vec![root.clone(), root], true).is_err());
}

#[test]
fn malformed_preferences_fail_closed() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().join("Photos");
    write(&root.join("ada.jpg"), CAMERA);
    let service = test_service(&root, temp.path(), true);
    let source = source_id(&service);
    let all = service.search_assets(&source, None, false, 100).unwrap();
    let asset = all["items"][0]["id"].as_str().unwrap().to_string();
    drop(FaceIndex::open(&service.face_index_path).unwrap());
    fs::create_dir_all(service.preferences_path.parent().unwrap()).unwrap();
    fs::write(&service.preferences_path, b"{not valid json").unwrap();
    assert!(service.search_assets(&source, None, false, 100).is_err());
    assert!(service.list_people(&source).is_err());
    let error = service.set_favorite(&source, &asset, true).unwrap_err();
    assert!(error.contains("preferences"), "{error}");
}

#[test]
fn vault_unlock_search_people_and_mutations_preserve_original_bytes() {
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("demo.pvlib");
    let mut library = Library::create_with(
        &path,
        "guide",
        KdfParams {
            m_cost: 8,
            t_cost: 1,
            ..Default::default()
        },
        false,
    )
    .unwrap();
    let first = library.add("ada.jpg", 0, CAMERA).unwrap();
    let mut other_bytes = LONDON.to_vec();
    other_bytes.push(b'\n');
    let hidden = library.add("hidden.jpg", 0, &other_bytes).unwrap();
    let reader = library.reader().unwrap();
    let original_first = reader.bytes(&first).unwrap();
    let original_hidden = reader.bytes(&hidden).unwrap();
    persist_item(&mut library, &reader, first, &[vault_face(42)]).unwrap();
    persist_item(&mut library, &reader, hidden, &[vault_face(42)]).unwrap();
    library
        .set_concept(&first, "caption:0000:Existing", true)
        .unwrap();
    library
        .set_concept(&first, "assetvault:custom", true)
        .unwrap();
    library.set_concept(&hidden, HIDDEN_CONCEPT, true).unwrap();
    drop(reader);
    drop(library);

    let service = test_service(&path, temp.path(), true);
    let source = source_id(&service);
    assert_eq!(
        service.list_sources().unwrap()["sources"][0]["status"],
        "locked"
    );
    assert!(service.search_assets(&source, None, false, 100).is_err());
    assert!(service.unlock_vault(&source, "wrong").is_err());
    service.unlock_vault(&source, "guide").unwrap();
    assert_eq!(
        service.list_sources().unwrap()["sources"][0]["status"],
        "unlocked"
    );

    let all = service.search_assets(&source, None, false, 100).unwrap();
    assert_eq!(all["total"], 1, "{all}");
    let asset = asset_named(&all, "ada.jpg");
    let asset_id = asset["id"].as_str().unwrap().to_string();
    assert_eq!(asset_id, vault_asset_id(&first));
    assert!(all["items"].as_array().unwrap().iter().all(|item| {
        item["name"] != "hidden.jpg"
            && item["keywords"]
                .as_array()
                .unwrap()
                .iter()
                .all(|keyword| keyword != "assetvault:custom")
    }));

    let metadata = service.get_asset_metadata(&source, &asset_id).unwrap();
    assert_eq!(metadata["metadata"]["camera"], "Sample Camera X1");
    assert_eq!(metadata["asset"]["caption"], "Existing");
    let people = service.list_people(&source).unwrap();
    assert_eq!(people["people"][0]["name"], "Ada");
    assert_eq!(people["people"][0]["face_count"], 1);
    assert_eq!(people["people"][0]["photo_count"], 1);

    service.set_favorite(&source, &asset_id, true).unwrap();
    service
        .set_keywords(&source, &asset_id, &["new".into(), "tags".into()])
        .unwrap();
    let metadata = service.get_asset_metadata(&source, &asset_id).unwrap();
    assert_eq!(metadata["asset"]["favorite"], true);
    assert_eq!(metadata["asset"]["caption"], "Existing");
    assert_eq!(metadata["asset"]["keywords"], json!(["new", "tags"]));

    service.lock_vault(&source).unwrap();
    assert_eq!(
        service.list_sources().unwrap()["sources"][0]["status"],
        "locked"
    );
    assert!(service.search_assets(&source, None, false, 100).is_err());

    // Locking releases the writer lease and all edits survive a real reopen.
    let reopened = Library::unlock(&path, "guide").unwrap();
    let reader = reopened.reader().unwrap();
    assert_eq!(reader.bytes(&first).unwrap(), original_first);
    assert_eq!(reader.bytes(&hidden).unwrap(), original_hidden);
    let first_entry = reopened.find(&first).unwrap();
    assert!(first_entry.starred);
    for concept in ["caption:0000:Existing", "assetvault:custom", "new", "tags"] {
        assert!(
            first_entry
                .concepts
                .iter()
                .any(|candidate| candidate == concept)
        );
    }
    assert!(
        reopened
            .find(&hidden)
            .unwrap()
            .concepts
            .iter()
            .any(|concept| concept == HIDDEN_CONCEPT)
    );
    let faces = VaultFaceIndex::load(&reopened, &reader).unwrap();
    assert_eq!(faces.people.get(&42).unwrap().face_count, 2);
}

/// Regenerate the synthetic end-to-end client vault with:
/// `ASSETVAULT_MCP_FIXTURE=tests/fixtures/mcp/demo.pvlib cargo test mcp::service::tests::generate_mcp_client_fixture -- --ignored --exact`
#[test]
#[ignore]
fn generate_mcp_client_fixture() {
    let path = std::env::var("ASSETVAULT_MCP_FIXTURE")
        .map(PathBuf::from)
        .expect("ASSETVAULT_MCP_FIXTURE must name the output .pvlib");
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).unwrap();
    }
    let _ = fs::remove_file(&path);
    let mut library = Library::create_with(
        &path,
        "guide",
        KdfParams {
            m_cost: 8,
            t_cost: 1,
            ..Default::default()
        },
        false,
    )
    .unwrap();
    let first = library.add("ada.jpg", 0, CAMERA).unwrap();
    let mut other_bytes = LONDON.to_vec();
    other_bytes.push(b'\n');
    let hidden = library.add("hidden.jpg", 0, &other_bytes).unwrap();
    let reader = library.reader().unwrap();
    persist_item(&mut library, &reader, first, &[vault_face(42)]).unwrap();
    persist_item(&mut library, &reader, hidden, &[vault_face(42)]).unwrap();
    library
        .set_concept(&first, "caption:0000:Existing", true)
        .unwrap();
    library
        .set_concept(&first, "assetvault:custom", true)
        .unwrap();
    library.set_concept(&hidden, HIDDEN_CONCEPT, true).unwrap();
    println!("created {}", path.display());
}
