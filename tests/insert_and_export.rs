//! Dates, symbols, saved pictures, templates, PDF pages and the font of new documents.
use std::path::PathBuf;
use wordcraft_doc::{Document, Pos, StoryRef};
use wordcraft_engine::Session;
use wordcraft_gnome::{
    dates::{Moment, forms},
    editing::{Edit, apply},
    pdf_export::{export_pages, page_list},
    pictures, preferences, proofing_defaults, templates,
};

fn folder(name: &str) -> PathBuf {
    let folder = std::env::temp_dir().join(format!("leaf-insert-{name}-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    folder
}
fn body(s: &Session) -> String {
    s.doc.plain_text(StoryRef::Body)
}
fn picture() -> Vec<u8> {
    wordcraft_engine::cmd::insert::base64_decode(include_str!("fixtures/picture.b64")).unwrap()
}

#[test]
fn dates_are_written_in_the_language_of_the_text() {
    let now = Moment {
        year: 2026,
        month: 12,
        day: 28,
        weekday: 1,
        hour: 0,
        minute: 5,
    };
    assert_eq!(
        forms("es-ES", now),
        [
            "lunes, 28 de diciembre de 2026",
            "28 de diciembre de 2026",
            "28/12/2026",
            "2026-12-28",
            "00:05",
            "28/12/2026 00:05",
        ]
    );
    assert_eq!(forms("en-US", now)[0], "Monday, December 28, 2026");
    assert_eq!(forms("en-US", now)[4], "12:05 AM");
    assert_eq!(forms("en-GB", now)[1], "28 December 2026");
    assert_eq!(forms("de-DE", now)[0], "28.12.2026");
}

#[test]
fn inserted_text_is_kept_exactly() {
    let mut s = Session::new(Document::from_text("x"));
    // "1/2" and "(c)" would be corrected if they were typed.
    for text in ["1/2 o'clock", "28 de diciembre de 2026"] {
        apply(&mut s, Edit::Date(text.into())).unwrap();
    }
    for text in ["→", "👩‍🏫", "(c)"] {
        apply(&mut s, Edit::Symbol(text.into())).unwrap();
    }
    assert_eq!(body(&s), "1/2 o'clock28 de diciembre de 2026→👩‍🏫(c)x");
    let p = s.doc.para_at(&Pos::body(0, 0)).unwrap();
    assert!(p.objects.is_empty(), "the date is text, not a field");
}

#[test]
fn a_picture_is_saved_as_it_was_inserted() {
    let mut s = Session::new(Document::from_text("x"));
    assert!(pictures::file(&s).is_err());
    let bytes = picture();
    pictures::insert_data(&mut s, &bytes).unwrap();
    let place = Pos::body(0, 0);
    pictures::select(&mut s, &place).unwrap();
    let (saved, extension) = pictures::file(&s).unwrap();
    assert_eq!((saved.as_slice(), extension), (bytes.as_slice(), "png"));
}

#[test]
fn a_template_opens_as_a_new_document() {
    let folder = folder("template");
    let s = Session::new(Document::from_text("Querida familia:"));
    assert!(templates::save(&s, &folder.join("carta.docx")).is_err());
    let path = folder.join("carta.dotx");
    templates::save(&s, &path).unwrap();
    assert_eq!(s.path, None);
    assert_eq!(templates::list(&folder).unwrap(), [path.clone()]);
    let new = templates::open(&path).unwrap();
    assert_eq!(
        (body(&new).as_str(), &new.path),
        ("Querida familia:", &None)
    );
}

#[test]
fn some_pages_are_exported() {
    assert_eq!(page_list(" 1-3, 5,2", 5), Some(vec![1, 2, 3, 5]));
    for wrong in ["", "0", "6", "3-1", "1-", "a", "1-2-3", "1,,2"] {
        assert_eq!(page_list(wrong, 5), None, "{wrong}");
    }
    let mut s = Session::new(Document::from_text("uno\ndos\ntres"));
    for block in [2, 1] {
        s.sel = wordcraft_engine::Selection::caret(Pos::body(block, 0));
        s.run("layout.break", &serde_json::json!({"kind": "page"}))
            .unwrap();
    }
    let total = s.layout().pages.len();
    assert_eq!(total, 3);
    let folder = folder("pdf");
    let count = |name: &str| {
        let bytes = std::fs::read(folder.join(name)).unwrap();
        let text = String::from_utf8_lossy(&bytes).into_owned();
        text.matches("/Type /Page\n").count()
            + text.matches("/Type /Page ").count()
            + text.matches("/Type/Page/").count()
            + text.matches("/Type /Page/").count()
    };
    assert_eq!(
        export_pages(&mut s, &folder.join("a.pdf"), "1,3", true),
        Ok(None)
    );
    assert_eq!(count("a.pdf"), 2);
    assert!(export_pages(&mut s, &folder.join("b.pdf"), "4", true).is_err());
    assert!(!folder.join("b.pdf").exists());
}

#[test]
fn new_documents_use_the_chosen_font() {
    // SAFETY: the only test in this file that reads or changes the environment.
    unsafe { std::env::set_var("XDG_CONFIG_HOME", folder("config")) };
    let original = proofing_defaults::new_document().doc.styles;
    preferences::set_document_font(Some(("Lora", 11.5))).unwrap();
    let s = proofing_defaults::new_document();
    assert!(s.is_untouched_blank());
    let resolved = s.doc.styles.resolve_char(None, &Default::default());
    assert_eq!((resolved.font.as_str(), resolved.size), ("Lora", 11.5));
    preferences::set_document_font(None).unwrap();
    assert_eq!(proofing_defaults::new_document().doc.styles, original);

    for n in 0..12 {
        preferences::add_recent_symbol(&n.to_string()).unwrap();
    }
    preferences::add_recent_symbol("5").unwrap();
    let recent = preferences::recent_symbols();
    assert_eq!(
        (recent.len(), recent[0].as_str(), recent[1].as_str()),
        (10, "5", "11")
    );
}
