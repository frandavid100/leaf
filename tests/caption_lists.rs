//! Lists of figures and of tables, and what titles are called in each language.
use serde_json::json;
use wordcraft_doc::{Document, StoryRef};
use wordcraft_engine::Session;
use wordcraft_gnome::{caption_lists, caption_lists::Kind, open_document, references, saving};

fn titled(language: &str) -> Session {
    let mut doc = Document::from_text("Kiln\nPress\nPlan\nBelow");
    std::sync::Arc::make_mut(&mut doc.styles).default_chr.lang = Some(language.into());
    let mut s = Session::new(doc);
    for (text, kind) in [("Kiln", Kind::Figures), ("Press", Kind::Tables)] {
        let label = caption_lists::label_for(&s, kind);
        title(&mut s, text, &label);
    }
    title(&mut s, "Plan", "Mapa");
    s.run("caret.docStart", &json!({})).unwrap();
    s
}
fn title(s: &mut Session, text: &str, label: &str) {
    s.run("select.text", &json!({"text": text})).unwrap();
    s.run("references.caption", &json!({"label": label, "text": text}))
        .unwrap();
}
fn text(s: &Session) -> String {
    s.doc.plain_text(StoryRef::Body)
}
fn ident(s: &Session, kind: Kind) -> String {
    let labels = caption_lists::labels(s);
    labels.into_iter().find(|l| l.kind == kind).unwrap().ident
}

#[test]
fn titles_are_called_as_the_document_does() {
    let s = titled("es-ES");
    let found: Vec<_> = caption_lists::labels(&s)
        .into_iter()
        .map(|l| (l.ident, l.kind))
        .collect();
    assert_eq!(
        found,
        [
            ("Ilustración".to_string(), Kind::Figures),
            ("Tabla".to_string(), Kind::Tables),
            ("Mapa".to_string(), Kind::Other)
        ]
    );
    assert_eq!(
        caption_lists::label_for(&titled("en-GB"), Kind::Tables),
        "Table"
    );
    // A document that says Figure goes on saying it, whatever its language.
    let mut s = Session::new(Document::from_text("Kiln"));
    title(&mut s, "Kiln", "Figure");
    std::sync::Arc::make_mut(&mut s.doc.styles).default_chr.lang = Some("es-ES".into());
    assert_eq!(caption_lists::label_for(&s, Kind::Figures), "Figure");
}

#[test]
fn a_list_gathers_its_titles_changes_and_comes_back() {
    let mut s = titled("es-ES");
    let before = text(&s);
    for (kind, name) in [(Kind::Figures, "Figuras"), (Kind::Tables, "Tablas")] {
        let ident = ident(&s, kind);
        caption_lists::insert(&mut s, &ident, name).unwrap();
    }
    let lists = "Figuras\nIlustración 1: Kiln\t1\nTablas\nTabla 1: Press\t1\n";
    assert!(text(&s).starts_with(lists), "{}", text(&s));
    assert!(references::has_index(&s));

    let entry = wordcraft_doc::Pos::body(1, 0);
    let (start, options) = caption_lists::at(&s, &entry).expect("a list");
    assert_eq!(options, caption_lists::Options::default());
    let bare = caption_lists::Options {
        label: false,
        pages: false,
        right: true,
    };
    caption_lists::change(&mut s, &start, &bare).unwrap();
    assert!(
        text(&s).starts_with("Figuras\nKiln\nTablas\nTabla 1: Press\t1\n"),
        "{}",
        text(&s)
    );
    assert_eq!(caption_lists::at(&s, &entry).unwrap().1, bare);
    s.undo();
    assert!(text(&s).starts_with(lists), "{}", text(&s));

    for extension in ["docx", "odt"] {
        let path =
            std::env::temp_dir().join(format!("leaf-lists-{}.{extension}", std::process::id()));
        saving::save(&mut s, &path).unwrap();
        let mut read = open_document(&path).unwrap();
        let _ = std::fs::remove_file(&path);
        assert!(
            text(&read).starts_with(lists),
            "{extension}: {}",
            text(&read)
        );
        assert!(caption_lists::at(&read, &entry).is_some(), "{extension}");
        // A new title enters the list when the indexes are updated, and only then.
        title(&mut read, "Below", "Ilustración");
        references::update(&mut read).unwrap();
        assert!(
            text(&read).contains("Kiln\t1\nIlustración 2: Below\t1\nTablas"),
            "{extension}: {}",
            text(&read)
        );
    }
    s.undo();
    s.undo();
    assert_eq!(text(&s), before);
}

#[test]
fn a_reference_finds_titles_in_any_language() {
    let mut s = titled("es-ES");
    let targets = caption_lists::reference_targets(&s, "figure");
    assert_eq!(targets.len(), 1);
    let to = caption_lists::reference_kind(&s, "figure", &targets[0].0);
    s.run("caret.docEnd", &json!({})).unwrap();
    s.run(
        "insert.crossReference",
        &json!({"to": to, "target": targets[0].0, "show": "text"}),
    )
    .unwrap();
    assert!(
        text(&s).ends_with("BelowIlustración 1: Kiln"),
        "{}",
        text(&s)
    );
}
