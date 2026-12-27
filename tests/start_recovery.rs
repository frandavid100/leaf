use std::{
    path::{Path, PathBuf},
    sync::Arc,
    time::{Duration, Instant},
};
use wordcraft_doc::{Document, StoryRef};
use wordcraft_engine::Session;
use wordcraft_gnome::recovery;

fn seed(root: &Path) {
    seed_named(root, "Notas.docx");
}
fn seed_named(root: &Path, name: &str) {
    drop(seed_live(root, name));
}
fn seed_live(root: &Path, name: &str) -> Session {
    let before = copies(root).len();
    let mut session = Session::new(Document::new());
    session
        .enable_recovery(root.into(), Arc::new(|| {}))
        .unwrap();
    session.path = Some(PathBuf::from(name));
    session
        .run(
            "text.insert",
            &serde_json::json!({"text":"Recovered text ñ"}),
        )
        .unwrap();
    let deadline = Instant::now() + Duration::from_secs(15);
    loop {
        session.recovery_tick();
        if session.recovery_ready() && !session.recovery_busy() && copies(root).len() > before {
            break;
        }
        assert!(Instant::now() < deadline);
        std::thread::sleep(Duration::from_millis(10));
    }
    session
}
fn copies(root: &Path) -> Vec<Vec<u8>> {
    let mut files = std::fs::read_dir(root)
        .unwrap()
        .filter_map(Result::ok)
        .filter_map(|e| std::fs::read_dir(e.path()).ok())
        .flatten()
        .filter_map(Result::ok)
        .filter(|e| e.path().extension().is_some_and(|e| e == "json"))
        .map(|e| e.path())
        .collect::<Vec<_>>();
    files.sort();
    files.iter().map(|p| std::fs::read(p).unwrap()).collect()
}
#[test]
fn pending_listing_and_dropped_restore_preserve_original_copies() {
    let root = std::env::temp_dir().join(format!("leaf-start-recovery-{}", std::process::id()));
    std::fs::create_dir_all(&root).unwrap();
    assert!(recovery::inventory(&root).unwrap().documents.is_empty());
    seed(&root);
    let before = copies(&root);
    assert!(!before.is_empty());
    let inventory = recovery::inventory(&root).unwrap();
    assert!(inventory.warning.is_none());
    assert_eq!(inventory.documents.len(), 1);
    assert_eq!(inventory.documents[0].name, "Notas.docx");
    let id = &inventory.documents[0].id;
    let preview = recovery::preview(&root, id, &inventory.documents[0].saved_at).unwrap();
    assert_eq!(copies(&root), before);
    assert_eq!(recovery::inventory(&root).unwrap().documents.len(), 1);
    assert!(recovery::preview(&root, id, "stale timestamp").is_err());
    assert!(recovery::preview(&root, "../escape", "").is_err());
    assert!(recovery::restore(&root, "missing").is_err());
    assert_eq!(copies(&root), before);
    let mut restored = recovery::restore(&root, id).unwrap();
    let rendered = wordcraft_gnome::templates::page_preview(&mut restored).unwrap();
    assert_eq!(
        (preview.width, preview.height),
        (rendered.width, rendered.height)
    );
    assert_eq!(preview.rgba, rendered.rgba, "unsaved snapshot first page");
    assert_eq!(restored.doc.plain_text(StoryRef::Body), "Recovered text ñ");
    assert!(restored.dirty && restored.path.is_none());
    assert!(
        recovery::inventory(&root).unwrap().documents.is_empty(),
        "live recovered copy is locked"
    );
    assert_eq!(copies(&root), before);
    drop(restored); // A stale asynchronous UI result must retain the recovery data.
    assert_eq!(recovery::inventory(&root).unwrap().documents.len(), 1);
    assert_eq!(copies(&root), before);
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn confirmed_discard_rejects_stale_and_live_records_and_preserves_other_drafts() {
    let root = std::env::temp_dir().join(format!(
        "leaf-discard-recovery-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir_all(&root).unwrap();
    seed(&root);
    seed_named(&root, "Other draft.docx");
    let records = recovery::inventory(&root).unwrap().documents;
    assert_eq!(records.len(), 2);
    let (first, second) = (&records[0], &records[1]);
    let before = copies(&root);
    assert!(recovery::discard(&root, &first.id, "stale snapshot").is_err());
    assert!(recovery::discard(&root, "../escape", &first.saved_at).is_err());
    assert_eq!(copies(&root), before);
    let live = recovery::restore(&root, &first.id).unwrap();
    assert!(recovery::discard(&root, &first.id, &first.saved_at).is_err());
    assert_eq!(copies(&root), before);
    drop(live);
    recovery::discard(&root, &first.id, &first.saved_at).unwrap();
    let remaining = recovery::inventory(&root).unwrap().documents;
    assert_eq!(remaining.len(), 1);
    assert_eq!(remaining[0].id, second.id);
    assert!(!root.join(&first.id).exists());
    let restored = recovery::restore(&root, &second.id).unwrap();
    assert_eq!(restored.doc.plain_text(StoryRef::Body), "Recovered text ñ");
    drop(restored);
    assert_eq!(recovery::inventory(&root).unwrap().documents.len(), 1);
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn live_snapshots_are_hidden_and_normal_save_or_discard_never_offers_recovery() {
    let root = std::env::temp_dir().join(format!("leaf-live-recovery-{}", std::process::id()));
    std::fs::create_dir_all(&root).unwrap();
    seed_named(&root, "Interrupted.docx");
    let pending = recovery::inventory(&root).unwrap().documents;
    assert_eq!(pending.len(), 1);
    let mut live = seed_live(&root, "Live.docx");
    // Inventory is independent, as with another tab or another window. A
    // cancelled close leaves precisely this live ownership and dirty state.
    for _ in 0..3 {
        let listed = recovery::inventory(&root).unwrap().documents;
        assert_eq!(listed.len(), 1);
        assert_eq!(listed[0].id, pending[0].id);
        live.recovery_tick();
    }
    let path = root.with_extension("saved.docx");
    wordcraft_gnome::saving::save(&mut live, &path).unwrap();
    live.finish_recovery();
    drop(live);
    assert_eq!(recovery::inventory(&root).unwrap().documents.len(), 1);
    let mut discarded = seed_live(&root, "Discarded.docx");
    discarded.discard_recovery_copy();
    discarded.finish_recovery();
    drop(discarded);
    assert_eq!(recovery::inventory(&root).unwrap().documents.len(), 1);
    let crash = seed_live(&root, "Crashed.docx");
    assert_eq!(recovery::inventory(&root).unwrap().documents.len(), 1);
    drop(crash); // Equivalent record ownership release to an interrupted process.
    let listed = recovery::inventory(&root).unwrap().documents;
    assert_eq!(listed.len(), 2);
    assert!(listed.iter().any(|d| d.name == "Crashed.docx"));
    let mut clean = Session::new(Document::new());
    clean
        .enable_recovery(root.clone(), Arc::new(|| {}))
        .unwrap();
    for _ in 0..30 {
        clean.recovery_tick();
        std::thread::sleep(Duration::from_millis(10));
    }
    clean.finish_recovery();
    drop(clean);
    assert_eq!(recovery::inventory(&root).unwrap().documents.len(), 2);
    std::fs::remove_file(path).unwrap();
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn untouched_template_leaves_no_recovery_copy() {
    let root = std::env::temp_dir().join(format!("leaf-template-recovery-{}", std::process::id()));
    std::fs::create_dir_all(&root).unwrap();
    let path = root.with_extension("template.docx");
    let mut source = Session::new(Document::from_text("Template"));
    wordcraft_gnome::saving::save(&mut source, &path).unwrap();
    let mut session = wordcraft_gnome::templates::open(&path).unwrap();
    session
        .enable_recovery(root.clone(), Arc::new(|| {}))
        .unwrap();
    // The first copy is due ten seconds after the document opens.
    let deadline = Instant::now() + Duration::from_secs(12);
    while Instant::now() < deadline {
        session.recovery_tick();
        std::thread::sleep(Duration::from_millis(20));
    }
    assert!(session.recovery_ready() && session.recovery_error().is_none());
    assert!(copies(&root).is_empty());
    session.finish_recovery();
    drop(session);
    assert!(recovery::inventory(&root).unwrap().documents.is_empty());
    std::fs::remove_file(path).unwrap();
    std::fs::remove_dir_all(root).unwrap();
}
