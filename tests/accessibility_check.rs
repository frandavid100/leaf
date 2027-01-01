//! The problems of a document for people who read it in another way.
use serde_json::json;
use wordcraft_doc::{Document, Pos};
use wordcraft_engine::Session;
use wordcraft_gnome::{
    accessibility_check::{self, Fix, Rule},
    drawings, selection,
};

fn places(s: &mut Session, rule: Rule) -> Vec<accessibility_check::Place> {
    accessibility_check::check(s)
        .into_iter()
        .find(|problem| problem.rule == rule)
        .map_or(Vec::new(), |problem| problem.places)
}
fn run(s: &mut Session, command: &str, options: serde_json::Value) {
    s.run(command, &options)
        .unwrap_or_else(|e| panic!("{command}: {e}"));
}

#[test]
fn an_empty_document_has_nothing_to_solve() {
    let mut s = Session::new(Document::from_text(""));
    assert_eq!(accessibility_check::check(&mut s), Vec::new());
}

#[test]
fn a_shape_is_described_or_decorative_and_a_document_is_named() {
    for fix in [
        Fix::Describe("A red arrow".into()),
        Fix::Decorative,
        Fix::InLine,
    ] {
        let mut s = Session::new(Document::from_text("some text"));
        drawings::insert_shape(&mut s, "rectangle").unwrap();
        let rule = match fix {
            Fix::InLine => Rule::Floating,
            _ => Rule::Description,
        };
        let found = places(&mut s, rule);
        assert_eq!(found.len(), 1, "{fix:?}");
        let start = s.doc.start_of(wordcraft_doc::StoryRef::Body);
        selection::set_caret(&mut s, &start, false).unwrap();
        accessibility_check::fix(&mut s, &found[0], &fix).unwrap();
        assert!(places(&mut s, rule).is_empty(), "{fix:?}");
        run(&mut s, "edit.undo", json!({}));
        assert_eq!(places(&mut s, rule), found, "{fix:?} is one undo step");
    }
    let mut s = Session::new(Document::from_text("some text"));
    let found = places(&mut s, Rule::Title);
    accessibility_check::fix(&mut s, &found[0], &Fix::Name(" Report ".into())).unwrap();
    assert!(places(&mut s, Rule::Title).is_empty());
    assert_eq!(s.doc.core.title, "Report");
}

#[test]
fn a_table_gets_its_header_row_and_its_empty_rows_are_one_place() {
    let mut s = Session::new(Document::from_text("before"));
    run(&mut s, "insert.table", json!({"rows": 4, "cols": 2}));
    run(&mut s, "text.insert", json!({"text": "Name"}));
    let found = places(&mut s, Rule::HeaderRow);
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].text, "Name");
    accessibility_check::fix(&mut s, &found[0], &Fix::UseHeaderRow).unwrap();
    assert!(places(&mut s, Rule::HeaderRow).is_empty());
    assert!(!places(&mut s, Rule::EmptyCells).is_empty());
}

#[test]
fn a_link_says_where_it_goes() {
    let mut s = Session::new(Document::from_text("The report is aquí: read the report"));
    let mut link = |from: usize, to: usize| {
        let at = |off| Pos::body(0, off);
        selection::select_range(&mut s, &at(from), &at(to)).unwrap();
        run(&mut s, "insert.link", json!({"url": "https://example.org"}));
    };
    link(21, 36);
    link(14, 19);
    let found = places(&mut s, Rule::LinkText);
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].text, "aquí");
    accessibility_check::go(&mut s, &found[0]).unwrap();
    assert_eq!(s.sel.ordered().0.off, 14);
}

#[test]
fn pale_text_and_skipped_headings_are_found_where_they_are() {
    let mut s = Session::new(Document::from_text("Title\nSub\nsome pale text"));
    for (paragraph, style) in [(0, "Heading1"), (1, "Heading3")] {
        selection::set_caret(&mut s, &Pos::body(paragraph, 0), false).unwrap();
        run(&mut s, "styles.apply", json!({"style": style}));
    }
    selection::select_range(&mut s, &Pos::body(2, 5), &Pos::body(2, 9)).unwrap();
    run(&mut s, "format.color", json!({"color": "EEEEEE"}));
    assert_eq!(places(&mut s, Rule::HeadingOrder)[0].text, "Sub");
    assert_eq!(places(&mut s, Rule::Contrast)[0].text, "some pale text");
}
