use wordcraft_doc::Document;
use wordcraft_engine::Session;
use wordcraft_gnome::pdf_export::{Missing, export, export_if_complete};

fn folder(name: &str) -> std::path::PathBuf {
    let path = std::env::temp_dir().join(format!("leaf-{name}-{}", std::process::id()));
    std::fs::create_dir_all(&path).unwrap();
    path
}

#[test]
fn a_complete_document_is_exported_without_questions() {
    let folder = folder("pdf-complete");
    let pdf = folder.join("complete.pdf");
    let mut session = Session::new(Document::from_text("Ordinary text"));
    assert_eq!(export_if_complete(&mut session, &pdf), Ok(None));
    assert!(std::fs::read(&pdf).unwrap().starts_with(b"%PDF-"));
    std::fs::remove_dir_all(folder).unwrap();
}

#[test]
fn an_incomplete_document_is_reported_before_writing() {
    let folder = folder("pdf-missing");
    let pdf = folder.join("missing.pdf");
    // Nothing is assigned in plane 4, so no font draws this character.
    let c = '\u{40000}';
    let mut session = Session::new(Document::from_text(&format!("One {c} two {c}")));
    session
        .run(
            "insert.picture",
            &serde_json::json!({"data": PNG, "alt": "Lost"}),
        )
        .unwrap();
    session.doc.media.clear();
    let state = (session.doc.clone(), session.rev(), session.undo_depth());
    let dirty = session.dirty;
    assert_eq!(
        export_if_complete(&mut session, &pdf),
        Ok(Some(Missing {
            characters: 2,
            pictures: 1
        }))
    );
    assert!(!pdf.exists(), "nothing is written before the user decides");
    export(&mut session, &pdf).unwrap();
    assert!(std::fs::read(&pdf).unwrap().starts_with(b"%PDF-"));
    assert_eq!(
        state,
        (session.doc.clone(), session.rev(), session.undo_depth())
    );
    assert_eq!(dirty, session.dirty);
    std::fs::remove_dir_all(folder).unwrap();
}

const PNG: &str = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==";
