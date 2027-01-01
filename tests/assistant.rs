use serde_json::json;
use wordcraft_doc::{Document, InlineObject, Pos, StoryRef};
use wordcraft_engine::Session;
use wordcraft_gnome::{
    annotations,
    assistant::{self, Edit, author, document, propose, propose_in},
    review, saving, selection,
};

fn session(text: &str) -> Session {
    Session::new(Document::from_text(text))
}
fn select(s: &mut Session, block: usize, words: &str) {
    let text = s.doc.para_at(&Pos::body(block, 0)).unwrap().text.clone();
    let at = text.find(words).unwrap();
    selection::select_range(
        s,
        &Pos::body(block, at),
        &Pos::body(block, at + words.len()),
    )
    .unwrap();
}
fn replace(n: usize, text: &str) -> Edit {
    Edit::Replace(n, text.into())
}
fn last(s: &Session) -> String {
    s.doc.final_text(StoryRef::Body)
}

#[test]
fn a_proposal_is_seen_accepted_rejected_and_undone_in_one_step() {
    for accept in [true, false] {
        for tracking in [true, false] {
            let mut s = session("The pond is very big.\nBring gloves.");
            s.author = "Ana".into();
            s.run("review.trackChanges", &json!({"value": tracking}))
                .unwrap();
            let before = s.doc.clone();
            let passage = document(&s);
            assert_eq!(
                passage.numbered(),
                "[1] The pond is very big.\n[2] Bring gloves.\n"
            );
            let edits = [
                replace(1, "The pond is quite large."),
                replace(2, "Bring gloves and boots."),
            ];
            let p = propose(&mut s, &passage, &edits).unwrap();
            assert_eq!(
                last(&s),
                "The pond is quite large.\nBring gloves and boots."
            );
            assert_eq!(p.text, last(&s));
            assert!(s.sel.is_collapsed());
            let list = review::changes(&mut s).unwrap();
            assert_eq!(list.len(), 2);
            assert!(list.iter().all(|c| c.author == author()));
            assert_eq!(
                list[0].replacement().unwrap(),
                ("very big".into(), "quite large".into())
            );
            assert_eq!(list[1].text, " and boots");
            assert_eq!(
                (s.author.as_str(), s.doc.settings.track_changes),
                ("Ana", tracking)
            );
            // It has not been answered: the assistant still reads the text without it.
            assert_eq!(document(&s).numbered(), passage.numbered());
            assert!(p.is_pending(&mut s));
            let proposed = s.doc.clone();
            s.run("edit.undo", &json!({})).unwrap();
            assert_eq!(s.doc, before);
            assert!(!p.is_pending(&mut s) && !p.is_in(&s));
            s.run("edit.redo", &json!({})).unwrap();
            assert_eq!(s.doc, proposed);
            assert!(p.resolve(&mut s, accept).unwrap());
            assert!(review::changes(&mut s).unwrap().is_empty());
            assert!(!p.is_pending(&mut s));
            assert_eq!(p.is_in(&s), accept);
            assert_eq!(last(&s) == proposed.final_text(StoryRef::Body), accept);
            if !accept {
                assert_eq!(last(&s), before.final_text(StoryRef::Body));
            }
            s.run("edit.undo", &json!({})).unwrap();
            assert_eq!(s.doc, proposed);
            assert!(p.is_pending(&mut s));
        }
    }
}

#[test]
fn formatting_comments_and_notes_survive() {
    let mut s = session("The old pond is home to many ducks.");
    select(&mut s, 0, "old pond");
    s.run("format.bold", &json!({})).unwrap();
    select(&mut s, 0, "ducks");
    annotations::add_comment(&mut s, "How many?").unwrap();
    selection::set_caret(&mut s, &Pos::body(0, 12), false).unwrap();
    s.run("references.footnote", &json!({})).unwrap();
    let passage = document(&s);
    let numbered = passage.numbered();
    assert_eq!(numbered, "[1] The old pond⟦1⟧ is home to many ducks.\n");
    // Losing the note is refused and leaves everything as it was.
    let before = s.doc.clone();
    let lost = propose(
        &mut s,
        &passage,
        &[replace(1, "The pond is home to ducks.")],
    );
    assert!(lost.unwrap_err().contains("⟦1⟧"));
    assert_eq!(s.doc, before);
    let p = propose(
        &mut s,
        &passage,
        &[replace(
            1,
            "The quiet pond⟦1⟧ is home to forty happy ducks.",
        )],
    )
    .unwrap();
    p.resolve(&mut s, true).unwrap();
    let para = s.doc.para_at(&Pos::body(0, 0)).unwrap();
    let bold: String = para
        .run_ranges()
        .filter(|(_, c)| c.bold == Some(true))
        .map(|(r, _)| &para.text[r])
        .collect();
    assert_eq!(bold.replace('\u{FFFC}', ""), "quiet pond");
    assert!(
        para.objects
            .iter()
            .any(|o| matches!(o, InlineObject::NoteRef { .. }))
    );
    assert_eq!(annotations::comments(&s).len(), 1);
    let id = annotations::comments(&s)[0].id;
    annotations::goto_comment(&mut s, id).unwrap();
    assert_eq!(s.selected_text(), "ducks");
}

#[test]
fn paragraphs_are_added_and_removed() {
    for accept in [true, false] {
        let mut s = session("One.\nTwo.\nThree.");
        let passage = document(&s);
        let edits = [
            Edit::After(1, "One and a half.".into()),
            replace(2, ""),
            Edit::After(3, "Four.".into()),
            Edit::After(3, "Five.".into()),
        ];
        let p = propose(&mut s, &passage, &edits).unwrap();
        assert_eq!(document(&s).numbered(), passage.numbered());
        p.resolve(&mut s, accept).unwrap();
        let wanted = if accept {
            "One.\nOne and a half.\nThree.\nFour.\nFive."
        } else {
            "One.\nTwo.\nThree."
        };
        assert_eq!(s.doc.plain_text(StoryRef::Body), wanted);
        assert!(review::changes(&mut s).unwrap().is_empty());
    }
}

#[test]
fn a_second_proposal_takes_the_place_of_the_first() {
    let mut s = session("The pond is big.\nEnd.");
    let passage = document(&s);
    let first = propose(
        &mut s,
        &passage,
        &[
            replace(1, "The pond is enormous."),
            Edit::After(1, "Come and see.".into()),
        ],
    )
    .unwrap();
    let second = propose(&mut s, &passage, &[replace(1, "The pond is tiny.")]).unwrap();
    assert!(!first.is_pending(&mut s));
    assert!(second.is_pending(&mut s));
    assert_eq!(last(&s), "The pond is tiny.\nEnd.");
    // Two proposals in different places are answered apart.
    let third = propose(&mut s, &passage, &[replace(2, "The end.")]).unwrap();
    second.resolve(&mut s, false).unwrap();
    assert!(third.is_pending(&mut s));
    third.resolve(&mut s, true).unwrap();
    assert_eq!(
        s.doc.plain_text(StoryRef::Body),
        "The pond is big.\nThe end."
    );
}

#[test]
fn other_people_keep_their_changes() {
    let mut s = session("The pond is big.");
    s.author = "Ana".into();
    s.run("review.trackChanges", &json!({"value": true}))
        .unwrap();
    select(&mut s, 0, "big");
    s.run("text.insert", &json!({"text": "deep"})).unwrap();
    let passage = document(&s);
    assert_eq!(passage.numbered(), "[1] The pond is deep.\n");
    let p = propose(&mut s, &passage, &[replace(1, "Our pond is deep.")]).unwrap();
    assert_eq!(last(&s), "Our pond is deep.");
    p.resolve(&mut s, true).unwrap();
    let left = review::changes(&mut s).unwrap();
    assert_eq!(left.len(), 1);
    assert_eq!(left[0].author, "Ana");
}

#[test]
fn the_passage_is_found_after_writing_above_it() {
    let mut s = session("Title\nThe pond is big.\nEnd.");
    select(&mut s, 1, "pond");
    let passage = assistant::selection(&s).unwrap();
    assert_eq!(
        (passage.numbered().as_str(), passage.title().as_str()),
        ("[1] The pond is big.\n", "pond")
    );
    selection::set_caret(&mut s, &Pos::body(0, 0), false).unwrap();
    s.run("text.insert", &json!({"text": "New\rOther\r"}))
        .unwrap();
    assert_eq!(passage.now(&s).numbered(), passage.numbered());
    propose(&mut s, &passage, &[replace(1, "The pond is small.")]).unwrap();
    assert!(last(&s).contains("The pond is small."));
    passage.select(&mut s).unwrap();
    assert_eq!(s.selected_text(), "pond");
    // A paragraph that says something else now is not the one it read.
    let passage = document(&s);
    select(&mut s, 0, "New");
    s.run("text.insert", &json!({"text": "Newest"})).unwrap();
    assert!(
        propose(&mut s, &passage, &[replace(1, "x")])
            .unwrap_err()
            .contains("changed")
    );
}

#[test]
fn nothing_changes_when_it_cannot() {
    let mut s = session("One.");
    let passage = document(&s);
    let before = s.doc.clone();
    for edits in [
        vec![],
        vec![replace(1, "One.")],
        vec![replace(0, "x")],
        vec![replace(2, "x")],
        vec![replace(1, "a"), replace(1, "b")],
    ] {
        assert!(propose(&mut s, &passage, &edits).is_err());
    }
    s.doc.settings.protection = Some("readOnly".into());
    assert!(propose(&mut s, &passage, &[replace(1, "x")]).is_err());
    s.doc.settings.protection = None;
    assert_eq!(s.doc, before);
}

#[test]
fn tables_and_files_keep_the_proposal() {
    let mut s = session("Before");
    s.run("insert.table", &json!({"rows": 1, "cols": 2}))
        .unwrap();
    s.run("text.insert", &json!({"text": "big pond"})).unwrap();
    let passage = document(&s);
    let n = passage
        .numbered()
        .lines()
        .position(|l| l.ends_with("big pond"))
        .unwrap()
        + 1;
    propose(&mut s, &passage, &[replace(n, "small \"pond\"")]).unwrap();
    assert!(last(&s).contains("small \"pond\""));
    let path = std::env::temp_dir().join(format!("leaf-assistant-{}.docx", std::process::id()));
    saving::save(&mut s, &path).unwrap();
    let mut copy = wordcraft_gnome::open_document(&path).unwrap();
    std::fs::remove_file(path).unwrap();
    assert!(
        review::changes(&mut copy)
            .unwrap()
            .iter()
            .all(|c| c.author == author())
    );
    review::resolve_all(&mut copy, true).unwrap();
    assert!(
        copy.doc
            .plain_text(StoryRef::Body)
            .contains("small \"pond\"")
    );
}

#[test]
fn the_caret_stays_where_the_person_writes() {
    let mut s = session("One two three.\nFour five six.");
    let passage = document(&s);
    // In the middle of a changed paragraph, and in one after a new one.
    for (block, before, edits) in [
        (0, "three", vec![replace(1, "Zero one and two three.")]),
        (
            1,
            "five",
            vec![Edit::After(1, "New.".into()), replace(1, "One.")],
        ),
    ] {
        let at = s
            .doc
            .para_at(&Pos::body(block, 0))
            .unwrap()
            .text
            .find(before)
            .unwrap();
        selection::set_caret(&mut s, &Pos::body(block, at), false).unwrap();
        propose(&mut s, &passage, &edits).unwrap();
        let text = &s.doc.para_at(&s.sel.focus).unwrap().text;
        assert!(text[s.sel.focus.off..].starts_with(before), "{text}");
        s.run("edit.undo", &json!({})).unwrap();
    }
    // A selection elsewhere is kept, and one over the changes makes way.
    select(&mut s, 1, "five");
    propose(&mut s, &passage, &[replace(1, "One two.")]).unwrap();
    assert_eq!(s.selected_text(), "five");
    propose(&mut s, &passage, &[replace(2, "Four seven six.")]).unwrap();
    assert!(s.sel.is_collapsed());
}

#[test]
fn the_card_shows_only_the_sentences_that_change() {
    let mut s = session("The pond is old. We clean it on Saturdays. Bring gloves.");
    let passage = document(&s);
    let text = |s: &mut Session, new: &str| propose(s, &passage, &[replace(1, new)]).unwrap().text;
    assert_eq!(
        text(
            &mut s,
            "The pond is old. We clean it on Sundays at ten. Bring gloves."
        ),
        "We clean it on Sundays at ten."
    );
    assert_eq!(
        text(&mut s, "The pond is old. Bring gloves."),
        "Bring gloves."
    );
}

#[test]
fn a_translation_takes_its_language() {
    let mut s = session("The pond is deep.\nBring gloves.");
    wordcraft_gnome::proofing_defaults::apply(&mut s, "en-GB", true).unwrap();
    let before = s.doc.clone();
    let passage = document(&s);
    let lang = |s: &Session, block: usize| {
        let p = s.doc.para_at(&Pos::body(block, 0)).unwrap();
        let runs: Vec<_> = p.run_ranges().filter(|(_, c)| c.ins.is_some()).collect();
        assert!(!runs.is_empty());
        runs.iter()
            .map(|(_, c)| c.lang.clone())
            .collect::<std::collections::HashSet<_>>()
    };
    let edits = [replace(1, "El estanque es hondo.")];
    let p = propose_in(&mut s, &passage, &edits, Some("es-ES")).unwrap();
    assert_eq!(lang(&s, 0), [Some("es-ES".to_string())].into());
    assert!(!s.doc.settings.track_changes);
    // One card and one undo step, like any other, and no formatting changes to accept.
    assert!(p.resolve(&mut s, true).unwrap());
    assert!(review::changes(&mut s).unwrap().is_empty());
    for _ in 0..2 {
        s.run("edit.undo", &json!({})).unwrap();
    }
    assert_eq!(s.doc, before);
    // The same language, or one that does not exist, leaves the text as it was.
    for language in ["en-US", "not a language"] {
        propose_in(
            &mut s,
            &passage,
            &[replace(2, "Bring boots.")],
            Some(language),
        )
        .unwrap();
        assert_eq!(lang(&s, 1), [None].into());
        s.run("edit.undo", &json!({})).unwrap();
    }
}

#[test]
fn a_reopened_document_recognises_its_proposals() {
    let file = std::env::temp_dir().join(format!("leaf-reopened-{}.docx", std::process::id()));
    let mut s = session("The pond is very big.\nBring gloves.\nLook at the ducks.");
    select(&mut s, 1, "gloves");
    let passage = assistant::selection(&s).unwrap();
    let p = propose(&mut s, &passage, &[replace(1, "Bring gloves and boots.")]).unwrap();
    saving::save(&mut s, &file).unwrap();
    let saved = json!([passage.save(), p.save()]).to_string();
    let saved: serde_json::Value = serde_json::from_str(&saved).unwrap();

    let mut s = wordcraft_gnome::open_document(&file).unwrap();
    std::fs::remove_file(&file).unwrap();
    assert_eq!(assistant::Passage::load(&saved[0]), Some(passage));
    let p = assistant::Proposed::load(&s, &saved[1]).unwrap();
    assert!(p.is_pending(&mut s));
    assert!(p.resolve(&mut s, true).unwrap());
    assert!(p.is_in(&s) && !p.is_pending(&mut s));
    assert_eq!(assistant::Passage::load(&json!({})), None);
}
