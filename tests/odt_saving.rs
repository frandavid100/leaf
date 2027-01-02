//! Saving as ODT keeps what OpenDocument has no form for, and says what other applications
//! won't show.
use serde_json::json;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use wordcraft_doc::Document;
use wordcraft_engine::Session;
use wordcraft_gnome::losses::{self, Part};
use wordcraft_gnome::{
    editing::{self, Edit},
    open_document, saving,
};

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
            r#"<text:drop-down text:name="d"><text:label text:value="a"/>a</text:drop-down><text:database-display text:table-name="t" text:table-type="table" text:column-name="c">2</text:database-display><draw:frame svg:width="1in" svg:height="1in" text:anchor-type="as-char"><draw:image xlink:href="Pictures/drawing.svm"/></draw:frame>"#,
        )
    });
    // The list is a content control; the picture's format can't be read.
    assert_eq!(lost(&path), [Part::Fields, Part::Images]);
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

/// Things other applications write inside one another, after editing beside them.
#[test]
fn what_other_applications_write_survives_an_edit() {
    let path = file("other.odt");
    saving::save(&mut Session::new(Document::from_text("Here")), &path).unwrap();
    rewritten(&path, |xml| {
        let at = xml.find("<office:text").unwrap();
        let (head, body) = xml.split_at(at);
        let start = body.find('>').unwrap() + 1;
        let end = body.find("</office:text>").unwrap();
        format!(
            r##"{head}{}<text:tracked-changes><text:changed-region text:id="c1" xml:id="c1"><text:deletion><office:change-info><dc:creator>Ann</dc:creator><dc:date>2026-01-02T03:04:05</dc:date></office:change-info><text:p>gone</text:p><table:table table:name="T"><table:table-column/><table:table-row><table:table-cell><text:p>removed cell</text:p></table:table-cell></table:table-row></table:table><text:p/></text:deletion></text:changed-region></text:tracked-changes><text:p>First</text:p><text:table-of-content text:name="TOC"><text:table-of-content-source text:outline-level="2"/><text:index-body><text:index-title text:name="H"><text:p>My contents</text:p></text:index-title><text:p>A chapter nobody wrote<text:tab/>7</text:p></text:index-body></text:table-of-content><text:p>Box<draw:frame svg:width="2in" svg:height="1in" text:anchor-type="as-char"><draw:text-box><text:p>outer text<office:annotation><dc:creator>Ann</dc:creator><text:p>remark in the box</text:p></office:annotation><draw:frame svg:width="1in" svg:height="0.5in" text:anchor-type="as-char"><draw:text-box><text:p>inner text</text:p></draw:text-box></draw:frame></text:p></draw:text-box></draw:frame></text:p><text:p>Pick <text:drop-down text:name="d"><text:label text:value="red"/><text:label text:value="blue" text:current-selected="true"/>blue</text:drop-down></text:p><text:p>Before<text:change text:change-id="c1"/>after</text:p>{}"##,
            &body[..start],
            &body[end..],
        )
    });
    assert_eq!(lost(&path), []);
    let mut session = open_document(&path).unwrap();
    editing::apply(&mut session, Edit::Insert("Edited ".into())).unwrap();
    saving::save(&mut session, &path).unwrap();
    let mut content = String::new();
    zip::ZipArchive::new(std::fs::File::open(&path).unwrap())
        .unwrap()
        .by_name("content.xml")
        .unwrap()
        .read_to_string(&mut content)
        .unwrap();
    for kept in [
        "Edited",
        "My contents",
        "A chapter nobody wrote",
        "outer text",
        "inner text",
        "remark in the box",
        "blue",
        "red",
        "gone",
        "removed cell",
    ] {
        assert!(content.contains(kept), "{kept} is missing: {content}");
    }
    std::fs::remove_file(path).unwrap();
}
