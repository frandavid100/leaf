//! Saving as ODT keeps what OpenDocument has no form for, and says what other applications
//! won't show.
use serde_json::json;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use wordcraft_doc::Document;
use wordcraft_engine::Session;
use wordcraft_gnome::losses::{self, Part};
use wordcraft_gnome::{open_document, saving};

fn file(name: &str) -> PathBuf {
    std::env::temp_dir().join(format!("leaf-odt-{}-{name}", std::process::id()))
}

/// The ODT file with `change` made in its content, as another application writes it: without
/// the files only Leaf knows.
fn rewritten(path: &Path, change: impl Fn(String) -> String) {
    let bytes = std::fs::read(path).unwrap();
    let mut package = zip::ZipArchive::new(std::io::Cursor::new(bytes)).unwrap();
    let mut out = zip::ZipWriter::new(std::fs::File::create(path).unwrap());
    let options = zip::write::SimpleFileOptions::default();
    for i in 0..package.len() {
        let mut part = package.by_index(i).unwrap();
        let name = part.name().unwrap().into_owned();
        if name.starts_with("Leaf/") {
            continue;
        }
        let mut data = Vec::new();
        part.read_to_end(&mut data).unwrap();
        if name == "content.xml" {
            data = change(String::from_utf8(data).unwrap()).into_bytes();
        }
        out.start_file(name, options).unwrap();
        out.write_all(&data).unwrap();
    }
    out.finish().unwrap();
}

fn lost(path: &Path) -> Vec<Part> {
    let session = open_document(path).unwrap();
    losses::lost(&losses::in_file(path), &session.doc, true)
}

/// A document with things OpenDocument has no form for.
fn session() -> Session {
    let mut s = Session::new(Document::from_text("One\nTwo"));
    s.run("layout.break", &json!({"kind": "oddPage"})).unwrap();
    s.run("layout.lineNumbers", &json!({"mode": "continuous"}))
        .unwrap();
    s.run("review.trackChanges", &json!({"value": true}))
        .unwrap();
    s.run("select.all", &json!({})).unwrap();
    s.run("format.bold", &json!({})).unwrap();
    s
}

#[test]
fn the_document_comes_back_from_odt_as_it_was() {
    let mut s = session();
    let path = file("whole.odt");
    saving::save(&mut s, &path).unwrap();
    let mut back = open_document(&path).unwrap();
    assert_eq!(back.doc, s.doc);
    // Edited and saved again, it is the edited one.
    back.run("text.insert", &json!({"text": "Three"})).unwrap();
    saving::save(&mut back, &path).unwrap();
    assert_eq!(open_document(&path).unwrap().doc, back.doc);
    std::fs::remove_file(path).unwrap();
}

#[test]
fn what_other_applications_will_not_show_is_said() {
    let mut s = session();
    assert!(losses::only_for_leaf(&s.doc).contains(&Part::PageSetup));
    s.run(
        "insert.field",
        &json!({"instr": "MERGEFIELD Name", "result": "Ana"}),
    )
    .unwrap();
    assert!(losses::only_for_leaf(&s.doc).contains(&Part::Fields));
    // Text, lists, tables, comments and notes have their form in ODT.
    let mut plain = Session::new(Document::from_text("One\nTwo"));
    plain
        .run("insert.table", &json!({"rows": 2, "cols": 2}))
        .unwrap();
    plain
        .run("references.footnote", &json!({"text": "Note"}))
        .unwrap();
    assert_eq!(losses::only_for_leaf(&plain.doc), []);
}

/// Fails when Leaf starts to keep one of these: then the notice goes away by itself.
#[test]
fn what_leaf_does_not_know_in_an_odt_is_reported() {
    let path = file("foreign.odt");
    saving::save(
        &mut Session::new(Document::from_text("Between fields")),
        &path,
    )
    .unwrap();
    rewritten(&path, |xml| {
        xml.replace(
            "Between fields",
            r#"<text:drop-down text:name="d"><text:label text:value="a"/>a</text:drop-down><text:database-display text:table-name="t" text:table-type="table" text:column-name="c">2</text:database-display>"#,
        )
    });
    assert_eq!(lost(&path), [Part::FormFields, Part::Fields]);
    // What the file says isn't confused with what Leaf writes itself.
    let own = file("own.odt");
    let mut s = Session::new(Document::from_text("Text"));
    s.run("insert.pageNumber", &json!({"where": "footer"}))
        .unwrap();
    saving::save(&mut s, &own).unwrap();
    rewritten(&own, |xml| xml);
    assert_eq!(lost(&own), []);
    std::fs::remove_file(path).unwrap();
    std::fs::remove_file(own).unwrap();
}
