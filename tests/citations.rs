//! Citing sources, listing them and changing what they say, from Leaf's own functions.
use serde_json::json;
use wordcraft_doc::{Document, Source, StoryRef};
use wordcraft_engine::{Session, cmd::citations::CiteRef};
use wordcraft_gnome::{citations, open_document, saving};

fn book(author: &str, title: &str, year: &str) -> Source {
    Source {
        kind: "book".into(),
        author: author.into(),
        title: title.into(),
        year: year.into(),
        publisher: "Ariel".into(),
        ..Default::default()
    }
}
fn cite(tag: &str) -> CiteRef {
    CiteRef {
        tag: tag.into(),
        ..Default::default()
    }
}
fn text(s: &Session) -> String {
    s.doc.plain_text(StoryRef::Body)
}
fn end(s: &mut Session) {
    s.run("caret.docEnd", &json!({})).unwrap();
}
fn reopened(s: &mut Session, extension: &str) -> Session {
    static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let path = std::env::temp_dir().join(format!(
        "leaf-citations-{}-{}.{extension}",
        std::process::id(),
        NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
    ));
    saving::save(s, &path).unwrap();
    let read = open_document(&path).unwrap();
    let _ = std::fs::remove_file(&path);
    read
}
/// A document that cites two sources together and lists them.
fn cited() -> (Session, String, String) {
    let mut s = Session::new(Document::from_text("Reading changed "));
    let zola = citations::save_source(&mut s, &book("Zola, Émile", "Lire", "1890")).unwrap();
    let adams = citations::save_source(&mut s, &book("Adams, John", "Books", "2001")).unwrap();
    end(&mut s);
    citations::cite(&mut s, &[cite(&adams), cite(&zola)], false).unwrap();
    (s, zola, adams)
}

#[test]
fn one_citation_of_several_sources_is_edited_whole() {
    let (mut s, zola, _) = cited();
    assert!(
        text(&s).ends_with("(Adams, 2001; Zola, 1890)"),
        "{}",
        text(&s)
    );
    let field = citations::at_caret(&s).expect("the caret is after the citation");
    assert_eq!(field.items.len(), 2);
    let only = CiteRef {
        pages: "14".into(),
        no_author: true,
        ..cite(&zola)
    };
    citations::cite(&mut s, std::slice::from_ref(&only), true).unwrap();
    assert!(text(&s).ends_with("changed (1890, p. 14)"), "{}", text(&s));
    assert_eq!(citations::at_caret(&s).unwrap().items, [only]);
    s.undo();
    assert!(text(&s).ends_with("(Adams, 2001; Zola, 1890)"));
}

#[test]
fn a_changed_source_changes_its_citations_and_the_list() {
    let (mut s, zola, _) = cited();
    s.run("text.insert", &json!({"text": "\n"})).unwrap();
    assert!(!citations::has_bibliography(&s));
    citations::insert_bibliography(&mut s).unwrap();
    assert!(citations::has_bibliography(&s));
    let mut source = citations::source(&s, &zola).unwrap();
    citations::set_field(&mut source, "year", "1891");
    citations::set_field(&mut source, "publisher", "Charpentier");
    assert_eq!(citations::save_source(&mut s, &source).unwrap(), zola);
    let shown = text(&s);
    assert!(
        shown.contains("Zola, 1891)") && shown.contains("Charpentier"),
        "{shown}"
    );
    assert!(!shown.contains("1890"), "{shown}");
}

#[test]
fn every_style_writes_a_citation_and_a_list() {
    let (mut s, ..) = cited();
    s.run("text.insert", &json!({"text": "\n"})).unwrap();
    citations::insert_bibliography(&mut s).unwrap();
    let mut seen = std::collections::HashSet::new();
    for (name, _) in citations::styles() {
        citations::set_style(&mut s, name).unwrap();
        let shown = text(&s);
        assert!(
            shown.contains("Lire") && shown.contains("Books"),
            "{name}: {shown}"
        );
        assert!(
            !shown.contains('⟦') && !shown.contains("  "),
            "{name}: {shown}"
        );
        seen.insert(shown);
    }
    assert!(seen.len() > 8, "the styles differ: {}", seen.len());
}

#[test]
fn a_source_that_is_cited_stays_and_one_that_is_not_can_go() {
    let (mut s, ..) = cited();
    let spare = citations::save_source(&mut s, &book("Gil, Eva", "Hornos", "1999")).unwrap();
    let listed = citations::entries(&s);
    assert_eq!(
        listed
            .iter()
            .map(|e| (e.title.as_str(), e.cited))
            .collect::<Vec<_>>(),
        [("Books", 1), ("Hornos", 0), ("Lire", 1)]
    );
    citations::remove_source(&mut s, &spare).unwrap();
    assert_eq!(citations::entries(&s).len(), 2);
}

#[test]
fn citations_and_the_list_come_back_from_a_word_file() {
    let (mut s, zola, _) = cited();
    let mut source = citations::source(&s, &zola).unwrap();
    citations::set_kind(&mut source, "bookSection");
    citations::set_field(&mut source, "BookTitle", "Obras completas");
    citations::set_field(&mut source, "editor", "Gil, Eva");
    citations::save_source(&mut s, &source).unwrap();
    s.run("text.insert", &json!({"text": "\n"})).unwrap();
    citations::insert_bibliography(&mut s).unwrap();
    for name in ["APA", "ISO 690 (numbers)", "MLA"] {
        let Some((name, _)) = citations::styles().into_iter().find(|(id, _)| *id == name) else {
            continue;
        };
        citations::set_style(&mut s, name).unwrap();
        let mut read = reopened(&mut s, "docx");
        assert_eq!(text(&read), text(&s), "{name}");
        assert_eq!(read.bib_style, s.bib_style);
        assert!(citations::has_bibliography(&read));
        assert_eq!(
            citations::source(&read, &zola),
            citations::source(&s, &zola)
        );
        // Nothing changes by asking for it again.
        citations::update(&mut read).unwrap();
        assert_eq!(text(&read), text(&s), "{name}");
    }
}

#[test]
fn a_field_can_be_emptied() {
    let (mut s, zola, _) = cited();
    let mut source = citations::source(&s, &zola).unwrap();
    for text in ["Obras completas", ""] {
        citations::set_field(&mut source, "BookTitle", text);
        citations::save_source(&mut s, &source).unwrap();
        let kept = citations::source(&s, &zola).unwrap();
        assert_eq!(citations::field(&kept, "BookTitle"), text);
    }
}

#[test]
fn citations_come_back_from_an_odt_file() {
    let (mut s, ..) = cited();
    s.run("text.insert", &json!({"text": "\n"})).unwrap();
    citations::insert_bibliography(&mut s).unwrap();
    let read = reopened(&mut s, "odt");
    assert_eq!(text(&read).trim_end(), text(&s).trim_end());
    assert_eq!(read.doc.sources, s.doc.sources);
    let cited: Vec<usize> = citations::entries(&read).iter().map(|e| e.cited).collect();
    assert_eq!(cited, [1, 1], "both sources of the one citation");
}

#[test]
fn a_form_shows_what_it_was_given() {
    for (index, kind) in citations::kinds().iter().enumerate() {
        let mut source = Source::default();
        citations::set_kind(&mut source, kind.id);
        assert_eq!(citations::kind_of(&source), index, "{}", kind.id);
        for field in kind.main.iter().chain(kind.more) {
            let given = if *field == "accessed" {
                "2026-12-31"
            } else {
                "12"
            };
            citations::set_field(&mut source, field, given);
            assert_eq!(
                citations::field(&source, field),
                given,
                "{} {field}",
                kind.id
            );
            assert!(!citations::field_label(kind.id, field).is_empty());
        }
    }
}
