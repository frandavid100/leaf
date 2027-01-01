use serde_json::json;
use wordcraft_doc::{Document, Pos, StoryRef};
use wordcraft_engine::Session;
use wordcraft_gnome::{
    annotations as a,
    editing::{self, Edit},
    saving, selection,
};

fn session() -> Session {
    Session::new(Document::from_text(
        "Café con emoji 🦊.\nOtro párrafo para comentar.",
    ))
}

#[test]
fn bookmarks_preserve_selection_history_and_reject_silent_replacement() {
    let mut s = session();
    selection::select_range(&mut s, &Pos::body(0, 0), &Pos::body(1, 5)).unwrap();
    let text = selection::copy_text(&mut s).unwrap();
    a::add_bookmark(&mut s, "Examen_1").unwrap();
    a::goto_bookmark(&mut s, "Examen_1").unwrap();
    assert_eq!(selection::copy_text(&mut s).unwrap(), text);
    let rev = s.rev();
    assert!(a::add_bookmark(&mut s, "Examen_1").is_err());
    assert!(a::add_bookmark(&mut s, "_hidden").is_err());
    assert!(a::add_bookmark(&mut s, "dos palabras").is_err());
    assert_eq!(s.rev(), rev);
    a::delete_bookmark(&mut s, "Examen_1").unwrap();
    assert!(a::bookmarks(&s).is_empty());
    editing::apply(&mut s, Edit::Undo).unwrap();
    assert_eq!(a::bookmarks(&s), ["Examen_1"]);
    editing::apply(&mut s, Edit::Redo).unwrap();
    assert!(a::bookmarks(&s).is_empty());
    // WordCraft replaces names across all stories, including an unused header.
    // A body-only sidebar must not accidentally move a mark it does not show.
    let part = s.doc.add_part(
        wordcraft_doc::PartKind::Header,
        vec![wordcraft_doc::para_block(
            wordcraft_doc::Paragraph::with_text("Header", Default::default()),
        )],
    );
    let at = s.doc.start_of(StoryRef::Part(part));
    selection::set_caret(&mut s, &at, false).unwrap();
    s.run(
        "insert.bookmark",
        &serde_json::json!({"name": "HeaderMark"}),
    )
    .unwrap();
    selection::set_caret(&mut s, &Pos::body(0, 0), false).unwrap();
    let rev = s.rev();
    assert!(a::add_bookmark(&mut s, "HeaderMark").is_err());
    assert_eq!(s.rev(), rev);
}

#[test]
fn comment_threads_edit_resolve_navigate_and_delete_with_undo() {
    let mut s = session();
    s.author = "David".into();
    selection::select_range(&mut s, &Pos::body(0, 0), &Pos::body(0, 5)).unwrap();
    a::add_comment(&mut s, "Revisa el café 🦊").unwrap();
    let root = a::comments(&s)[0].id;
    a::reply(&mut s, root, "Primera respuesta").unwrap();
    let reply = a::comments(&s)
        .iter()
        .find(|c| c.parent == Some(root))
        .unwrap()
        .id;
    a::edit_comment(&mut s, reply, "Respuesta corregida\nSegunda línea").unwrap();
    a::resolve(&mut s, root, true).unwrap();
    assert!(
        a::comments(&s)
            .iter()
            .find(|c| c.id == root)
            .unwrap()
            .resolved
    );
    let rev = s.rev();
    a::goto_comment(&mut s, reply).unwrap();
    assert_eq!(s.rev(), rev, "navigation must not dirty the document");
    assert_eq!(
        Some(s.sel.anchor.off),
        a::comment_anchor(&s, root).map(|p| p.off + 3)
    );
    assert_eq!(selection::copy_text(&mut s).unwrap(), "Café");
    assert_eq!(a::comments(&s)[0].author, "David");
    a::resolve(&mut s, root, false).unwrap();
    a::delete_comment(&mut s, root).unwrap();
    assert!(a::comments(&s).is_empty());
    editing::apply(&mut s, Edit::Undo).unwrap();
    assert_eq!(a::comments(&s).len(), 2);
    assert!(
        a::comments(&s)
            .iter()
            .any(|c| c.text == "Respuesta corregida\nSegunda línea")
    );
}

#[test]
fn annotation_queries_are_read_only_and_protection_is_respected() {
    let mut s = session();
    let rev = s.rev();
    assert!(a::add_comment(&mut s, " \n").is_err());
    assert!(a::bookmarks(&s).is_empty());
    assert!(a::comments(&s).is_empty());
    assert_eq!(s.rev(), rev);
    s.doc.settings.protection = Some("readOnly".into());
    assert!(!a::can_bookmark(&s));
    assert!(!a::can_comment(&s));
    assert!(a::add_comment(&mut s, "Blocked").is_err());
    s.doc.settings.protection = Some("comments".into());
    assert!(!a::can_bookmark(&s));
    assert!(a::can_comment(&s));
    a::add_comment(&mut s, "Allowed").unwrap();
}

#[test]
fn bookmarks_and_comment_threads_roundtrip_docx_and_odt() {
    let dir = std::env::temp_dir().join(format!("leaf-annotations-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    for ext in ["docx", "odt"] {
        let mut s = session();
        selection::select_range(&mut s, &Pos::body(0, 0), &Pos::body(0, 5)).unwrap();
        a::add_bookmark(&mut s, "Café_1").unwrap();
        a::goto_bookmark(&mut s, "Café_1").unwrap();
        a::add_comment(&mut s, "Comentario principal 🦊").unwrap();
        let root = a::comments(&s)[0].id;
        a::reply(&mut s, root, "Respuesta con acento").unwrap();
        a::resolve(&mut s, root, true).unwrap();
        let path = dir.join(format!("annotations.{ext}"));
        saving::save(&mut s, &path).unwrap();
        let mut back = wordcraft_gnome::open_document(&path).unwrap();
        assert_eq!(a::bookmarks(&back), ["Café_1"], "{ext}");
        let list = a::comments(&back);
        assert_eq!(list.len(), 2, "{ext}: {list:?}");
        let main = list.iter().find(|c| c.parent.is_none()).unwrap();
        assert_eq!(main.text, "Comentario principal 🦊", "{ext}");
        assert!(main.resolved, "{ext}");
        let response = list.iter().find(|c| c.parent == Some(main.id)).unwrap();
        assert_eq!(response.text, "Respuesta con acento", "{ext}");
        a::goto_comment(&mut back, response.id).unwrap();
        a::goto_bookmark(&mut back, "Café_1").unwrap();
        assert!(
            back.doc
                .plain_text(StoryRef::Body)
                .contains("Café con emoji 🦊.")
        );
    }
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn odt_bookmark_ranges_and_comments_survive_a_normal_leaf_save() {
    let dir = std::env::temp_dir().join(format!("leaf-annotations-odt-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("bookmarks.odt");
    let mut s = session();
    selection::select_range(&mut s, &Pos::body(0, 0), &Pos::body(0, 5)).unwrap();
    a::add_bookmark(&mut s, "Café_1").unwrap();
    a::goto_bookmark(&mut s, "Café_1").unwrap();
    a::add_comment(&mut s, "Must not disappear").unwrap();
    a::goto_bookmark(&mut s, "Café_1").unwrap();
    let expected = s.sel.clone();
    assert!(saving::format_preservation_error(&s, &path).is_none());
    saving::save(&mut s, &path).unwrap();
    let mut back = wordcraft_gnome::open_document(&path).unwrap();
    assert_eq!(a::bookmarks(&back), ["Café_1"]);
    a::goto_bookmark(&mut back, "Café_1").unwrap();
    assert_eq!(back.sel, expected);
    let comments = a::comments(&back);
    assert_eq!(comments.len(), 1);
    assert_eq!(comments[0].text, "Must not disappear");
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn a_comment_goes_where_word_keeps_it() {
    // Word ignores comments inside notes, text boxes, headers and footers.
    for (command, args) in [
        ("references.footnote", json!({"text": "A source"})),
        ("references.endnote", json!({"text": "A source"})),
        ("insert.textBox", json!({"text": "A source"})),
        ("insert.header", json!({"text": "A source"})),
        ("insert.footer", json!({"text": "A source"})),
    ] {
        let mut s = Session::new(Document::from_text("Some words"));
        s.run(command, &args).unwrap();
        let part = StoryRef::Part(*s.doc.parts.keys().last().unwrap());
        assert!(s.doc.plain_text(part).contains("A source"), "{command}");
        let end = s.doc.end_of(part);
        selection::set_caret(&mut s, &end, false).unwrap();
        let before = s.doc.clone();
        let added = a::add_comment(&mut s, "Is it right?");
        assert_eq!(s.sel.focus, end, "{command}: the caret stays");
        if matches!(command, "insert.header" | "insert.footer") {
            assert!(added.is_err());
            assert_eq!(s.doc, before);
            continue;
        }
        added.unwrap();
        let path = std::env::temp_dir().join(format!("leaf68-{}.docx", std::process::id()));
        saving::save(&mut s, &path).unwrap();
        let copy = wordcraft_gnome::open_document(&path).unwrap();
        std::fs::remove_file(path).unwrap();
        let comments = a::comments(&copy);
        assert_eq!(comments.len(), 1, "{command}");
        assert_eq!(comments[0].text, "Is it right?");
        let anchor = comments[0].anchor.as_ref().unwrap();
        assert_eq!(anchor.story, StoryRef::Body, "{command}");
        s.run("edit.undo", &json!({})).unwrap();
        assert_eq!(s.doc, before, "{command}: one step to undo");
    }
}

#[test]
fn a_comment_says_what_it_is_about_and_threads_read_in_order() {
    let mut s = Session::new(Document::from_text("Bring gloves and  boots.\nSecond."));
    let range = |s: &mut Session, to: Pos| {
        selection::select_range(s, &Pos::body(0, 6), &to).unwrap();
    };
    range(&mut s, Pos::body(0, 23));
    assert_eq!(a::selection_quote(&s), "gloves and boots");
    a::add_comment(&mut s, "Who brings them?").unwrap();
    let root = a::comments(&s)[0].clone();
    assert_eq!(a::comment_quote(&s, &root), "gloves and boots");
    for text in ["First", "Second"] {
        a::reply(&mut s, root.id, text).unwrap();
    }
    let list = a::comments(&s);
    let texts: Vec<_> = a::thread(&list, root.id)
        .into_iter()
        .map(|c| c.text)
        .collect();
    assert_eq!(texts, ["Who brings them?", "First", "Second"]);

    // Over several paragraphs, the words of the first one.
    let end = s.doc.end_of(StoryRef::Body);
    selection::select_range(&mut s, &Pos::body(0, 0), &end).unwrap();
    a::add_comment(&mut s, "All").unwrap();
    let all = a::comments(&s)
        .into_iter()
        .find(|c| c.text == "All")
        .unwrap();
    assert_eq!(a::comment_quote(&s, &all), "Bring gloves and boots.");
}
