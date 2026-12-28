//! Reopening where a document was left, plain text, and stepping through matches.
use std::path::{Path, PathBuf};
use wordcraft_doc::{Document, Pos, StoryRef};
use wordcraft_engine::Session;
use wordcraft_gnome::{open_document, places, saving, search, selection::set_caret};

fn folder(name: &str) -> PathBuf {
    let folder = std::env::temp_dir().join(format!("leaf-{name}-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    folder
}
fn state(folder: &Path) {
    // SAFETY: the only test in this file that reads or changes the environment.
    unsafe { std::env::set_var("XDG_STATE_HOME", folder) };
}

#[test]
fn a_document_returns_to_its_place() {
    let folder = folder("places");
    state(&folder);
    let path = folder.join("a.docx");
    let mut s = Session::new(Document::from_text("uno\ndos\ntrés"));
    saving::save(&mut s, &path).unwrap();
    set_caret(&mut s, &Pos::body(2, 2), false).unwrap();
    places::remember(&s, &path);

    let mut again = open_document(&path).unwrap();
    assert!(places::restore(&mut again, &path));
    assert_eq!(again.sel.focus, Pos::body(2, 2));
    assert_eq!(again.rev(), open_document(&path).unwrap().rev(), "no edit");

    // Another program shortened the file, or left the offset inside a letter.
    for text in ["uno", "uno\ndos\nxé"] {
        let mut other = Session::new(Document::from_text(text));
        assert!(!places::restore(&mut other, &path), "{text}");
        assert_eq!(other.sel.focus, Pos::body(0, 0));
    }
    // Leaving it at the start, or clearing the list, forgets the place.
    set_caret(&mut s, &Pos::body(0, 0), false).unwrap();
    places::remember(&s, &path);
    assert!(!places::restore(&mut again, &path));
    set_caret(&mut s, &Pos::body(1, 1), false).unwrap();
    places::remember(&s, &path);
    places::forget_all();
    assert!(!places::restore(&mut again, &path));
}

#[test]
fn plain_text_opens_as_a_new_document() {
    let folder = folder("text");
    for (name, bytes) in [
        ("utf8.txt", "Año\nniño\n".as_bytes()),
        ("windows.TXT", b"A\xf1o\r\nni\xf1o\r\n".as_slice()),
    ] {
        let path = folder.join(name);
        std::fs::write(&path, bytes).unwrap();
        let mut s = open_document(&path).unwrap();
        let text = s.doc.plain_text(StoryRef::Body);
        assert_eq!(text.trim_end(), "Año\nniño", "{name}");
        assert_eq!(s.path, None, "nothing saves over the text");
        assert!(saving::save(&mut s, &path).is_err());
        assert_eq!(std::fs::read(&path).unwrap(), bytes);
    }
    assert!(open_document(&folder.join("missing.txt")).is_err());
}

#[test]
fn matches_follow_the_caret_and_go_round() {
    let mut s = Session::new(Document::from_text("casa\notra casa\ncasa"));
    let hits = search::query_with(&mut s, "casa", &Default::default(), None).unwrap();
    assert_eq!(hits.len(), 3);
    set_caret(&mut s, &Pos::body(1, 2), false).unwrap();
    assert_eq!(search::from_caret(&s, &hits, true), Some(1));
    assert_eq!(search::from_caret(&s, &hits, false), Some(0));
    let mut seen = Vec::new();
    for _ in 0..4 {
        let next = search::from_caret(&s, &hits, true).unwrap();
        search::select(&mut s, &hits[next]).unwrap();
        seen.push(next);
    }
    assert_eq!(seen, [1, 2, 0, 1]);
    assert_eq!(search::from_caret(&s, &hits, false), Some(0));
    assert_eq!(search::from_caret(&s, &[], true), None);
}
