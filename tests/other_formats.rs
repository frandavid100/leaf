//! Passwords, and documents in formats other than DOCX and ODT.
use serde_json::json;
use std::path::PathBuf;
use wordcraft_doc::{Document, StoryRef};
use wordcraft_engine::{Session, io};
use wordcraft_gnome::{can_open, open_document, open_protected, saving, templates};

fn folder(name: &str) -> PathBuf {
    let folder = std::env::temp_dir().join(format!("leaf-formats-{name}-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    folder
}
fn body(s: &Session) -> String {
    s.doc.plain_text(StoryRef::Body)
}

#[test]
fn a_password_encrypts_the_file_until_it_is_removed() {
    let folder = folder("password");
    for extension in ["docx", "odt"] {
        let path = folder.join(format!("secret.{extension}"));
        let mut s = Session::new(Document::from_text("a very private matter"));
        saving::set_password(&mut s, Some("contraseña")).unwrap();
        assert!(s.dirty, "the change must be saved");
        saving::save(&mut s, &path).unwrap();
        let error = open_document(&path).err().unwrap();
        assert!(io::needs_password(&error), "{error}");
        let error = open_protected(&path, Some("other")).err().unwrap();
        assert!(io::wrong_password(&error), "{error}");
        let mut opened = open_protected(&path, Some("contraseña")).unwrap();
        assert!(body(&opened).contains("private matter"));
        // Saving again keeps it, and a template would not.
        opened.run("text.insert", &json!({"text": "x"})).unwrap();
        saving::save(&mut opened, &path).unwrap();
        assert!(open_document(&path).is_err());
        assert!(templates::save(&opened, &folder.join("t.dotx")).is_err());
        assert!(!folder.join("t.dotx").exists());
        saving::set_password(&mut opened, None).unwrap();
        saving::save(&mut opened, &path).unwrap();
        assert!(body(&open_document(&path).unwrap()).contains("private matter"));
    }
    std::fs::remove_dir_all(folder).unwrap();
}

#[test]
fn other_formats_are_exported_as_copies_and_opened_as_new_documents() {
    let folder = folder("formats");
    let mut s = Session::new(Document::from_text("Title\nSome bold text with ñ and €"));
    s.run("styles.apply", &json!({"style": "Heading1"}))
        .unwrap();
    let before = (s.path.clone(), s.dirty, s.rev());
    for extension in saving::EXPORTED {
        let path = folder.join(format!("copy.{extension}"));
        saving::export(&s, &path).unwrap();
        assert_eq!((s.path.clone(), s.dirty, s.rev()), before, "{extension}");
        let written = std::fs::read(&path).unwrap();
        assert!(can_open(&path));
        let mut opened = open_document(&path).unwrap();
        assert!(body(&opened).contains("text with ñ and €"), "{extension}");
        assert_eq!(opened.path, None, "saving must not write over {extension}");
        assert!(saving::save(&mut opened, &path).is_err());
        assert_eq!(std::fs::read(&path).unwrap(), written);
        if extension != "txt" {
            let first = &opened.doc.para_paths(StoryRef::Body)[0];
            let style = &opened.doc.para(StoryRef::Body, first).unwrap().props.style;
            assert_eq!(style.as_deref(), Some("Heading1"), "{extension}");
        }
    }
    assert!(saving::export(&s, &folder.join("copy.docx")).is_err());
    assert!(saving::export_as(&s, &folder.join("copy.docx"), "rtf").is_err());
    assert!(!folder.join("copy.docx").exists());
    // The format chosen first is used when the name says none, and that name stays.
    let unnamed = folder.join("copy v1.2");
    saving::export_as(&s, &unnamed, "rtf").unwrap();
    assert!(std::fs::read(&unnamed).unwrap().starts_with(b"{\\rtf"));
    let other = folder.join("other.MD");
    saving::export_as(&s, &other, "rtf").unwrap();
    assert!(std::fs::read(&other).unwrap().starts_with(b"# Title"));
    assert!(!can_open(&folder.join("a.exe")));
    std::fs::remove_dir_all(folder).unwrap();
}

/// `old-table.doc` was made for this test: a table whose second row, stored as Word sometimes
/// does, as cells inserted and then sized, has its division in another place.
#[test]
fn an_older_word_file_opens_as_a_new_document_with_its_table() {
    let folder = folder("older");
    let path = folder.join("table.doc");
    let original = include_bytes!("fixtures/old-table.doc");
    std::fs::write(&path, original).unwrap();
    let mut s = open_document(&path).unwrap();
    assert_eq!(s.path, None);
    assert!(saving::save(&mut s, &path).is_err());
    assert_eq!(std::fs::read(&path).unwrap(), original);

    let spans = |s: &Session| -> Vec<Vec<u32>> {
        let table = s.doc.body.iter().find_map(|b| b.as_table()).unwrap();
        let cells = |r: &wordcraft_doc::Row| r.cells.iter().map(|c| c.props.span).collect();
        table.rows.iter().map(cells).collect()
    };
    assert_eq!(spans(&s), [[1, 3], [2, 1]].map(Vec::from));
    let copy = folder.join("table.docx");
    saving::save(&mut s, &copy).unwrap();
    assert_eq!(spans(&open_document(&copy).unwrap()), spans(&s));
    assert!(body(&s).contains("tail"));
    std::fs::remove_dir_all(folder).unwrap();
}
