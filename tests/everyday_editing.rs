//! Word deletion, paragraph movement and word counts.
use wordcraft_doc::{Document, Pos, StoryRef};
use wordcraft_engine::Session;
use wordcraft_gnome::{
    editing::{Edit, apply},
    formatting::{self, Format},
    selection::{move_caret, select_all, select_range, set_caret},
    statistics,
};

fn session(text: &str) -> Session {
    Session::new(Document::from_text(text))
}
fn body(s: &Session) -> String {
    s.doc.plain_text(StoryRef::Body)
}

#[test]
fn word_keys_delete_one_word_and_undo_in_one_step() {
    let mut s = session("uno dos tres");
    move_caret(&mut s, "docEnd", false).unwrap();
    assert!(apply(&mut s, Edit::DeleteWordBack).unwrap());
    assert_eq!(body(&s), "uno dos ");
    apply(&mut s, Edit::Undo).unwrap();
    assert_eq!(body(&s), "uno dos tres");
    move_caret(&mut s, "docStart", false).unwrap();
    assert!(apply(&mut s, Edit::DeleteWordForward).unwrap());
    assert_eq!(body(&s), "dos tres");
}

#[test]
fn word_keys_leave_one_space_between_the_words_that_remain() {
    // The caret is at the bar.
    for (edit, before, after) in [
        (
            Edit::DeleteWordBack,
            "hacia delante| y atrás",
            "hacia |y atrás",
        ),
        (
            Edit::DeleteWordBack,
            "hacia delante |y atrás",
            "hacia |y atrás",
        ),
        (
            Edit::DeleteWordBack,
            "hacia delante|, y atrás",
            "hacia |, y atrás",
        ),
        (Edit::DeleteWordBack, "hacia delante|", "hacia |"),
        (
            Edit::DeleteWordForward,
            "hacia |delante y atrás",
            "hacia |y atrás",
        ),
        (
            Edit::DeleteWordForward,
            "hacia| delante y atrás",
            "hacia| y atrás",
        ),
        (
            Edit::DeleteWordForward,
            "hacia del|ante y atrás",
            "hacia del| y atrás",
        ),
        (Edit::DeleteWordForward, "hacia| delante", "hacia|"),
    ] {
        let caret = before.find('|').unwrap();
        let text = before.replace('|', "");
        let mut s = session(&text);
        set_caret(&mut s, &Pos::body(0, caret), false).unwrap();
        assert!(apply(&mut s, edit.clone()).unwrap());
        let mut result = body(&s);
        result.insert(s.sel.focus.off, '|');
        assert_eq!(result, after, "{edit:?} at {before}");
        apply(&mut s, Edit::Undo).unwrap();
        assert_eq!(body(&s), text, "one undo step");
        assert_eq!(s.sel.focus, Pos::body(0, caret));
    }
}

#[test]
fn word_keys_go_on_through_tracked_deletions() {
    let text = "uno dos tres cuatro";
    for (edit, caret, left) in [
        (Edit::DeleteWordBack, 12, "uno cuatro"),
        (Edit::DeleteWordForward, 3, "uno cuatro"),
    ] {
        let mut s = session(text);
        s.doc.settings.track_changes = true;
        set_caret(&mut s, &Pos::body(0, caret), false).unwrap();
        for _ in 0..2 {
            assert!(apply(&mut s, edit.clone()).unwrap());
        }
        assert_eq!(body(&s), text, "nothing is lost before accepting");
        s.run("review.acceptAll", &serde_json::json!({})).unwrap();
        assert_eq!(body(&s), left, "{edit:?}");
    }
}

#[test]
fn word_keys_delete_only_the_selection() {
    for edit in [Edit::DeleteWordBack, Edit::DeleteWordForward] {
        let mut s = session("uno dos tres");
        select_range(&mut s, &Pos::body(0, 4), &Pos::body(0, 6)).unwrap();
        apply(&mut s, edit).unwrap();
        assert_eq!(body(&s), "uno s tres");
    }
}

#[test]
fn a_whole_selected_paragraph_keeps_the_next_format() {
    // The same rule as Delete (#152).
    let mut s = session("Título\nTexto");
    formatting::apply(&mut s, Format::Heading1).unwrap();
    let kept = s.doc.para_at(&Pos::body(1, 0)).unwrap().props.clone();
    select_range(&mut s, &Pos::body(0, 0), &Pos::body(1, 0)).unwrap();
    apply(&mut s, Edit::DeleteWordForward).unwrap();
    assert_eq!(body(&s), "Texto");
    assert_eq!(s.doc.para_at(&Pos::body(0, 0)).unwrap().props, kept);
}

#[test]
fn paragraph_movement_goes_to_paragraph_starts() {
    let mut s = session("Primero\nSegundo\nTercero");
    move_caret(&mut s, "docEnd", false).unwrap();
    move_caret(&mut s, "paragraphUp", false).unwrap();
    assert_eq!(s.sel.focus, Pos::body(2, 0));
    move_caret(&mut s, "paragraphUp", true).unwrap();
    assert_eq!(s.sel.focus, Pos::body(1, 0));
    assert!(!s.sel.is_collapsed());
    move_caret(&mut s, "docStart", false).unwrap();
    move_caret(&mut s, "paragraphDown", false).unwrap();
    assert_eq!(s.sel.focus, Pos::body(1, 0));
}

#[test]
fn counts_cover_the_document_or_the_selection_and_change_nothing() {
    let mut s = session("Uno dos tres.\n\nCuatro cinco");
    let before = (s.rev(), s.undo_depth(), s.sel.clone(), s.dirty);
    let all = statistics::document(&s);
    assert_eq!((all.words, all.paragraphs), (5, 2));
    assert_eq!((all.characters, all.characters_no_spaces), (25, 22));
    assert_eq!(statistics::selection(&s), None);
    assert_eq!(before, (s.rev(), s.undo_depth(), s.sel.clone(), s.dirty));
    select_range(&mut s, &Pos::body(0, 0), &Pos::body(0, 7)).unwrap();
    let part = statistics::selection(&s).unwrap();
    assert_eq!((part.words, part.characters), (2, 7));
    assert_eq!(statistics::document(&s), all);
    select_all(&mut s).unwrap();
    assert_eq!(statistics::selection(&s).unwrap().words, 5);
    assert_eq!(statistics::document(&session("")), Default::default());
}
