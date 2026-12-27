//! Issue #252: an underline that skips the spaces between words, with any line.
use serde_json::json;
use std::io::Read;
use wordcraft_doc::{Document, Pos, props::Underline};
use wordcraft_engine::Session;
use wordcraft_gnome::{history::RepeatHistory, saving, selection, text_properties};

const LINES: [&str; 8] = [
    "single",
    "double",
    "thick",
    "dotted",
    "dash",
    "wave",
    "dotDash",
    "dotDotDash",
];

fn select(s: &mut Session, block: usize, from: usize, to: usize) {
    selection::select_range(s, &Pos::body(block, from), &Pos::body(block, to)).unwrap();
}

/// One paragraph per line, "uno dos  tres" underlined by words.
fn written() -> Session {
    let text = ["uno dos  tres\tfin"; LINES.len()].join("\n");
    let mut s = Session::new(Document::from_text(&text));
    for (i, line) in LINES.iter().enumerate() {
        select(&mut s, i, 0, 17);
        s.run(
            "format.underline",
            &json!({"value":true,"style":line,"words":true}),
        )
        .unwrap();
    }
    s
}

fn lines(s: &Session) -> Vec<(Underline, bool)> {
    let mut all = Vec::new();
    for i in 0..LINES.len() {
        let p = s.doc.para_at(&Pos::body(i, 0)).unwrap();
        assert_eq!(p.text, "uno dos  tres\tfin");
        let mut runs: Vec<_> = p
            .runs
            .iter()
            .map(|r| (r.props.underline.unwrap(), r.props.skips_spaces()))
            .collect();
        runs.dedup();
        assert_eq!(runs.len(), 1, "{}: {:?}", LINES[i], p.runs);
        all.extend(runs);
    }
    all
}

fn part(package: &std::path::Path, name: &str) -> String {
    let mut zip = zip::ZipArchive::new(std::fs::File::open(package).unwrap()).unwrap();
    let mut xml = String::new();
    zip.by_name(name).unwrap().read_to_string(&mut xml).unwrap();
    xml
}

fn saved<T>(s: &mut Session, name: &str, read: impl FnOnce(&std::path::Path) -> T) -> T {
    let root = std::env::temp_dir().join(format!("leaf-words-{}-{name}", std::process::id()));
    std::fs::create_dir_all(&root).unwrap();
    let path = root.join(name);
    saving::save(s, &path).unwrap();
    let value = read(&path);
    std::fs::remove_dir_all(root).unwrap();
    value
}

#[test]
fn every_line_skips_the_spaces_after_reopening() {
    let mut s = written();
    let expected = lines(&s);
    assert!(expected.iter().all(|(_, words)| *words));
    assert_eq!(expected[0].0, Underline::Words);
    assert_eq!(expected[1].0, Underline::Double);
    for name in ["again.docx", "again.odt"] {
        let reopened = saved(&mut s, name, |path| {
            wordcraft_gnome::open_document(path).unwrap()
        });
        assert_eq!(lines(&reopened), expected, "{name}");
    }
}

#[test]
fn other_applications_see_the_same_line_in_docx_and_odt() {
    let mut s = written();
    let xml = saved(&mut s, "words.docx", |p| part(p, "word/document.xml"));
    // Word has "words" for the plain line. The rest are runs with the line and spaces without.
    // The paragraph mark has the line too, which is one more of each.
    assert_eq!(xml.matches(r#"<w:u w:val="words"/>"#).count(), 2, "{xml}");
    for line in &LINES[1..] {
        let words = format!(r#"<w:u w:val="{line}" leaf:words="{line}"/>"#);
        let spaces = format!(r#"<w:u w:val="none" leaf:words="{line}"/>"#);
        assert_eq!(xml.matches(&words).count(), 5, "{line}: {xml}");
        assert_eq!(xml.matches(&spaces).count(), 3, "{line}: {xml}");
    }
    let ignored = xml.split_once("mc:Ignorable=\"").unwrap().1;
    let ignored = ignored.split_once('"').unwrap().0;
    assert!(ignored.split(' ').any(|p| p == "leaf"), "{ignored}");
    let odt = saved(&mut s, "words.odt", |p| part(p, "content.xml"));
    assert!(odt.matches("skip-white-space").count() >= LINES.len());
}

#[test]
fn an_ordinary_document_gets_no_mark_of_its_own() {
    let mut s = Session::new(Document::from_text("uno dos"));
    select(&mut s, 0, 0, 7);
    s.run("format.underline", &json!({"style":"double"}))
        .unwrap();
    let xml = saved(&mut s, "plain.docx", |p| part(p, "word/document.xml"));
    assert!(xml.contains(r#"<w:u w:val="double"/>"#), "{xml}");
    assert!(!xml.contains("leaf"), "{xml}");
}

#[test]
fn repeating_an_underline_repeats_the_spaces_too() {
    let mut s = Session::new(Document::from_text("uno dos tres cuatro"));
    let mut history = RepeatHistory::default();
    select(&mut s, 0, 0, 7);
    s.run(
        "format.underline",
        &json!({"value":true,"style":"wave","words":true}),
    )
    .unwrap();
    history.record(&s);
    assert!(history.descriptions()[0].contains("Underline"));
    select(&mut s, 0, 8, 19);
    let depth = s.undo_depth();
    assert!(history.repeat_recent(&mut s, 1).unwrap());
    assert_eq!(s.undo_depth(), depth + 1);
    let props = text_properties::selected_resolved(&s);
    assert!(
        props
            .iter()
            .all(|p| p.underline == Underline::Wave && p.underline_words)
    );
    assert!(
        !history.repeat_recent(&mut s, 1).unwrap(),
        "nothing to change"
    );
    // A continuous line over it takes the spaces back.
    select(&mut s, 0, 0, 3);
    s.run("format.underline", &json!({"value":true,"style":"wave"}))
        .unwrap();
    history.record(&s);
    select(&mut s, 0, 8, 19);
    assert!(history.repeat_recent(&mut s, 1).unwrap());
    let props = text_properties::selected_resolved(&s);
    assert!(
        props
            .iter()
            .all(|p| p.underline == Underline::Wave && !p.underline_words)
    );
}
