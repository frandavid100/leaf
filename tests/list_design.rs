use serde_json::json;
use wordcraft_doc::{Document, Pos, StoryRef, numbering::Counters};
use wordcraft_engine::Session;
use wordcraft_gnome::{list_design, selection};
fn number(s: &Session, index: usize) -> String {
    let mut counter = Counters::default();
    let mut value = String::new();
    for (i, path) in s.doc.para_paths(StoryRef::Body).iter().enumerate() {
        let n = s
            .doc
            .para(StoryRef::Body, path)
            .and_then(|p| s.doc.styles.resolve_para(&p.props).numbering);
        if let Some(n) = n {
            value = counter
                .next_label(&s.doc.numbering, n.num, n.level)
                .unwrap()
                .0;
        }
        if i == index {
            return value;
        }
    }
    value
}
#[test]
fn explicit_reapply_never_toggles_or_restarts_the_current_numbered_design() {
    let mut s = Session::new(Document::from_text("First\nSecond\nThird"));
    s.run("select.all", &json!({})).unwrap();
    list_design::apply(&mut s, "para.numbering", &json!({"kind":"numbered"})).unwrap();
    selection::set_caret(&mut s, &Pos::body(1, 0), false).unwrap();
    let before = s.doc.clone();
    let depth = s.undo_depth();
    assert_eq!(number(&s, 1), "2.");
    list_design::apply(&mut s, "para.numbering", &json!({"kind":"numbered"})).unwrap();
    assert_eq!(s.doc, before);
    assert_eq!(s.undo_depth(), depth);
    assert_eq!(number(&s, 1), "2.");
}

#[test]
fn changing_the_design_keeps_numbers_levels_and_other_lists() {
    let mut s = Session::new(Document::from_text("One\nTwo\nNested\nThree\nOther\nMore"));
    s.run("select.all", &json!({})).unwrap();
    list_design::apply(&mut s, "para.numbering", &json!({"kind":"numbered"})).unwrap();
    selection::set_caret(&mut s, &Pos::body(2, 0), false).unwrap();
    s.run("para.listLevel", &json!({"level":1})).unwrap();
    // A second list that shares the first one's definition, starting at 5.
    selection::set_caret(&mut s, &Pos::body(4, 0), false).unwrap();
    list_design::start_at(&mut s, 5).unwrap();
    let labels = |s: &Session| (0..6).map(|i| number(s, i)).collect::<Vec<_>>();
    assert_eq!(labels(&s), ["1.", "2.", "a.", "3.", "5.", "6."]);
    s.layout();

    selection::set_caret(&mut s, &Pos::body(1, 0), false).unwrap();
    let before = s.doc.clone();
    let depth = s.undo_depth();
    assert!(list_design::can_apply(&s, "lowerLetter"));
    list_design::apply(&mut s, "para.numbering", &json!({"kind":"lowerLetter"})).unwrap();
    let after = ["a)", "b)", "i)", "c)", "5.", "6."];
    assert_eq!(labels(&s), after);
    assert!(list_design::matches(&s, "lowerLetter"));
    assert_eq!(s.undo_depth(), depth + 1);
    for path in s.doc.para_paths(StoryRef::Body) {
        let (old, new) = (
            before.para(StoryRef::Body, &path).unwrap(),
            s.doc.para(StoryRef::Body, &path).unwrap(),
        );
        assert_eq!((&old.text, &old.props), (&new.text, &new.props));
    }
    for name in ["list.docx", "list.odt"] {
        let path = std::env::temp_dir().join(format!("leaf-261-{}-{name}", std::process::id()));
        wordcraft_gnome::saving::save(&mut s, &path).unwrap();
        let reopened = wordcraft_gnome::open_document(&path).unwrap();
        assert_eq!(labels(&reopened), after, "{name}");
        std::fs::remove_file(path).unwrap();
    }
    s.run("edit.undo", &json!({})).unwrap();
    assert_eq!(s.doc, before);

    // The list that starts at 5 keeps its start, and multilevel designs work too.
    selection::set_caret(&mut s, &Pos::body(5, 0), false).unwrap();
    list_design::apply(&mut s, "para.multilevel", &json!({"kind":"legal"})).unwrap();
    list_design::apply(&mut s, "para.numbering", &json!({"kind":"upperLetter"})).unwrap();
    assert_eq!(labels(&s), ["1.", "2.", "a.", "3.", "E.", "F."]);
}

#[test]
fn mixed_selections_and_heading_numbering_are_not_redesigned() {
    let mut s = Session::new(Document::from_text("Numbered\nPlain"));
    s.run("para.numbering", &json!({"kind":"numbered"}))
        .unwrap();
    s.run("select.all", &json!({})).unwrap();
    let mut heading = Session::new(Document::from_text("Title"));
    heading
        .run("list.multilevelPreset", &json!({"preset":"headings"}))
        .unwrap();
    for s in [&mut s, &mut heading] {
        let before = s.doc.clone();
        assert!(!list_design::can_apply(s, "upperLetter"));
        assert!(list_design::apply(s, "para.numbering", &json!({"kind":"upperLetter"})).is_err());
        assert_eq!(s.doc, before);
    }
}

#[test]
fn starting_number_uses_one_undo_and_does_not_edit_the_preceding_item() {
    let mut s = Session::new(Document::from_text("First\nSecond\nThird"));
    s.run("select.all", &json!({})).unwrap();
    s.run("para.numbering", &json!({"kind":"numbered"}))
        .unwrap();
    selection::set_caret(&mut s, &Pos::body(1, 0), false).unwrap();
    let before = s.doc.clone();
    let depth = s.undo_depth();
    list_design::start_at(&mut s, 7).unwrap();
    assert_eq!(number(&s, 0), "1.");
    assert_eq!(number(&s, 1), "7.");
    assert_eq!(number(&s, 2), "8.");
    assert_eq!(s.undo_depth(), depth + 1);
    s.run("edit.undo", &json!({})).unwrap();
    assert_eq!(s.doc, before);
}

#[test]
fn removing_list_keeps_authored_indents_style_shading_and_text() {
    let mut s = Session::new(Document::from_text("Keep this text"));
    s.run("select.all", &json!({})).unwrap();
    s.run("para.bullets", &json!({"kind":"•"})).unwrap();
    s.run("para.indents", &json!({"left":48.,"firstLine":-12.}))
        .unwrap();
    s.run("para.shading", &json!({"color":"FFFF00","paragraph":true}))
        .unwrap();
    let before = s.doc.clone();
    let p = s.doc.para_at(&Pos::body(0, 0)).unwrap();
    let (style, shading) = (p.props.style.clone(), p.props.shading);
    list_design::apply(&mut s, "para.bullets", &json!({"off":true})).unwrap();
    let p = s.doc.para_at(&Pos::body(0, 0)).unwrap();
    assert_eq!(p.props.indent_left, Some(48.));
    assert_eq!(p.props.indent_first, Some(-12.));
    assert_eq!(p.props.style, style);
    assert_eq!(p.props.shading, shading);
    assert_eq!(s.doc.plain_text(StoryRef::Body), "Keep this text");
    s.run("edit.undo", &json!({})).unwrap();
    assert_eq!(s.doc, before);
}
