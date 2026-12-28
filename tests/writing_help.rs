//! Spanish quotes, own replacements, personal words, cleaning, notes, hyphens and repeating.
use serde_json::json;
use std::sync::{Mutex, MutexGuard};
use wordcraft_doc::{Document, PartKind, Pos, StoryRef};
use wordcraft_engine::Session;
use wordcraft_gnome::{
    autocorrect::{self, Correction},
    cleaning::{Cleaned, clean},
    editing::{Edit, apply},
    formatting::{self, Format},
    history::RepeatAction,
    open_document, proofing, proofing_defaults, references, review, saving,
    selection::{select_range, set_caret},
};

/// Preferences live in one folder for the whole process, so the tests take turns.
fn preferences() -> MutexGuard<'static, ()> {
    static TURN: Mutex<()> = Mutex::new(());
    let turn = TURN.lock().unwrap_or_else(|e| e.into_inner());
    let folder = std::env::temp_dir().join(format!("leaf-writing-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&folder);
    // SAFETY: every test of this file holds the lock while it runs.
    unsafe { std::env::set_var("XDG_CONFIG_HOME", folder) };
    turn
}
fn session(text: &str) -> Session {
    let mut s = Session::new(Document::from_text(text));
    proofing::configure(&mut s);
    s
}
fn spanish(text: &str) -> Session {
    let mut s = session(text);
    proofing_defaults::apply(&mut s, "es-ES", true).unwrap();
    s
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

#[test]
fn spanish_quotes_nest_and_can_be_turned_off() {
    let _turn = preferences();
    let mut s = spanish("");
    typed(&mut s, "Dijo: \"Lee \"Platero\" hoy\". (\"Sí\")");
    assert_eq!(body(&s), "Dijo: «Lee “Platero” hoy». («Sí»)");
    let mut s = session("");
    typed(&mut s, "Say \"yes\"");
    assert_eq!(body(&s), "Say “yes”");

    autocorrect::set_enabled(Correction::SpanishQuotes, false).unwrap();
    let mut s = spanish("");
    typed(&mut s, "Un \"sí\"");
    assert_eq!(body(&s), "Un “sí”");
    autocorrect::set_enabled(Correction::SpanishQuotes, true).unwrap();
    autocorrect::set_enabled(Correction::Quotes, false).unwrap();
    let mut s = spanish("");
    typed(&mut s, "Un \"sí\"");
    assert_eq!(body(&s), "Un \"sí\"");
}

#[test]
fn own_replacements_are_used_while_typing() {
    let _turn = preferences();
    autocorrect::add_replacement(" tb ", "también").unwrap();
    autocorrect::add_replacement("atte", "Atentamente, la tutora").unwrap();
    autocorrect::add_replacement("tb", "también").unwrap();
    for (from, to) in [("", "x"), ("dos palabras", "x"), ("x", " "), ("x", "x")] {
        assert!(autocorrect::add_replacement(from, to).is_err());
    }
    assert_eq!(autocorrect::replacements().len(), 2);
    let mut s = spanish("");
    typed(&mut s, "Yo tb voy. Atte ");
    assert_eq!(body(&s), "Yo también voy. Atentamente, la tutora ");
    autocorrect::remove_replacement("tb").unwrap();
    let mut s = spanish("");
    typed(&mut s, "yo tb voy ");
    assert_eq!(body(&s).to_lowercase(), "yo tb voy ");
}

#[test]
fn personal_words_are_added_and_deleted() {
    let _turn = preferences();
    proofing::change_personal_word("Zyrkania", true).unwrap();
    assert!(proofing::change_personal_word("dos palabras", true).is_err());
    assert_eq!(proofing::personal_words(), ["zyrkania"]);
    let file = wordcraft_gnome::preferences::config_root().join("custom-dictionary.txt");
    let saved = || std::fs::read_to_string(&file).unwrap().to_lowercase();
    assert!(saved().contains("zyrkania"));
    proofing::change_personal_word("Zyrkania", false).unwrap();
    assert!(proofing::personal_words().is_empty());
    assert!(!saved().contains("zyrkania"));
}

#[test]
fn cleaning_removes_spare_spaces_and_empty_paragraphs() {
    let _turn = preferences();
    let mut s = session("  Uno  dos \n\n   \ntres\u{a0} \tcuatro   cinco\n");
    let done = clean(&mut s).unwrap();
    assert_eq!(body(&s), "Uno dos\ntres\u{a0} \tcuatro cinco\n");
    assert_eq!(
        done,
        Cleaned {
            spaces: 9,
            paragraphs: 2
        }
    );
    assert_eq!(clean(&mut s).unwrap(), Cleaned::default());
    apply(&mut s, Edit::Undo).unwrap();
    assert!(body(&s).starts_with("  Uno  dos \n\n"), "one step");

    // Only the selection.
    let mut s = session("a  b\nc  d");
    select_range(&mut s, &Pos::body(1, 0), &Pos::body(1, 4)).unwrap();
    clean(&mut s).unwrap();
    assert_eq!(body(&s), "a  b\nc d");
}

#[test]
fn cleaning_keeps_paragraphs_around_tables() {
    let _turn = preferences();
    let mut s = session("\nfin");
    s.run("insert.table", &json!({"rows": 1, "cols": 1}))
        .unwrap();
    let blocks = s.doc.body.len();
    clean(&mut s).unwrap();
    assert!(s.doc.body.len() + 1 >= blocks);
    assert!(
        s.doc
            .body
            .iter()
            .any(|b| matches!(b.as_ref(), wordcraft_doc::Block::Table(_)))
    );
    assert!(body(&s).ends_with("fin"));
}

#[test]
fn every_change_is_resolved_at_once() {
    let _turn = preferences();
    for (accept, expected) in [(true, "unos dos"), (false, "uno dos")] {
        let mut s = session("uno dos");
        s.run("review.trackChanges", &json!({"value": true}))
            .unwrap();
        set_caret(&mut s, &Pos::body(0, 3), false).unwrap();
        typed(&mut s, "s");
        assert_eq!(review::changes(&mut s).unwrap().len(), 1);
        review::resolve_all(&mut s, accept).unwrap();
        assert!(review::changes(&mut s).unwrap().is_empty());
        assert_eq!(body(&s), expected);
    }
}

#[test]
fn notes_change_kind_and_survive_a_file() {
    let _turn = preferences();
    let mut s = session("texto");
    assert!(references::convert_notes(&mut s, true).is_err());
    references::insert_footnote(&mut s).unwrap();
    typed(&mut s, "nota");
    references::convert_notes(&mut s, true).unwrap();
    let kinds = |s: &Session| s.doc.parts.values().map(|p| p.kind).collect::<Vec<_>>();
    assert!(kinds(&s).contains(&PartKind::Endnote));
    let path = std::env::temp_dir().join(format!("leaf-endnote-{}.docx", std::process::id()));
    saving::save(&mut s, &path).unwrap();
    let mut again = open_document(&path).unwrap();
    assert!(kinds(&again).contains(&PartKind::Endnote));
    references::convert_notes(&mut again, false).unwrap();
    assert!(kinds(&again).contains(&PartKind::Footnote));
}

#[test]
fn hyphenation_divides_spanish_words_and_is_saved() {
    let _turn = preferences();
    let text = "extraordinariamente electroencefalografista internacionalización ".repeat(12);
    let mut s = spanish(&text);
    let lines = |s: &mut Session| {
        let caret = s.doc.end_of(StoryRef::Body);
        let place = s.layout().caret_on(&caret, 0).unwrap();
        (place.page, place.top)
    };
    let before = lines(&mut s);
    s.run("layout.hyphenation", &json!({"value": true}))
        .unwrap();
    assert!(lines(&mut s) < before, "the text takes fewer lines");
    for ext in ["docx", "odt"] {
        let path = std::env::temp_dir().join(format!("leaf-hyphen-{}.{ext}", std::process::id()));
        saving::save(&mut s, &path).unwrap();
        let again = open_document(&path).unwrap();
        assert!(again.doc.settings.auto_hyphenation, "{ext}");
    }
}

#[test]
fn symbols_and_headings_repeat() {
    let _turn = preferences();
    let mut s = session("uno\ndos");
    apply(&mut s, Edit::Symbol("—".into())).unwrap();
    let action = RepeatAction::capture(&s).unwrap();
    set_caret(&mut s, &Pos::body(1, 0), false).unwrap();
    action.apply(&mut s).unwrap();
    assert_eq!(body(&s), "—uno\n—dos");
    for (format, style) in [
        (Format::Heading4, "Heading4"),
        (Format::Heading5, "Heading5"),
        (Format::Heading6, "Heading6"),
    ] {
        formatting::apply(&mut s, format).unwrap();
        let p = s.doc.para_at(&Pos::body(1, 0)).unwrap();
        assert_eq!(p.props.style.as_deref(), Some(style));
        assert!(RepeatAction::capture(&s).is_some());
    }
}
