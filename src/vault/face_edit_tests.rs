//! Exercise the same grouped edit path used by People and the gallery with a
//! disposable vault. A read-only handle injects a real append failure without
//! changing permissions on disk or releasing the original writer lease.
use super::*;
use crate::faces::{
    Face,
    sface::EMBEDDING_DIM,
    vault::{VaultFaceIndex, VaultFaceRecord, persist_item},
};

struct Fixture {
    index: VaultFaceIndex,
    reader: LibraryReader,
    library: Library,
    ids: [ItemId; 3],
    _dir: tempfile::TempDir,
}

fn fixture() -> Fixture {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("faces.pvlib");
    let mut library = Library::create_with(
        &path,
        "test",
        KdfParams {
            m_cost: 8,
            t_cost: 1,
            ..Default::default()
        },
        true,
    )
    .unwrap();
    let ids = [1, 2, 3].map(|n| library.add("synthetic.jpg", 0, &[n]).unwrap());
    let reader = library.reader().unwrap();
    for (i, &id) in ids.iter().enumerate() {
        let mut embedding = vec![0.; EMBEDDING_DIM];
        embedding[0] = if i < 2 { 1. } else { -1. };
        let record = VaultFaceRecord {
            bbox: [0., 0., 8., 8.],
            score: 0.9 - i as f32 * 0.1,
            person_id: if i < 2 { 7 } else { 8 },
            label: None,
            embedding,
            crop_jpeg: vec![i as u8],
        };
        persist_item(&mut library, &reader, id, &[record]).unwrap();
    }
    let index = VaultFaceIndex::load(&library, &reader).unwrap();
    Fixture {
        index,
        reader,
        library,
        ids,
        _dir: dir,
    }
}

impl Fixture {
    fn edit(
        &mut self,
        op: impl FnOnce(&mut VaultFaceIndex) -> Result<Vec<ItemId>, String>,
    ) -> Result<(), String> {
        self.index.commit_edit(&mut self.library, &self.reader, op)
    }

    fn check_reader(&self) {
        let loaded = VaultFaceIndex::load(&self.library, &self.reader).unwrap();
        for id in self.ids {
            assert_eq!(
                crate::faces::vault::encode_bundle(loaded.records_for_item(&id)).unwrap(),
                crate::faces::vault::encode_bundle(self.index.records_for_item(&id)).unwrap()
            );
            assert!(loaded.scanned.contains(&id));
        }
    }
}

#[test]
fn failed_multi_photo_writes_leave_the_index_reader_and_catalogue_unchanged() {
    let mut f = fixture();
    let before = f.library.entries().to_vec();
    let read_only = File::open(&f.library.path).unwrap();
    let lease = std::mem::replace(&mut f.library.file, read_only);
    assert!(f.edit(|i| Ok(i.rename_person(7, Some("Ada")))).is_err());
    assert!(f.edit(|i| Ok(i.merge_people(7, 8))).is_err());
    assert!(f.edit(|i| Ok(i.remove_person(7))).is_err());
    assert!(f.edit(|i| Ok(i.remove_cover_face(7))).is_err());
    assert_eq!(f.index.people[&7].face_count, 2);
    assert_eq!(f.index.people[&7].name, None);
    assert_eq!(f.index.people[&8].face_count, 1);
    assert_eq!(before, f.library.entries());
    f.check_reader();
    f.library.file = lease;
    f.edit(|i| Ok(i.rename_person(7, Some("Ada")))).unwrap();
    f.check_reader();
    assert_eq!(f.index.people[&7].name.as_deref(), Some("Ada"));
}

#[test]
fn merge_inherits_name_and_removals_survive_compaction_and_reopen() {
    let mut f = fixture();
    f.edit(|i| Ok(i.rename_person(7, Some("Ada")))).unwrap();
    f.edit(|i| Ok(i.merge_people(7, 8))).unwrap();
    assert_eq!(f.index.people[&8].face_count, 3);
    for id in f.ids {
        assert_eq!(
            f.index.records_for_item(&id)[0].label.as_deref(),
            Some("Ada")
        );
    }
    f.check_reader();
    f.edit(|i| Ok(i.remove_cover_face(8))).unwrap();
    f.edit(|i| Ok(i.remove_cover_face(8))).unwrap();
    f.check_reader();
    drop(f.reader);
    let path = f.library.path.clone();
    f.library.compact().unwrap();
    drop(f.library);
    let mut library = Library::unlock(&path, "test").unwrap();
    let reader = library.reader().unwrap();
    let mut index = VaultFaceIndex::load(&library, &reader).unwrap();
    assert_eq!(index.people[&8].name.as_deref(), Some("Ada"));
    assert_eq!(index.people[&8].face_count, 1);
    assert_eq!(index.scanned.len(), 3);
    index
        .commit_edit(&mut library, &reader, |i| Ok(i.remove_person(8)))
        .unwrap();
    let empty = VaultFaceIndex::load(&library, &reader).unwrap();
    assert!(empty.people.is_empty());
    assert_eq!(empty.scanned.len(), 3);
}

#[test]
fn repeated_rename_does_not_rewrite_bundles_and_removal_keeps_scan_markers() {
    let mut f = fixture();
    let unaffected = f.library.entries()[2].clone();
    f.edit(|i| Ok(i.rename_person(7, Some("Ada")))).unwrap();
    let saved = std::fs::read(&f.library.path).unwrap();
    f.edit(|i| Ok(i.rename_person(7, Some(" Ada ")))).unwrap();
    assert_eq!(std::fs::read(&f.library.path).unwrap(), saved);
    f.edit(|i| Ok(i.remove_person(7))).unwrap();
    assert_eq!(f.library.entries()[2], unaffected);
    assert_eq!(f.index.scanned.len(), 3);
    assert!(f.index.records_for_item(&f.ids[0]).is_empty());
    assert!(f.index.records_for_item(&f.ids[1]).is_empty());
    f.check_reader();
}

#[test]
fn gallery_correction_and_reassignment_are_retryable() {
    let mut f = fixture();
    let id = f.ids[0];
    let mut face = Face {
        bbox: [1., 2., 9., 10.],
        landmarks: [[0.; 2]; 5],
        score: 0.99,
        embedding: vec![],
    };
    assert!(f.edit(|i| i.replace_face(id, 0, &face, vec![42])).is_err());
    face.embedding = f.index.records_for_item(&id)[0].embedding.clone();
    let read_only = File::open(&f.library.path).unwrap();
    let lease = std::mem::replace(&mut f.library.file, read_only);
    assert!(f.edit(|i| i.replace_face(id, 0, &face, vec![42])).is_err());
    assert!(f.edit(|i| i.move_face_to_person(id, 0, Some(8))).is_err());
    f.check_reader();
    assert_eq!(f.index.records_for_item(&id)[0].person_id, 7);
    assert_eq!(f.index.records_for_item(&id)[0].bbox, [0., 0., 8., 8.]);
    f.library.file = lease;
    f.edit(|i| i.replace_face(id, 0, &face, vec![42])).unwrap();
    f.edit(|i| i.move_face_to_person(id, 0, Some(8))).unwrap();
    f.check_reader();
    let record = &f.index.records_for_item(&id)[0];
    assert_eq!(record.person_id, 8);
    assert_eq!(record.bbox, face.bbox);
    assert_eq!(record.crop_jpeg, [42]);
}

#[test]
fn rejected_batch_and_oversized_label_never_append_a_prefix() {
    let mut f = fixture();
    let before = std::fs::read(&f.library.path).unwrap();
    let too_long = "é".repeat(32768);
    assert!(f.edit(|i| Ok(i.rename_person(7, Some(&too_long)))).is_err());
    assert!(
        f.edit(|i| {
            let mut ids = i.rename_person(7, Some("Ada"));
            ids.push([0; 16]);
            Ok(ids)
        })
        .is_err()
    );
    assert_eq!(f.index.people[&7].name, None);
    f.check_reader();
    assert_eq!(std::fs::read(&f.library.path).unwrap(), before);
}
