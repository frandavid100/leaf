use serde_json::json;
use wordcraft_doc::{Document, Pos};
use wordcraft_engine::Session;
use wordcraft_gnome::{open_document, references, saving, selection};
#[test]
fn imported_toc_edits_the_existing_automatic_index_with_undo_and_docx() {
    let mut s = Session::new(Document::from_text("First heading\nA paragraph"));
    s.run("para.style", &json!({"style":"Heading1"})).unwrap();
    s.run(
        "references.toc",
        &json!({"title":"Contents","levels":2,"hyperlinks":true}),
    )
    .unwrap();
    let file = std::env::temp_dir().join("leaf29-imported-toc.docx");
    saving::save(&mut s, &file).unwrap();
    let mut s = open_document(&file).unwrap();
    let (at, code) = references::toc_field(&s).unwrap();
    assert!(references::toc_at(&s, &at));
    selection::set_caret(&mut s, &at, false).unwrap();
    let before = s.doc.clone();
    references::edit_toc(&mut s, &at, &format!("{code} \\n \"1-2\""), None).unwrap();
    assert!(references::toc_field(&s).unwrap().1.contains("\\n"));
    s.run("edit.undo", &json!({})).unwrap();
    assert_eq!(s.doc, before);
    s.run("edit.redo", &json!({})).unwrap();
    saving::save(&mut s, &file).unwrap();
    let copy = open_document(&file).unwrap();
    assert!(references::toc_field(&copy).unwrap().1.contains("\\n"));
    std::fs::remove_file(file).unwrap();
}

fn titled(titles: &[&str]) -> Session {
    let mut s = Session::new(Document::from_text(&titles.join("\n")));
    for text in titles {
        s.run("select.text", &json!({"text":text})).unwrap();
        s.run("para.style", &json!({"style":"Heading1"})).unwrap();
    }
    s
}

fn contents(s: &Session) -> Vec<Vec<String>> {
    let text = |i: usize| s.doc.body[i].as_para().unwrap().plain_text();
    references::toc_spans(s)
        .iter()
        .map(|(a, b)| {
            (a.path.last()..=b.path.last())
                .map(text)
                .filter(|t| t.contains('\t'))
                .collect()
        })
        .collect()
}

#[test]
fn a_second_index_is_added_below_the_caret_and_edited_alone() {
    let mut s = titled(&["Alpha", "Beta"]);
    s.run("caret.docStart", &json!({})).unwrap();
    references::insert_toc(&mut s, &json!({"title":"First","levels":2})).unwrap();
    let first = contents(&s);
    let last = s.doc.body.len() - 1;
    selection::set_caret(&mut s, &Pos::body(last, 0), false).unwrap();
    let before = s.doc.clone();
    let depth = s.undo_depth();
    references::insert_toc(&mut s, &json!({"title":"Second","levels":4})).unwrap();
    assert_eq!(contents(&s).len(), 2);
    assert!(contents(&s).contains(&first[0]));
    assert_eq!(s.undo_depth(), depth + 1);
    s.run("edit.undo", &json!({})).unwrap();
    assert_eq!(s.doc, before);
    s.run("edit.redo", &json!({})).unwrap();

    // Both survive saving, each around its own entries.
    let file = std::env::temp_dir().join("leaf55-two-indexes.docx");
    saving::save(&mut s, &file).unwrap();
    let mut s = open_document(&file).unwrap();
    std::fs::remove_file(&file).unwrap();
    assert_eq!(contents(&s), [first[0].clone(), first[0].clone()]);

    // Editing the second leaves the first one's instruction alone.
    let (start, _) = references::toc_spans(&s)
        .into_iter()
        .max_by_key(|(a, _)| a.path.last())
        .unwrap();
    let (at, code) = references::toc_field_at(&s, &start).unwrap();
    assert!(code.contains("1-4"), "{code}");
    let own = references::toc_field(&s).unwrap().1;
    references::edit_toc(&mut s, &at, "TOC \\n \\o \"1-1\"", None).unwrap();
    let (start, _) = references::toc_spans(&s)
        .into_iter()
        .max_by_key(|(a, _)| a.path.last())
        .unwrap();
    assert!(
        references::toc_field_at(&s, &start)
            .unwrap()
            .1
            .contains("\\n")
    );
    assert_eq!(references::toc_field(&s).unwrap().1, own);
}

#[test]
fn update_refreshes_every_index() {
    let mut s = titled(&["Alpha", "Beta"]);
    s.run("caret.docStart", &json!({})).unwrap();
    references::insert_toc(&mut s, &json!({"title":"First"})).unwrap();
    s.run("caret.docEnd", &json!({})).unwrap();
    references::insert_toc(&mut s, &json!({"title":"Second"})).unwrap();
    s.run("select.text", &json!({"text":"Beta","occurrence":2}))
        .unwrap();
    s.run("text.insert", &json!({"text":"Gamma"})).unwrap();
    references::update(&mut s).unwrap();
    for entries in contents(&s) {
        assert_eq!(entries.len(), 2);
        assert!(entries[1].starts_with("Gamma\t"), "{entries:?}");
    }
}
