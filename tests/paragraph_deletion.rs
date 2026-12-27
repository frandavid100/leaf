//! Deleting whole paragraphs must not change the format of the paragraph that stays (#152).
use serde_json::json;
use wordcraft_doc::{Document, Pos, StoryRef, para::Paragraph};
use wordcraft_engine::{Selection, Session};
use wordcraft_gnome::editing::{Edit, apply};
use wordcraft_gnome::{selection, styles};

fn run(s: &mut Session, command: &str, args: serde_json::Value) {
    s.run(command, &args).unwrap();
}

fn para(s: &Session, index: usize) -> Paragraph {
    s.doc.para_at(&Pos::body(index, 0)).unwrap().clone()
}

/// Headings, then a bulleted item whose first word is italic.
fn fixture(headings: usize) -> Session {
    let text = "Heading\n".repeat(headings) + "Following list item\nLast";
    let mut s = Session::new(Document::from_text(&text));
    for i in 0..headings {
        selection::set_caret(&mut s, &Pos::body(i, 0), false).unwrap();
        styles::edit(&mut s, styles::Edit::Apply("Heading2".into())).unwrap();
    }
    selection::set_caret(&mut s, &Pos::body(headings, 0), false).unwrap();
    run(&mut s, "para.bullets", json!({}));
    let mut word = Pos::body(headings, 0);
    word.off = 9;
    selection::select_range(&mut s, &Pos::body(headings, 0), &word).unwrap();
    run(&mut s, "format.italic", json!({}));
    s
}

fn assert_same(actual: &Paragraph, expected: &Paragraph) {
    assert_eq!(actual.text, expected.text);
    assert_eq!(actual.props, expected.props);
    assert_eq!(actual.mark, expected.mark);
    assert_eq!(actual.runs, expected.runs);
}

#[test]
fn whole_paragraphs_leave_the_following_format_in_one_undo_step() {
    for edit in [Edit::Delete, Edit::Backspace] {
        for backwards in [false, true] {
            for headings in [1, 2] {
                let mut s = fixture(headings);
                let expected = para(&s, headings);
                let before = s.doc.clone();
                let (a, b) = (Pos::body(0, 0), Pos::body(headings, 0));
                s.sel = if backwards {
                    Selection {
                        anchor: b,
                        focus: a,
                    }
                } else {
                    Selection {
                        anchor: a,
                        focus: b,
                    }
                };
                let selected = s.sel.clone();
                let steps = s.undo_labels().len();
                assert!(apply(&mut s, edit.clone()).unwrap());
                assert_same(&para(&s, 0), &expected);
                assert_eq!(s.sel, Selection::caret(Pos::body(0, 0)));
                assert_eq!(s.undo_labels().len(), steps + 1);
                let after = s.doc.clone();
                apply(&mut s, Edit::Undo).unwrap();
                assert_eq!(s.doc, before);
                assert_eq!(s.sel, selected);
                apply(&mut s, Edit::Redo).unwrap();
                assert_eq!(s.doc, after);
            }
        }
    }
}

#[test]
fn triple_click_deletion_matches_the_two_step_one_and_survives_saving() {
    let mut whole = fixture(1);
    selection::set_caret(&mut whole, &Pos::body(0, 3), false).unwrap();
    run(&mut whole, "select.paragraph", json!({}));
    apply(&mut whole, Edit::Delete).unwrap();

    let mut steps = fixture(1);
    selection::select_range(&mut steps, &Pos::body(0, 0), &Pos::body(0, 7)).unwrap();
    apply(&mut steps, Edit::Delete).unwrap();
    apply(&mut steps, Edit::Delete).unwrap();
    assert_eq!(whole.doc, steps.doc);
    assert_eq!(whole.typing_props(), steps.typing_props());

    for name in ["saved.docx", "saved.odt"] {
        let dir = std::env::temp_dir().join(format!("leaf-152-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join(name);
        wordcraft_gnome::saving::save(&mut whole, &path).unwrap();
        let reopened = wordcraft_gnome::open_document(&path).unwrap();
        let p = para(&reopened, 0);
        assert_eq!(p.text, "Following list item");
        let resolved = reopened.doc.styles.resolve_para(&p.props);
        assert!(resolved.numbering.is_some_and(|n| n.num != 0), "{name}");
        assert_ne!(p.props.style.as_deref(), Some("Heading2"), "{name}");
        std::fs::remove_dir_all(dir).unwrap();
    }
}

#[test]
fn partial_merges_keep_the_leading_paragraph_format() {
    for (from, to) in [(1, 0), (0, 1)] {
        let mut s = fixture(1);
        let heading = para(&s, 0).props;
        selection::select_range(&mut s, &Pos::body(0, from), &Pos::body(1, to)).unwrap();
        apply(&mut s, Edit::Delete).unwrap();
        assert_eq!(para(&s, 0).props, heading);
    }
}

#[test]
fn paragraphs_around_a_table_and_inside_a_cell_keep_their_format() {
    let mut s = fixture(1);
    selection::set_caret(&mut s, &Pos::body(0, 7), false).unwrap();
    apply(&mut s, Edit::Paragraph).unwrap();
    run(&mut s, "insert.table", json!({"rows": 1, "cols": 1}));
    let cell = s.sel.focus.clone();
    assert!(cell.path.0.len() > 1);
    apply(&mut s, Edit::Insert("One".into())).unwrap();
    styles::edit(&mut s, styles::Edit::Apply("Heading2".into())).unwrap();
    apply(&mut s, Edit::Paragraph).unwrap();
    apply(&mut s, Edit::Insert("Two".into())).unwrap();
    run(&mut s, "para.bullets", json!({}));
    let second = s.sel.focus.path.clone();
    let expected = s.doc.para(StoryRef::Body, &second).unwrap().clone();
    let end = Pos {
        off: 0,
        path: second,
        ..cell.clone()
    };
    selection::select_range(&mut s, &cell, &end).unwrap();
    apply(&mut s, Edit::Delete).unwrap();
    assert_same(s.doc.para_at(&cell).unwrap(), &expected);

    // From the heading, over the table, to the list item after it.
    let last = s
        .doc
        .para_paths(StoryRef::Body)
        .into_iter()
        .find(|p| s.doc.para(StoryRef::Body, p).unwrap().text == "Following list item")
        .unwrap();
    let expected = s.doc.para(StoryRef::Body, &last).unwrap().clone();
    let end = Pos {
        off: 0,
        path: last,
        ..cell
    };
    selection::select_range(&mut s, &Pos::body(0, 0), &end).unwrap();
    apply(&mut s, Edit::Delete).unwrap();
    assert_same(&para(&s, 0), &expected);
    assert!(
        s.doc
            .para_paths(StoryRef::Body)
            .iter()
            .all(|p| p.0.len() == 1)
    );
}

#[test]
fn tracked_and_protected_deletions_stay_with_the_engine() {
    let mut s = fixture(1);
    s.doc.settings.track_changes = true;
    let mut engine = Session::new(s.doc.clone());
    for s in [&mut s, &mut engine] {
        selection::select_range(s, &Pos::body(0, 0), &Pos::body(1, 0)).unwrap();
    }
    apply(&mut s, Edit::Delete).unwrap();
    run(&mut engine, "text.delete", json!({}));
    assert_eq!(
        s.doc.plain_text(StoryRef::Body),
        engine.doc.plain_text(StoryRef::Body)
    );
    assert_eq!(para(&s, 0).props, para(&engine, 0).props);

    let mut s = fixture(1);
    s.doc.settings.protection = Some("readOnly".into());
    selection::select_range(&mut s, &Pos::body(0, 0), &Pos::body(1, 0)).unwrap();
    let (before, steps) = (s.doc.clone(), s.undo_labels());
    let _ = apply(&mut s, Edit::Delete);
    assert_eq!(s.doc, before);
    assert_eq!(s.undo_labels(), steps);
}
