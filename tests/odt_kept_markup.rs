//! What an ODT file says and WordCraft has no place for survives a normal save from Leaf.
use serde_json::json;
use std::path::PathBuf;
use wordcraft_doc::{Pos, StoryRef};
use wordcraft_engine::Session;
use wordcraft_gnome::{header_footer, open_document, saving, selection, styles};

const TITLE_BORDER: &str = r##"fo:border-bottom="0.99pt solid #4f81bd""##;

struct Dir(PathBuf);
impl Dir {
    fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("leaf-kept-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        Self(dir)
    }
}
impl Drop for Dir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn open() -> Session {
    let fixture = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/fixtures/odt-kept-markup.odt"
    );
    open_document(fixture.as_ref()).unwrap()
}

/// Save `s` as Leaf does and return the XML of the file, opened again and written as one text.
fn saved(s: &mut Session, dir: &Dir) -> String {
    let path = dir.0.join("saved.odt");
    saving::save(s, &path).unwrap();
    let again = open_document(&path).unwrap();
    xml(&again)
}

fn xml(s: &Session) -> String {
    String::from_utf8(wordcraft_engine::io::save_bytes("saved.fodt", &s.doc).unwrap()).unwrap()
}

/// The part of `xml` from `start` up to `end`.
fn element<'a>(xml: &'a str, start: &str, end: &str) -> &'a str {
    let from = xml
        .find(start)
        .unwrap_or_else(|| panic!("{start} is missing:\n{xml}"));
    let len = xml[from..].find(end).unwrap();
    &xml[from..from + len]
}

fn insert(s: &mut Session, block: usize, text: &str) {
    selection::set_caret(s, &Pos::body(block, 0), false).unwrap();
    s.run("text.insert", &json!({"text": text})).unwrap();
}

fn assert_kept(xml: &str) {
    let title = element(xml, r#"<style:style style:name="Title""#, "</style:style>");
    assert!(title.contains(TITLE_BORDER), "{title}");
    assert!(title.contains(r#"fo:padding-bottom="0.14cm""#), "{title}");
    let bullet = element(
        xml,
        r#"<text:list-style style:name="Bullets""#,
        "</text:list-style>",
    );
    assert!(bullet.contains(r#"style:font-name="Symbol""#), "{bullet}");
    assert!(bullet.contains('\u{f0b7}'), "{bullet}");
    assert!(xml.contains(r#"<style:font-face style:name="Symbol""#));
    assert!(xml.contains(r#"style:display-name="Unused Look""#));
    let footer = element(xml, "<style:footer-style>", "</style:footer-style>");
    assert!(footer.contains(r#"fo:margin-top="1.17cm""#), "{footer}");
    assert!(
        footer.contains(r#"style:dynamic-spacing="true""#),
        "{footer}"
    );
}

#[test]
fn styles_bullets_and_footer_survive_saving_with_and_without_an_edit() {
    let dir = Dir::new("edit");
    let mut s = open();
    assert_kept(&saved(&mut s, &dir));
    insert(&mut s, 1, "Hello. ");
    let xml = saved(&mut s, &dir);
    assert_kept(&xml);
    assert!(xml.contains("Hello. First paragraph."));
    // Saving again, and undoing, still start from the same file.
    s.run("edit.undo", &json!({})).unwrap();
    let xml = saved(&mut s, &dir);
    assert_kept(&xml);
    assert!(!xml.contains("Hello"));
}

#[test]
fn equal_paragraphs_keep_their_own_section() {
    let dir = Dir::new("sections");
    let mut s = open();
    insert(&mut s, 1, "Hello. ");
    let xml = saved(&mut s, &dir);
    let section = element(&xml, "<text:section", "</text:section>");
    assert_eq!(section.matches("Same words").count(), 1, "{section}");
    assert!(!section.contains("Last paragraph"), "{section}");
    let before = &xml[..xml.find("<text:section").unwrap()];
    assert_eq!(before.matches("Same words").count(), 1, "{before}");
}

#[test]
fn changes_win_over_what_the_file_said() {
    let dir = Dir::new("changes");
    let mut s = open();
    // A style changed in Leaf is written changed.
    s.run(
        "styles.modify",
        &json!({"style": "Title", "chr": {"italic": true}}),
    )
    .unwrap();
    // So is formatting, a new style, and a deleted paragraph.
    selection::select_range(&mut s, &Pos::body(1, 0), &Pos::body(1, 5)).unwrap();
    s.run("format.bold", &json!({})).unwrap();
    selection::set_caret(&mut s, &Pos::body(5, 0), false).unwrap();
    let new = styles::edit(&mut s, styles::Edit::Create("Mine".into())).unwrap();
    styles::edit(&mut s, styles::Edit::Apply(new.unwrap())).unwrap();
    // And the footer.
    header_footer::enter(&mut s, 0, header_footer::Region::Footer).unwrap();
    s.run("text.insert", &json!({"text": "New"})).unwrap();
    header_footer::close(&mut s).unwrap();
    let path = dir.0.join("changed.odt");
    saving::save(&mut s, &path).unwrap();
    let again = open_document(&path).unwrap();
    assert_eq!(
        again.doc.plain_text(StoryRef::Body),
        s.doc.plain_text(StoryRef::Body)
    );
    let title = again.doc.styles.styles.iter().find(|x| x.name == "Title");
    assert_eq!(title.unwrap().chr.italic, Some(true));
    let bold = again.doc.para_at(&Pos::body(1, 0)).unwrap();
    assert_eq!(bold.runs[0].props.bold, Some(true));
    assert_eq!(bold.runs[0].len, 5);
    assert!(again.doc.styles.styles.iter().any(|x| x.name == "Mine"));
    let xml = xml(&again);
    assert!(xml.contains("Page footNew"), "{xml}");
}

#[test]
fn each_open_document_keeps_its_own_file() {
    let dir = Dir::new("two");
    let mut first = open();
    let mut second = Session::new(wordcraft_doc::Document::from_text("Plain"));
    let plain = saved(&mut second, &dir);
    assert!(!plain.contains("Unused Look"));
    let mut second = open_document(&dir.0.join("saved.odt")).unwrap();
    insert(&mut second, 0, "Second ");
    insert(&mut first, 1, "Hello. ");
    let plain = saved(&mut second, &dir);
    assert!(plain.contains("Second Plain") && !plain.contains("Unused Look"));
    drop(second);
    assert_kept(&saved(&mut first, &dir));
}

#[test]
fn the_link_to_the_read_file_is_written_nowhere() {
    let dir = Dir::new("ticket");
    let mut s = open();
    let odt = saved(&mut s, &dir);
    assert!(!odt.contains("leaf-odf-kept"));
    let docx = dir.0.join("copy.docx");
    saving::save(&mut s, &docx).unwrap();
    let copy = open_document(&docx).unwrap();
    assert!(!copy.doc.passthrough.contains_key("leaf-odf-kept"));
    assert_eq!(
        copy.doc.plain_text(StoryRef::Body),
        s.doc.plain_text(StoryRef::Body)
    );
}
