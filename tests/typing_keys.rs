//! Tab, Page Up/Down, corrections while typing and the formatting keys.
use wordcraft_doc::{Document, Pos, StoryRef};
use wordcraft_engine::Session;
use wordcraft_gnome::{
    autocorrect::{self, Correction},
    editing::{Edit, apply},
    formatting::{self, Format},
    selection::{move_caret, move_view, select_range},
};

fn session(text: &str) -> Session {
    Session::new(Document::from_text(text))
}
fn body(s: &Session) -> String {
    s.doc.plain_text(StoryRef::Body)
}
fn typed(s: &mut Session, text: &str) {
    for c in text.chars() {
        let edit = match c {
            '\n' => Edit::Paragraph,
            c => Edit::Insert(c.into()),
        };
        apply(s, edit).unwrap();
    }
}
fn level(s: &Session, block: usize) -> Option<u8> {
    let p = s.doc.para_at(&Pos::body(block, 0)).unwrap();
    p.props.numbering.map(|n| n.level)
}

#[test]
fn tab_types_a_tab_and_undoes_in_one_step() {
    let mut s = session("unodos");
    move_caret(&mut s, "right", false).unwrap();
    assert!(apply(&mut s, Edit::Tab).unwrap());
    assert_eq!(body(&s), "u\tnodos");
    apply(&mut s, Edit::Undo).unwrap();
    assert_eq!(body(&s), "unodos");
}

#[test]
fn tab_changes_the_level_of_a_list_item() {
    let mut s = Session::new(Document::new());
    typed(&mut s, "- uno\n");
    assert_eq!(level(&s, 1), Some(0));
    apply(&mut s, Edit::Tab).unwrap();
    assert_eq!(level(&s, 1), Some(1));
    typed(&mut s, "dos");
    apply(&mut s, Edit::BackTab).unwrap();
    assert_eq!(level(&s, 1), Some(0));
    assert!(!body(&s).contains('\t'));
}

#[test]
fn page_keys_move_by_the_view_in_both_directions() {
    let text = (0..200).map(|i| format!("Línea {i}")).collect::<Vec<_>>();
    let mut s = session(&text.join("\n"));
    let block = |s: &Session| s.sel.focus.path.0[0];
    let mut seen = vec![0];
    while block(&s) < 199 && seen.len() < 100 {
        move_view(&mut s, true, 300.0, false).unwrap();
        assert!(block(&s) > *seen.last().unwrap(), "always moves on");
        assert!(block(&s) - seen.last().unwrap() < 25, "never skips text");
        seen.push(block(&s));
    }
    move_view(&mut s, true, 300.0, false).unwrap();
    assert_eq!(s.sel.focus, s.doc.end_of(StoryRef::Body));
    let down = seen.len();
    for _ in 0..down + 3 {
        move_view(&mut s, false, 300.0, false).unwrap();
    }
    assert_eq!(s.sel.focus, Pos::body(0, 0));
    move_view(&mut s, true, 300.0, true).unwrap();
    assert_eq!(s.sel.anchor, Pos::body(0, 0));
    assert!(block(&s) > 0, "Shift extends the selection");
}

#[test]
fn paragraphs_move_and_case_and_spaces_change() {
    let mut s = session("uno\ndos\ntres");
    apply(&mut s, Edit::MoveParagraphDown).unwrap();
    assert_eq!(body(&s), "dos\nuno\ntres");
    apply(&mut s, Edit::MoveParagraphUp).unwrap();
    assert_eq!(body(&s), "uno\ndos\ntres");
    assert!(!apply(&mut s, Edit::MoveParagraphUp).unwrap());
    assert_eq!(body(&s), "uno\ndos\ntres", "the first stays first");
    select_range(&mut s, &Pos::body(0, 0), &Pos::body(0, 3)).unwrap();
    for expected in ["UNO", "Uno", "uno"] {
        formatting::apply(&mut s, Format::NextCase).unwrap();
        assert!(body(&s).starts_with(expected), "{}", body(&s));
    }
    for (caret, expected) in [(3, "UNO dos"), (4, "uno DOS"), (1, "UNO dos")] {
        let mut s = session("uno dos");
        let caret = Pos::body(0, caret);
        select_range(&mut s, &caret, &caret).unwrap();
        formatting::apply(&mut s, Format::NextCase).unwrap();
        assert_eq!(body(&s), expected);
        assert_eq!((&s.sel.anchor, &s.sel.focus), (&caret, &caret));
    }
    let mut s = session("10km");
    select_range(&mut s, &Pos::body(0, 2), &Pos::body(0, 2)).unwrap();
    apply(&mut s, Edit::NonBreakingSpace).unwrap();
    assert_eq!(body(&s), "10\u{a0}km");
}

#[test]
fn formatting_keys_reach_the_text() {
    let mut s = session("uno");
    select_range(&mut s, &Pos::body(0, 0), &Pos::body(0, 3)).unwrap();
    for format in [
        Format::Strikethrough,
        Format::Superscript,
        Format::DoubleSpacing,
        Format::Numbering,
    ] {
        formatting::apply(&mut s, format).unwrap();
    }
    let p = s.doc.para_at(&Pos::body(0, 0)).unwrap();
    assert_eq!(p.runs[0].props.strike, Some(true));
    assert!(p.runs[0].props.vert_align.is_some());
    assert!(p.props.line_spacing.is_some() && p.props.numbering.is_some());
}

#[test]
fn each_correction_can_be_turned_off_alone() {
    let text = "\"hola\" (c) https://example.org fin";
    let mut s = Session::new(Document::new());
    typed(&mut s, text);
    assert_eq!(body(&s), "“hola” © https://example.org fin");
    for (off, expected) in [
        (Correction::Quotes, "\"hola\" © https://example.org fin"),
        (
            Correction::Replacements,
            "“hola” (c) https://example.org fin",
        ),
    ] {
        let mut s = Session::new(Document::new());
        autocorrect::apply(&mut s, off, false);
        typed(&mut s, text);
        assert_eq!(body(&s), expected);
    }
    let mut s = Session::new(Document::new());
    for correction in Correction::ALL {
        autocorrect::apply(&mut s, correction, false);
    }
    typed(&mut s, "- hola. que \"tal\" https://example.org ");
    assert_eq!(body(&s), "- hola. que \"tal\" https://example.org ");
    let p = s.doc.para_at(&Pos::body(0, 0)).unwrap();
    assert!(p.props.numbering.is_none());
    assert!(p.runs.iter().all(|r| r.props.link.is_none()));
}

/// Word's own list styles: one style per level, each with a list of a single level.
fn styled_list() -> Session {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/fixtures/word-edits.docx"
    );
    let mut s = wordcraft_gnome::open_document(path.as_ref()).unwrap();
    select_range(&mut s, &Pos::body(2, 0), &Pos::body(2, 0)).unwrap();
    s
}
fn style(s: &Session, block: usize) -> String {
    let p = s.doc.para_at(&Pos::body(block, 0)).unwrap();
    p.props.style.clone().unwrap()
}
/// The indent the item has of its own, apart from its list.
fn left(s: &Session, block: usize) -> Option<f32> {
    s.doc
        .para_at(&Pos::body(block, 0))
        .unwrap()
        .props
        .indent_left
}

/// Which of the two lists of the document gives the bullet.
fn list(s: &Session, block: usize) -> u32 {
    let p = s.doc.para_at(&Pos::body(block, 0)).unwrap();
    let resolved = s.doc.styles.resolve_para(&p.props);
    resolved.numbering.unwrap().num
}
/// Where the caret stands at the start of each paragraph, down the page.
fn heights(s: &mut Session) -> Vec<f32> {
    let layout = s.layout();
    (0..6)
        .map(|block| layout.caret(&Pos::body(block, 0)).unwrap().top)
        .collect()
}

#[test]
fn tab_moves_the_bullet_of_a_list_that_comes_from_a_style() {
    let mut s = styled_list();
    let (before, lines) = (body(&s), heights(&mut s));
    let (first, second) = (list(&s, 1), {
        let style = s.doc.styles.get("ListBullet2").unwrap();
        style.para.numbering.unwrap().num
    });
    // The list of the next style of the family is the next level. The style stays, because
    // these styles only drop the space between paragraphs that share it.
    apply(&mut s, Edit::Tab).unwrap();
    assert_eq!((list(&s, 1), list(&s, 2)), (first, second));
    assert_eq!((style(&s, 2), left(&s, 2)), ("ListBullet".into(), None));
    assert_eq!(heights(&mut s), lines, "nothing moves up or down");
    // With no more styles the item moves whole, bullet included, and comes back.
    apply(&mut s, Edit::Tab).unwrap();
    assert_eq!((list(&s, 2), left(&s, 2)), (second, Some(72.0)));
    assert_eq!(heights(&mut s), lines);
    apply(&mut s, Edit::BackTab).unwrap();
    assert_eq!((list(&s, 2), left(&s, 2)), (second, None));
    apply(&mut s, Edit::BackTab).unwrap();
    assert_eq!((list(&s, 2), level(&s, 2)), (first, None), "as it was");
    let rev = s.rev();
    assert!(!apply(&mut s, Edit::BackTab).unwrap(), "already at the top");
    assert_eq!((s.rev(), left(&s, 2)), (rev, None));
    apply(&mut s, Edit::Undo).unwrap();
    assert_eq!(list(&s, 2), second, "one undo step per key");
    assert_eq!(body(&s), before);
    assert!(!before.contains('\t'));
}

#[test]
fn an_item_beside_the_next_style_takes_that_style() {
    let mut s = styled_list();
    let path = Pos::body(1, 0).path;
    let p = s.doc.para_mut(StoryRef::Body, &path).unwrap();
    p.props.style = Some("ListBullet2".into());
    p.touch();
    apply(&mut s, Edit::Tab).unwrap();
    assert_eq!((style(&s, 2), level(&s, 2)), ("ListBullet2".into(), None));
    // Back beside it, only the bullet changes, so that the two stay together.
    let lines = heights(&mut s);
    apply(&mut s, Edit::BackTab).unwrap();
    assert_eq!(style(&s, 2), "ListBullet2");
    assert_ne!(list(&s, 1), list(&s, 2));
    assert_eq!(heights(&mut s), lines);
}

#[test]
fn tab_moves_every_selected_item_and_types_inside_the_text() {
    let mut s = styled_list();
    let lines = heights(&mut s);
    select_range(&mut s, &Pos::body(1, 2), &Pos::body(2, 3)).unwrap();
    apply(&mut s, Edit::Tab).unwrap();
    let second = s.doc.styles.get("ListBullet2").unwrap().para.numbering;
    let second = second.unwrap().num;
    assert_eq!((list(&s, 1), list(&s, 2)), (second, second));
    assert_eq!(heights(&mut s), lines);
    select_range(&mut s, &Pos::body(2, 3), &Pos::body(2, 3)).unwrap();
    apply(&mut s, Edit::Tab).unwrap();
    assert!(body(&s).contains("Primero\nSeg\tundo\n"));
}

#[test]
fn a_list_of_one_level_keeps_its_bullet() {
    let mut s = styled_list();
    let num = s.doc.styles.get("ListBullet").unwrap().para.numbering;
    let p = s
        .doc
        .para_mut(StoryRef::Body, &Pos::body(2, 0).path)
        .unwrap();
    p.props.style = None;
    p.props.numbering = num;
    p.touch();
    apply(&mut s, Edit::Tab).unwrap();
    assert_eq!((level(&s, 2), left(&s, 2)), (Some(0), Some(54.0)));
    apply(&mut s, Edit::BackTab).unwrap();
    assert_eq!((level(&s, 2), left(&s, 2)), (Some(0), None));
}
