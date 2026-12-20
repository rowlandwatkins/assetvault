use super::{
    Config, Mode,
    downloader::{Downloader, ResultEntry},
};
use std::{fs, sync::Arc};
use tokio::io::{AsyncReadExt, AsyncWriteExt};

#[tokio::test]
async fn media_success_survives_sidecar_conflict_and_sorting_tracks_only_our_pairs() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    let key = "username:sample";
    let mut config = Config::new(Mode::Username, vec!["sample".into()]);
    config.output_dir = root.to_owned();
    config.db_path = root.join("test.sqlite");
    config.num_retries = 0;
    config.timeout = 3;
    let mut worker = Downloader::new_with(config, None, Default::default()).unwrap();
    worker.client = reqwest::Client::builder()
        .no_proxy()
        .timeout(std::time::Duration::from_secs(3))
        .build()
        .unwrap();
    let worker = Arc::new(worker);
    worker
        .run_results
        .lock()
        .unwrap()
        .insert(key.into(), ResultEntry::new());
    let server = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}/sample", server.local_addr().unwrap());
    let responder = tokio::spawn(async move {
        for _ in 0..2 {
            let (mut stream, _) = server.accept().await.unwrap();
            let mut request = [0; 4096];
            let mut used = 0;
            while !request[..used].ends_with(b"\r\n\r\n") {
                let n = stream.read(&mut request[used..]).await.unwrap();
                assert!(n > 0, "incomplete loopback request");
                used += n;
            }
            stream.write_all(b"HTTP/1.1 200 OK\r\nContent-Type: image/jpeg\r\nContent-Length: 5\r\nConnection: close\r\n\r\nphoto").await.unwrap();
        }
    });
    fs::write(root.join("1_meta.txt"), "Model: Private").unwrap();
    fs::write(root.join("2.png"), "unrelated").unwrap();
    let items: Vec<_> = (1..=2).map(|id| serde_json::json!({"id":id, "url":url, "type":"image", "meta":{"Model":"Fixture"}})).collect();
    worker
        .process_api_items(&items, root, None, Some(key), None)
        .await;
    let summary = worker.summary();
    assert_eq!(
        (summary.downloaded, summary.skipped, summary.no_meta),
        (2, 0, 0)
    );
    assert_eq!((summary.sidecar_conflicts, summary.sidecar_errors), (1, 0));
    assert!(summary.output_warning().contains("1 already existed"));
    responder.await.unwrap();
    worker.sort_images_by_model_name(root);
    assert_eq!(
        fs::read(root.join("1_meta.txt")).unwrap(),
        b"Model: Private"
    );
    assert_eq!(fs::read(root.join("1.jpeg")).unwrap(), b"photo");
    assert_eq!(fs::read(root.join("2.png")).unwrap(), b"unrelated");
    assert_eq!(fs::read(root.join("Fixture/2.jpeg")).unwrap(), b"photo");
    assert!(root.join("Fixture/2_meta.txt").is_file());
    worker
        .process_api_items(&items, root, None, Some(key), None)
        .await;
    assert_eq!(
        worker
            .skipped_reasons
            .lock()
            .unwrap()
            .get("Already tracked"),
        Some(&2)
    );
    worker.record_sidecar(
        root.join("3.jpeg"),
        Err(std::io::Error::other("simulated write error")),
    );
    let summary = worker.summary();
    assert_eq!((summary.sidecar_conflicts, summary.sidecar_errors), (1, 1));
    assert!(summary.output_warning().contains("1 failed"));
}

#[test]
fn tag_reports_preserve_existing_files_and_surface_output_and_query_errors() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    let mut cfg = Config::new(Mode::Tag, vec!["sample".into()]);
    cfg.output_dir = root.to_owned();
    cfg.db_path = root.join("test.sqlite");
    let worker = Downloader::new_with(cfg, None, Default::default()).unwrap();
    worker
        .tag_model_mapping
        .lock()
        .unwrap()
        .insert("sample".into(), vec![]);
    worker.db.mark_downloaded(
        "42",
        "42.jpg",
        "full",
        &["sample".into()],
        None,
        Some("a,b"),
        None,
    );
    let dir = root.join("sample");
    worker.write_tag_summaries(root);
    let original = fs::read_dir(&dir).unwrap().next().unwrap().unwrap().path();
    let content = fs::read_to_string(&original).unwrap();
    assert!(content.contains("sample,,\"a,b\""));
    fs::write(&original, "edits").unwrap();
    worker.write_tag_summaries(root);
    assert_eq!(fs::read_to_string(&original).unwrap(), "edits");
    assert!(
        fs::read_dir(&dir)
            .unwrap()
            .any(|e| fs::read_to_string(e.unwrap().path()).unwrap() == content)
    );
    assert!(worker.summary().output_warning().is_empty());
    worker.write_tag_summaries(&original);
    assert_eq!(
        worker.summary().output_warning(),
        " · CSV reports: 1 failed"
    );
    rusqlite::Connection::open(root.join("test.sqlite"))
        .unwrap()
        .execute_batch("DROP TABLE image_tags")
        .unwrap();
    worker.write_tag_summaries(root);
    assert_eq!(worker.summary().report_errors, 2);
    assert_eq!(fs::read_dir(dir).unwrap().count(), 2);
}
