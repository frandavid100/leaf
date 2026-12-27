use serde_json::json;
use wordcraft_doc::{Document, StoryRef};
use wordcraft_engine::Session;
#[test]
fn literal_search_replace_is_undoable() {
    let mut s = Session::new(Document::from_text("Hola ñ Hola"));
    let found = s
        .run("edit.find", &json!({"text":"Hola","special":false}))
        .unwrap();
    assert_eq!(found["count"], 2);
    s.run(
        "edit.replaceAll",
        &json!({"text":"Hola","with":"Adiós","special":false}),
    )
    .unwrap();
    assert_eq!(s.doc.plain_text(StoryRef::Body), "Adiós ñ Adiós");
    s.run("edit.undo", &json!({})).unwrap();
    assert_eq!(s.doc.plain_text(StoryRef::Body), "Hola ñ Hola");
}
/// A real exit releases the record's lock with the process. Dropping the session only tells its
/// worker thread to stop, and the next session scans once, skipping records still locked after
/// 100 ms. So wait for the old worker, as the exit this test simulates would.
fn wait_for_released_record(root: &std::path::Path) {
    let lock = std::fs::read_dir(root)
        .unwrap()
        .filter_map(Result::ok)
        .map(|x| x.path().join("owner.lock"))
        .find(|x| x.is_file())
        .expect("the recovery record has no owner lock");
    let file = std::fs::File::open(lock).unwrap();
    let end = std::time::Instant::now() + std::time::Duration::from_secs(5);
    while file.try_lock().is_err() {
        assert!(
            std::time::Instant::now() < end,
            "the dropped session still holds its recovery record"
        );
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
}
#[test]
fn engine_recovery_keeps_an_unsaved_document_and_discards_on_request() {
    let root = std::env::temp_dir().join(format!("gnome-recovery-{}", std::process::id()));
    std::fs::create_dir_all(&root).unwrap();
    let mut s = Session::new(Document::new());
    s.enable_recovery(root.clone(), std::sync::Arc::new(|| {}))
        .unwrap();
    s.run("text.insert", &json!({"text":"Recuperar ñ"}))
        .unwrap();
    let end = std::time::Instant::now() + std::time::Duration::from_secs(15);
    loop {
        s.recovery_tick();
        let records = std::fs::read_dir(&root)
            .unwrap()
            .filter_map(Result::ok)
            .filter_map(|x| std::fs::read_dir(x.path()).ok())
            .flatten()
            .filter_map(Result::ok)
            .filter(|x| x.path().extension().is_some_and(|e| e == "json"))
            .count();
        if s.recovery_ready() && !s.recovery_busy() && records > 0 {
            break;
        }
        assert!(std::time::Instant::now() < end, "no recovery snapshot");
        std::thread::sleep(std::time::Duration::from_millis(30));
    }
    drop(s); // Simulate a host exit without explicit save or discard.
    wait_for_released_record(&root);
    let mut s = Session::new(Document::new());
    s.enable_recovery(root.clone(), std::sync::Arc::new(|| {}))
        .unwrap();
    let end = std::time::Instant::now() + std::time::Duration::from_secs(5);
    loop {
        s.recovery_tick();
        if s.recovery_ready() && !s.recovery_documents().is_empty() {
            break;
        }
        assert!(
            std::time::Instant::now() < end,
            "no recovery record after restart"
        );
        std::thread::sleep(std::time::Duration::from_millis(30));
    }
    let id = s.recovery_documents()[0].id.clone();
    s.run("file.recover", &json!({"restore":id})).unwrap();
    loop {
        s.recovery_tick();
        if s.doc.plain_text(StoryRef::Body) == "Recuperar ñ" {
            break;
        }
        assert!(std::time::Instant::now() < end, "restore did not finish");
        std::thread::sleep(std::time::Duration::from_millis(30));
    }
    assert!(s.dirty);
    s.discard_recovery_copy();
    s.finish_recovery();
    drop(s);
    std::fs::remove_dir_all(root).unwrap();
}
