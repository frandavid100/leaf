//! What Leaf says a Word file will lose, compared with what saving really leaves out.
use std::io::{Read, Write};
use std::path::PathBuf;
use wordcraft_doc::Document;
use wordcraft_gnome::losses::{self, Part};

/// A DOCX file whose body starts with `body`, and whose lists are `lists`.
fn file(name: &str, body: &str, lists: &str) -> PathBuf {
    let bytes = wordcraft_engine::io::save_bytes("a.docx", &Document::from_text("Text")).unwrap();
    let mut package = zip::ZipArchive::new(std::io::Cursor::new(bytes)).unwrap();
    let path = std::env::temp_dir().join(format!("leaf-losses-{}-{name}.docx", std::process::id()));
    let mut out = zip::ZipWriter::new(std::fs::File::create(&path).unwrap());
    let options = zip::write::SimpleFileOptions::default();
    for i in 0..package.len() {
        let mut part = package.by_index(i).unwrap();
        let name = part.name().unwrap().into_owned();
        if name == "word/numbering.xml" && !lists.is_empty() {
            continue;
        }
        let mut xml = Vec::new();
        part.read_to_end(&mut xml).unwrap();
        if name == "word/document.xml" {
            let text = String::from_utf8(xml).unwrap();
            assert!(text.contains("<w:body>"));
            xml = text
                .replace("<w:body>", &format!("<w:body>{body}"))
                .into_bytes();
        }
        out.start_file(name, options).unwrap();
        out.write_all(&xml).unwrap();
    }
    if !lists.is_empty() {
        out.start_file("word/numbering.xml", options).unwrap();
        let main = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";
        write!(
            out,
            r#"<w:numbering xmlns:w="{main}">{lists}</w:numbering>"#
        )
        .unwrap();
    }
    out.finish().unwrap();
    path
}

fn lost(path: &PathBuf) -> Vec<Part> {
    let session = wordcraft_gnome::open_document(path).unwrap();
    losses::lost(&losses::in_file(path), &session.doc, losses::is_odt(path))
}

/// Fails when the engine starts to keep one of these: then the notice goes away by itself.
#[test]
fn what_saving_leaves_out_is_reported_until_the_file_is_saved() {
    let body = r#"<w:p><w:r><w:drawing xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main"><a:pattFill prst="pct5"/><a:effectLst><a:outerShdw blurRad="1"/></a:effectLst></w:drawing></w:r></w:p>"#;
    let path = file("drawing", body, "");
    assert_eq!(lost(&path), [Part::Effects, Part::Patterns]);

    let mut session = wordcraft_gnome::open_document(&path).unwrap();
    wordcraft_gnome::saving::save(&mut session, &path).unwrap();
    assert_eq!(lost(&path), []);
    std::fs::remove_file(path).unwrap();
}

#[test]
fn picture_bullets_are_reported_only_where_a_paragraph_shows_them() {
    let lists = r#"<w:abstractNum w:abstractNumId="3"><w:lvl w:ilvl="0"><w:numFmt w:val="bullet"/><w:lvlText w:val="-"/></w:lvl><w:lvl w:ilvl="1"><w:numFmt w:val="bullet"/><w:lvlText w:val="-"/><w:lvlPicBulletId w:val="0"/></w:lvl></w:abstractNum><w:num w:numId="5"><w:abstractNumId w:val="3"/></w:num>"#;
    let item = |level: usize| {
        format!(
            r#"<w:p><w:pPr><w:numPr><w:ilvl w:val="{level}"/><w:numId w:val="5"/></w:numPr></w:pPr><w:r><w:t>One</w:t></w:r></w:p>"#
        )
    };
    let shown = file("shown", &item(1), lists);
    let unused = file("unused", &item(0), lists);
    assert!(losses::in_file(&shown).contains_key(&Part::PictureBullets));
    assert!(losses::in_file(&unused).is_empty());
    std::fs::remove_file(shown).unwrap();
    std::fs::remove_file(unused).unwrap();
}

/// Word keeps the effects that were turned off, and an older copy of every drawing.
#[test]
fn effects_turned_off_and_older_copies_are_not_reported() {
    let ns = r#"xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:a14="http://schemas.microsoft.com/office/drawing/2010/main" xmlns:mc="http://schemas.openxmlformats.org/markup-compatibility/2006" xmlns:v="urn:schemas-microsoft-com:vml""#;
    let paragraph =
        |inside: &str| format!("<w:p><w:r><w:drawing {ns}>{inside}</w:drawing></w:r></w:p>");
    let shadow = r#"<a:effectLst><a:outerShdw blurRad="1"/></a:effectLst>"#;
    let off = file(
        "off",
        &paragraph(&format!(
            r#"<a14:hiddenEffects>{shadow}</a14:hiddenEffects><mc:Fallback><v:shadow on="t"/></mc:Fallback><v:shadow color="red"/><a:camera prst="orthographicFront"/>"#
        )),
        "",
    );
    let on = file("on", &paragraph(shadow), "");
    assert!(losses::in_file(&off).is_empty());
    assert!(losses::in_file(&on).contains_key(&Part::Effects));
    std::fs::remove_file(off).unwrap();
    std::fs::remove_file(on).unwrap();
}

/// The file has two form fields and a spreadsheet, of which the reader only gives the text.
#[test]
fn older_word_files_say_what_was_not_read() {
    let file = PathBuf::from("tests/fixtures/older-form.doc");
    assert_eq!(lost(&file), [Part::EmbeddedFiles, Part::FormFields]);

    // Nothing is said of what can't be read, or of a DOCX with the wrong name.
    let other = std::env::temp_dir().join(format!("leaf-losses-{}.doc", std::process::id()));
    std::fs::write(&other, b"not a Word file").unwrap();
    assert!(losses::in_file(&other).is_empty());
    std::fs::remove_file(other).unwrap();
}
