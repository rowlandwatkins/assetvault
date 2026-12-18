use super::super::{SelectedStill, tests::sample};
use super::*;
use std::fs;

#[test]
fn recursive_scan_skips_hidden_links_and_unrelated_files() {
    let d = tempfile::tempdir().unwrap();
    let root = d.path();
    let nested = root.join("collection/nested");
    fs::create_dir_all(&nested).unwrap();
    let file = sample().save(&nested).unwrap();
    let hidden = root.join(".private");
    fs::create_dir(&hidden).unwrap();
    sample().save(&hidden).unwrap();
    fs::write(root.join("invalid.assetvault.json"), "not a record").unwrap();
    fs::write(root.join("unrelated.json"), "ignored").unwrap();
    std::os::unix::fs::symlink(&file, root.join("alias.assetvault.json")).unwrap();
    std::os::unix::fs::symlink(root, nested.join("loop")).unwrap();
    let index = Index::scan(root, &AtomicBool::new(false));
    assert_eq!(index.items.len(), 1);
    assert_eq!(index.skipped, 1);
    assert!(!index.limited);
    assert_eq!(index.items[0].path, file);
    assert!(Index::scan(root, &AtomicBool::new(true)).items.is_empty());
}
#[test]
fn versions_group_by_identity_and_keep_individual_snapshots() {
    let d = tempfile::tempdir().unwrap();
    let root = d.path();
    let mut record = sample();
    record.save(root).unwrap();
    record
        .attach(SelectedStill {
            number: 1,
            image_id: Some(25),
            image: render_image_from_rgba(1, 1, vec![25, 45, 92, 255]).unwrap(),
            fields: vec![],
        })
        .unwrap();
    record.save(root).unwrap();
    let mut another = sample();
    another.version_id += 1;
    another.save(root).unwrap();
    another.model_id += 1;
    another.save(root).unwrap();
    let index = Index::scan(root, &AtomicBool::new(false));
    let mut filter = Filter::default();
    let groups = index.groups(&filter);
    assert_eq!(groups.len(), 3);
    assert_eq!(groups[0].len(), 2);
    assert!(index.items[groups[0][0]].preview);
    assert!(!index.items[groups[0][1]].preview);
    filter.previews = true;
    let filtered = index.groups(&filter);
    assert_eq!(filtered.len(), 1);
    assert_eq!(filtered[0].len(), 1);
}
#[test]
fn local_terms_base_and_order_are_independent_of_provider() {
    let d = tempfile::tempdir().unwrap();
    let mut record = sample();
    record.saved_at = "2025-01-01T00:00:00Z".into();
    record.save(d.path()).unwrap();
    record.model_id += 1;
    record.title = "Winter".into();
    record.base_model = Some("Flux.1 D".into());
    record.saved_at = "2025-01-02T00:00:00Z".into();
    record.save(d.path()).unwrap();
    let index = Index::scan(d.path(), &AtomicBool::new(false));
    assert_eq!(index.bases.len(), 2);
    let mut filter = Filter {
        query: "testuser ice frost blue.safetensors 42".into(),
        ..Default::default()
    };
    let groups = index.groups(&filter);
    assert_eq!(groups.len(), 2);
    assert_eq!(index.items[groups[0][0]].title, "Glacier");
    filter.newest = true;
    assert_eq!(index.items[index.groups(&filter)[0][0]].title, "Winter");
    filter.base = Some("Krea 2".into());
    assert_eq!(index.groups(&filter).len(), 1);
    filter.query = "winter".into();
    assert!(index.groups(&filter).is_empty());
}
