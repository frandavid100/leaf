use serde_json::json;
use wordcraft_doc::{Document, Pos, StoryRef};
use wordcraft_engine::Session;
use wordcraft_gnome::{
    editing::{self, Edit},
    open_document, review, saving, selection,
};
fn proposed() -> Session {
    let mut s = Session::new(Document::from_text("Original text."));
    s.author = "Reviewer".into();
    s.run("review.trackChanges", &json!({"value":true}))
        .unwrap();
    selection::set_caret(&mut s, &Pos::body(0, 9), false).unwrap();
    editing::apply(&mut s, Edit::Insert("proposed ".into())).unwrap();
    s
}
#[test]
fn proposals_keep_tracking_mode_and_resolve_with_source_history() {
    let mut s = proposed();
    let before = s.doc.clone();
    let sel = s.sel.clone();
    let rev = s.rev();
    let depth = s.undo_depth();
    let change = review::changes(&mut s)
        .unwrap()
        .into_iter()
        .find(|c| c.kind == "insert")
        .unwrap();
    assert_eq!(change.author, "Reviewer");
    assert!(change.text.contains("proposed"));
    assert_eq!(s.doc, before);
    assert_eq!(s.sel, sel);
    assert_eq!(s.rev(), rev);
    assert_eq!(s.undo_depth(), depth);
    review::resolve(&mut s, &change, false).unwrap();
    assert!(s.doc.settings.track_changes);
    assert!(review::changes(&mut s).unwrap().is_empty());
    assert_eq!(s.doc.plain_text(StoryRef::Body), "Original text.");
    s.run("edit.undo", &json!({})).unwrap();
    assert_eq!(s.doc, before);
    s.run("edit.redo", &json!({})).unwrap();
    assert!(review::changes(&mut s).unwrap().is_empty());
}
#[test]
fn proposals_survive_docx_and_odt_and_remain_resolvable() {
    for ext in ["docx", "odt"] {
        let mut s = proposed();
        let path = std::env::temp_dir().join(format!("leaf29-review-{}.{ext}", std::process::id()));
        saving::save(&mut s, &path).unwrap();
        let mut copy = open_document(&path).unwrap();
        let change = review::changes(&mut copy)
            .unwrap()
            .into_iter()
            .find(|c| c.kind == "insert")
            .unwrap();
        assert_eq!(change.author, "Reviewer");
        review::resolve(&mut copy, &change, true).unwrap();
        assert!(review::changes(&mut copy).unwrap().is_empty());
        assert!(copy.doc.plain_text(StoryRef::Body).contains("proposed"));
        std::fs::remove_file(path).unwrap();
    }
}
#[test]
fn stale_review_rows_cannot_resolve_another_passage() {
    let mut s = proposed();
    let change = review::changes(&mut s).unwrap().remove(0);
    s.run("review.trackChanges", &json!({"value":false}))
        .unwrap();
    selection::set_caret(&mut s, &Pos::body(0, 0), false).unwrap();
    editing::apply(&mut s, Edit::Insert("Different ".into())).unwrap();
    let before = s.doc.clone();
    assert!(review::resolve(&mut s, &change, true).is_err());
    assert_eq!(s.doc, before);
}

#[test]
fn deletions_resolve_in_both_editing_modes_and_leave_comments_independent() {
    for tracking in [false, true] {
        for accept in [false, true] {
            let mut s = Session::new(Document::from_text("Keep remove final."));
            selection::select_range(&mut s, &Pos::body(0, 0), &Pos::body(0, 4)).unwrap();
            wordcraft_gnome::annotations::add_comment(&mut s, "Separate conversation").unwrap();
            s.run("review.trackChanges", &json!({"value":true}))
                .unwrap();
            let text = s.doc.para_at(&Pos::body(0, 0)).unwrap().text.clone();
            let start = text.find("remove").unwrap();
            selection::select_range(&mut s, &Pos::body(0, start), &Pos::body(0, start + 7))
                .unwrap();
            editing::apply(&mut s, Edit::Backspace).unwrap();
            s.run("review.trackChanges", &json!({"value":tracking}))
                .unwrap();
            let change = review::changes(&mut s)
                .unwrap()
                .into_iter()
                .find(|c| c.kind == "delete")
                .unwrap();
            let before = s.doc.clone();
            let depth = s.undo_depth();
            review::resolve(&mut s, &change, accept).unwrap();
            assert_eq!(s.doc.settings.track_changes, tracking);
            assert_eq!(s.undo_depth(), depth + 1);
            assert_eq!(wordcraft_gnome::annotations::comments(&s).len(), 1);
            assert!(review::changes(&mut s).unwrap().is_empty());
            assert_eq!(s.doc.plain_text(StoryRef::Body).contains("remove"), !accept);
            s.run("edit.undo", &json!({})).unwrap();
            assert_eq!(s.doc, before);
        }
    }
}
#[test]
fn formatting_proposals_survive_docx_and_odt() {
    let mut s = Session::new(Document::from_text("Bold proposal"));
    s.run("review.trackingOptions", &json!({"trackFormatting":true}))
        .unwrap();
    s.run("review.trackChanges", &json!({"value":true}))
        .unwrap();
    selection::select_range(&mut s, &Pos::body(0, 0), &Pos::body(0, 4)).unwrap();
    s.run("format.bold", &json!({"value":true})).unwrap();
    assert!(wordcraft_engine::cmd::review::has_format_changes(&s.doc));
    let change = review::changes(&mut s)
        .unwrap()
        .into_iter()
        .find(|c| c.kind == "format")
        .unwrap();
    let path =
        std::env::temp_dir().join(format!("leaf29-format-review-{}.odt", std::process::id()));
    saving::save(&mut s, &path).unwrap();
    assert_eq!(open_document(&path).unwrap().doc, s.doc);
    std::fs::remove_file(&path).unwrap();
    let path = path.with_extension("docx");
    saving::save(&mut s, &path).unwrap();
    let mut copy = open_document(&path).unwrap();
    let reopened = review::changes(&mut copy)
        .unwrap()
        .into_iter()
        .find(|c| c.kind == "format")
        .unwrap();
    review::resolve(&mut copy, &reopened, false).unwrap();
    assert!(review::changes(&mut copy).unwrap().is_empty());
    review::resolve(&mut s, &change, true).unwrap();
    assert!(review::changes(&mut s).unwrap().is_empty());
    std::fs::remove_file(path).unwrap();
}

#[test]
fn a_formatting_change_is_resolved_without_the_text_it_covers() {
    let mut s = proposed();
    s.run("review.trackingOptions", &json!({"trackFormatting":true}))
        .unwrap();
    // Bold over Ana's words and the reviewer's insertion inside them.
    s.author = "Ana".into();
    selection::select_range(&mut s, &Pos::body(0, 0), &Pos::body(0, 18)).unwrap();
    s.run("format.italic", &json!({"value":true})).unwrap();
    let text = s.doc.plain_text(StoryRef::Body);
    for accept in [true, false] {
        let mut s = Session::new(s.doc.clone());
        while let Some(change) = review::changes(&mut s)
            .unwrap()
            .into_iter()
            .find(|c| c.kind == "format")
        {
            review::resolve(&mut s, &change, accept).unwrap();
        }
        assert_eq!(s.doc.plain_text(StoryRef::Body), text, "{accept}");
        let left = review::changes(&mut s).unwrap();
        assert!(!left.is_empty() && left.iter().all(|c| c.kind == "insert"));
    }
}

#[test]
fn changes_in_a_note_are_listed_and_resolved() {
    let mut s = Session::new(Document::from_text("A claim."));
    s.run("references.footnote", &json!({"text":"The source"}))
        .unwrap();
    let note = StoryRef::Part(*s.doc.parts.keys().next().unwrap());
    let end = s.doc.end_of(note);
    s.run("review.trackChanges", &json!({"value":true}))
        .unwrap();
    selection::set_caret(&mut s, &end, false).unwrap();
    editing::apply(&mut s, Edit::Insert(" of 2024".into())).unwrap();
    let change = review::changes(&mut s).unwrap().remove(0);
    assert_eq!(change.start.story, note);
    review::resolve(&mut s, &change, false).unwrap();
    assert!(review::changes(&mut s).unwrap().is_empty());
    let left = s.doc.plain_text(note);
    assert!(
        left.contains("The source") && !left.contains("2024"),
        "{left}"
    );
}

#[test]
fn reading_without_marks_leaves_the_document_and_its_file_alone() {
    // A proposal to take out most of the text, which leaves less to lay out.
    let mut s = Session::new(Document::from_text(&"Take this away. ".repeat(600)));
    s.run("review.trackChanges", &json!({"value":true}))
        .unwrap();
    let len = s.doc.para_at(&Pos::body(0, 0)).unwrap().text.len();
    selection::select_range(&mut s, &Pos::body(0, 40), &Pos::body(0, len)).unwrap();
    editing::apply(&mut s, Edit::Backspace).unwrap();
    // Spelling marks are red too.
    s.view.proofing = false;
    let (doc, depth) = (s.doc.clone(), s.undo_depth());
    let pages = s.layout().pages.len();
    let marked = wordcraft_gnome::render_page(&mut s, 0, 1.0).unwrap();
    assert!(review::marked(&s));

    review::set_marked(&mut s, false).unwrap();
    assert!(s.layout().pages.len() < pages);
    let clean = wordcraft_gnome::render_page(&mut s, 0, 1.0).unwrap();
    assert_ne!(clean.rgba, marked.rgba);
    // Neither the red of the change nor the bar beside its line is left.
    let gray = |p: &[u8]| p[0].abs_diff(p[1]) < 8 && p[1].abs_diff(p[2]) < 8;
    assert!(clean.rgba.chunks_exact(4).all(gray));
    assert!(!marked.rgba.chunks_exact(4).all(gray));
    assert_eq!(s.doc, doc);
    assert_eq!(s.undo_depth(), depth);

    let path = std::env::temp_dir().join(format!("leaf67-clean-{}.docx", std::process::id()));
    saving::save(&mut s, &path).unwrap();
    let mut copy = open_document(&path).unwrap();
    std::fs::remove_file(path).unwrap();
    assert_eq!(
        review::changes(&mut copy).unwrap().len(),
        review::changes(&mut s).unwrap().len()
    );
}

#[test]
fn saving_brings_the_contents_up_to_date_without_tracking_it() {
    for protection in [None, Some("trackedChanges")] {
        let mut s = Session::new(Document::from_text("First\nText\nSecond"));
        for line in [0, 2] {
            selection::set_caret(&mut s, &Pos::body(line, 0), false).unwrap();
            s.run("para.style", &json!({"style":"Heading1"})).unwrap();
        }
        selection::set_caret(&mut s, &Pos::body(0, 0), false).unwrap();
        s.run("references.toc", &json!({"levels":3})).unwrap();
        // The entries have a font of their own, which bringing them up to date takes away.
        for path in s.doc.para_paths(StoryRef::Body) {
            let entry = s.doc.para_mut(StoryRef::Body, &path).unwrap();
            if entry.props.style.as_deref() == Some("TOC1") {
                entry.mark.size = Some(20.0);
                let len = entry.text.len();
                entry.format(0, len, &|c| c.size = Some(20.0)).unwrap();
            }
        }
        // The second heading moves to another page, and its entry has to say so.
        let end = s.doc.end_of(StoryRef::Body);
        let start = Pos { off: 0, ..end };
        selection::set_caret(&mut s, &start, false).unwrap();
        s.run("insert.pageBreak", &json!({})).unwrap();
        s.doc.settings.track_changes = true;
        s.doc.settings.protection = protection.map(Into::into);
        let before = s.doc.plain_text(StoryRef::Body);
        let name = format!(
            "leaf69-{}-{}.docx",
            std::process::id(),
            protection.is_some()
        );
        let path = std::env::temp_dir().join(name);
        saving::save(&mut s, &path).unwrap();
        assert_ne!(s.doc.plain_text(StoryRef::Body), before);
        let mut copy = open_document(&path).unwrap();
        std::fs::remove_file(path).unwrap();
        assert!(review::changes(&mut copy).unwrap().is_empty());
        assert!(copy.doc.settings.track_changes);
        assert_eq!(copy.doc.settings.protection.as_deref(), protection);
    }
}

/// The document keeps one change per second of typing and another for the text typed over.
#[test]
fn one_edit_is_one_change() {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/fixtures/word-edits.docx"
    );
    let open = || open_document(path.as_ref()).unwrap();
    for (accept, expected) in [
        (true, "Cambia todo en esta frase."),
        (false, "Cambia algo en esta frase."),
    ] {
        let mut s = open();
        let changes = review::changes(&mut s).unwrap();
        let replaced: Vec<_> = changes.iter().filter_map(|c| c.replacement()).collect();
        assert_eq!(replaced, [("algo".to_owned(), "todo".to_owned())]);
        assert_eq!(changes.len(), 1, "{changes:?}");
        let change = &changes[0];
        review::resolve(&mut s, change, accept).unwrap();
        assert!(s.doc.plain_text(StoryRef::Body).contains(expected));
        assert!(review::changes(&mut s).unwrap().is_empty());
        s.run("edit.undo", &json!({})).unwrap();
        assert_eq!(review::changes(&mut s).unwrap(), changes, "one undo step");
        review::resolve_all(&mut s, accept).unwrap();
        assert!(review::changes(&mut s).unwrap().is_empty());
        assert!(s.doc.plain_text(StoryRef::Body).contains(expected));
    }
}
