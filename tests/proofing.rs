use serde_json::json;
use wordcraft_doc::{Document, Pos, StoryRef};
use wordcraft_engine::Session;
use wordcraft_gnome::{proofing, selection};

#[test]
fn explicit_issue_list_and_navigation_work_with_live_checking_disabled() {
    proofing::initialize();
    let mut session = Session::new(Document::from_text("El qqqmanualzz examen."));
    proofing::language(&mut session, "es-ES", false, true).unwrap();
    session.view.proofing = false;
    session.prefs.check_spelling = false;
    let before = (
        session.doc.clone(),
        session.rev(),
        session.undo_depth(),
        session.dirty,
    );
    let issues = proofing::issues(&session);
    let issue = issues.iter().find(|i| i.text == "qqqmanualzz").unwrap();
    proofing::select(&mut session, issue).unwrap();
    assert_eq!(selection::copy_text(&mut session).unwrap(), "qqqmanualzz");
    assert_eq!(
        (
            session.doc.clone(),
            session.rev(),
            session.undo_depth(),
            session.dirty
        ),
        before
    );
    assert!(!session.view.proofing);
}

#[test]
fn english_suggestions_replacement_and_custom_dictionary() {
    proofing::initialize();
    let mut s = Session::new(Document::from_text("The qqqspelingzzz word."));
    proofing::language(&mut s, "en-US", false, true).unwrap();
    let issue = proofing::issues(&s)
        .into_iter()
        .find(|i| i.text == "qqqspelingzzz")
        .unwrap();
    let original = s.doc.clone();
    let depth = s.undo_depth();
    proofing::replace(&mut s, &issue, "example").unwrap();
    assert_eq!(s.doc.plain_text(StoryRef::Body), "The example word.");
    assert_eq!(s.undo_depth(), depth + 1);
    s.run("edit.undo", &json!({})).unwrap();
    assert_eq!(s.doc, original);
    let folder = std::env::temp_dir().join(format!("leaf-dictionary-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let path = folder.join("custom.txt");
    s.user_dict_path = Some(path.clone());
    let (doc, rev, depth, dirty) = (s.doc.clone(), s.rev(), s.undo_depth(), s.dirty);
    proofing::add(&mut s, &issue).unwrap();
    assert!(
        std::fs::read_to_string(&path)
            .unwrap()
            .contains("qqqspelingzzz")
    );
    assert!(
        proofing::issues(&s)
            .iter()
            .all(|i| i.text != "qqqspelingzzz")
    );
    assert_eq!(s.doc, doc);
    assert_eq!(s.rev(), rev);
    assert_eq!(s.undo_depth(), depth);
    assert_eq!(s.dirty, dirty);
    std::fs::remove_dir_all(folder).unwrap();
}
#[test]
fn real_spanish_dictionary_and_language_scopes() {
    proofing::initialize();
    assert!(
        wordcraft_engine::proof::has_dictionary(Some("es-ES")),
        "Spanish dictionary must be included"
    );
    let mut s = Session::new(Document::from_text("El profesor prepara un examen."));
    proofing::language(&mut s, "es-ES", false, true).unwrap();
    assert!(!proofing::issues(&s).iter().any(|i| i.spelling));
    let mut s = Session::new(Document::from_text("El qqqpalabrazxq examen."));
    proofing::language(&mut s, "es-ES", false, true).unwrap();
    assert!(
        proofing::issues(&s)
            .iter()
            .any(|i| i.text == "qqqpalabrazxq" && i.spelling)
    );
    proofing::language(&mut s, "es-ES", true, true).unwrap();
    assert!(proofing::issues(&s).is_empty());
}
#[test]
fn mixed_languages_and_no_proof_survive_docx_and_odt() {
    proofing::initialize();
    let mut s = Session::new(Document::from_text("Hello mundo."));
    selection::select_range(&mut s, &Pos::body(0, 6), &Pos::body(0, 11)).unwrap();
    let before = s.doc.clone();
    let depth = s.undo_depth();
    proofing::language(&mut s, "es-ES", false, false).unwrap();
    assert_eq!(s.undo_depth(), depth + 1);
    assert_eq!(proofing::state(&mut s)["lang"], "es-ES");
    for ext in ["docx", "odt"] {
        let name = format!("languages.{ext}");
        let bytes = wordcraft_engine::io::save_bytes(&name, &s.doc).unwrap();
        let out = wordcraft_engine::io::open_bytes(&name, &bytes).unwrap();
        let p = out.para_at(&Pos::body(0, 6)).unwrap();
        let c = out
            .styles
            .resolve_char(p.props.style.as_deref(), p.props_of_char(6));
        assert_eq!(c.lang.as_deref(), Some("es-ES"), "{ext}");
    }
    s.run("edit.undo", &json!({})).unwrap();
    assert_eq!(s.doc, before);
    proofing::language(&mut s, "en-GB", true, true).unwrap();
    for ext in ["docx", "odt"] {
        let name = format!("unchecked.{ext}");
        let bytes = wordcraft_engine::io::save_bytes(&name, &s.doc).unwrap();
        let out = wordcraft_engine::io::open_bytes(&name, &bytes).unwrap();
        let p = out.para_at(&Pos::body(0, 0)).unwrap();
        let c = out
            .styles
            .resolve_char(p.props.style.as_deref(), p.props_of_char(0));
        assert!(c.no_proof, "{ext}");
        assert_eq!(c.lang.as_deref(), Some("en-GB"), "{ext}");
        assert_eq!(out.styles.default_chr.lang.as_deref(), Some("en-GB"));
    }
}
#[test]
fn protected_and_stale_text_are_not_changed() {
    let mut s = Session::new(Document::from_text("Stale qqqwordzz."));
    let issue = proofing::issues(&s)
        .into_iter()
        .find(|i| i.text == "qqqwordzz")
        .unwrap();
    s.run("text.insert", &json!({"text":"prefix "})).unwrap();
    let doc = s.doc.clone();
    assert!(proofing::replace(&mut s, &issue, "changed").is_err());
    assert_eq!(s.doc, doc);
    s.run("review.restrict", &json!({"mode":"readOnly"}))
        .unwrap();
    let doc = s.doc.clone();
    let depth = s.undo_depth();
    assert!(proofing::language(&mut s, "es-ES", false, true).is_err());
    assert_eq!(s.doc, doc);
    assert_eq!(s.undo_depth(), depth);
}

#[test]
fn whole_document_language_updates_typing_without_losing_other_pending_format() {
    let mut s = Session::new(Document::from_text("Hello"));
    s.pending = Some(wordcraft_doc::CharProps {
        lang: Some("es-ES".into()),
        bold: Some(true),
        ..Default::default()
    });
    proofing::language(&mut s, "en-GB", false, true).unwrap();
    assert_eq!(s.pending.as_ref().unwrap().lang.as_deref(), Some("en-GB"));
    assert_eq!(s.pending.as_ref().unwrap().bold, Some(true));
    assert_eq!(s.pending.as_ref().unwrap().no_proof, Some(false));
}

#[test]
fn retained_findings_remap_by_changed_span_and_revalidate_after_undo() {
    proofing::initialize();
    let mut s = Session::new(Document::from_text(
        "The qqqretainedzz and qqqretainedzz.\nOther qqqwordzzz.",
    ));
    proofing::language(&mut s, "en-US", false, true).unwrap();
    let old = s.doc.clone();
    let original = proofing::issues(&s);
    let first = original.iter().find(|i| i.text == "qqqretainedzz").unwrap();
    let second = original
        .iter()
        .filter(|i| i.text == "qqqretainedzz")
        .nth(1)
        .unwrap();
    proofing::replace(&mut s, first, "🙂 example").unwrap();
    assert!(proofing::remap_issue(&old, &s.doc, first).is_none());
    let remapped = proofing::remap_issue(&old, &s.doc, second).unwrap();
    assert!(proofing::paragraph_issues(&s, &remapped.start).contains(&remapped));
    assert!(remapped.start.off < second.start.off);
    proofing::replace(&mut s, &remapped, "word").unwrap();
    assert_eq!(
        s.doc.plain_text(StoryRef::Body),
        "The 🙂 example and word.\nOther qqqwordzzz."
    );
    s.run("edit.undo", &json!({})).unwrap();
    let before_undo = s.doc.clone();
    s.run("edit.undo", &json!({})).unwrap();
    let restored = proofing::remap_issue(&before_undo, &s.doc, &remapped).unwrap();
    assert_eq!(&restored, second);
    let unrelated = original.iter().find(|i| i.text == "qqqwordzzz").unwrap();
    assert_eq!(
        proofing::remap_issue(&old, &s.doc, unrelated).as_ref(),
        Some(unrelated)
    );
}

#[test]
fn british_english_takes_words_its_dictionary_leaves_out() {
    proofing::initialize();
    let text = "It was among the inquiries of an advisor who ate yogurt. The color is qqqzz.";
    for (lang, wrong) in [("en-GB", &["color", "qqqzz"][..]), ("en-US", &["qqqzz"])] {
        let mut s = Session::new(Document::from_text(text));
        proofing::language(&mut s, lang, false, true).unwrap();
        let found: Vec<_> = proofing::issues(&s).into_iter().map(|i| i.text).collect();
        assert_eq!(found, wrong, "{lang}");
    }
}

/// Each country that Leaf has a dictionary for is checked with its own.
#[test]
fn bundled_spanish_dictionaries_check_their_own_country() {
    proofing::initialize();
    let misspelled = |tag: &str| {
        let mut s = Session::new(Document::from_text(
            "Vos tenés razón, decime qué querés y si podés venir. Una pruevva.",
        ));
        proofing::language(&mut s, tag, false, true).unwrap();
        proofing::issues(&s)
            .into_iter()
            .filter(|i| i.spelling)
            .map(|i| i.text)
            .collect::<Vec<_>>()
    };
    assert_eq!(misspelled("es-AR"), ["pruevva"]);
    for tag in ["es-ES", "es-MX"] {
        let found = misspelled(tag);
        assert!(found.iter().any(|w| w == "tenés"), "{tag}: {found:?}");
        assert!(found.iter().any(|w| w == "pruevva"), "{tag}: {found:?}");
    }
    for (tag, name) in [
        ("es-AR", "es_AR.dic"),
        ("es-ES", "es_ES.dic"),
        ("es-MX", "es_MX.dic"),
        ("es-CL", "es_MX.dic"),
    ] {
        let path = wordcraft_engine::proof::installed_dictionaries()
            .into_iter()
            .find(|(l, _)| *l == wordcraft_engine::proof::lang::ProofLang::from_tag(Some(tag)))
            .and_then(|(_, p)| p);
        assert!(path.is_some_and(|p| p.ends_with(name)), "{tag}");
    }
}

/// Corrections kept from a word seen before are the ones it would be given, whatever its
/// language, and those of other rules are not used.
#[test]
fn kept_corrections_are_those_of_each_word() {
    proofing::initialize();
    let mut s = Session::new(Document::from_text(
        "A speling eror and a  gap.\nAnother speling eror.\nUn eror con acento.",
    ));
    proofing::language(&mut s, "en-US", false, true).unwrap();
    s.sel = wordcraft_engine::Selection::caret(Pos::body(2, 0));
    s.run("select.paragraph", &json!({})).unwrap();
    proofing::language(&mut s, "es-ES", false, false).unwrap();
    let mut known = proofing::Corrections::default();
    for _ in 0..2 {
        let found = proofing::issues_with_corrections(&s, &mut known, || false).unwrap();
        let issues: Vec<_> = found.iter().map(|(issue, _)| issue.clone()).collect();
        assert_eq!(issues, proofing::issues(&s));
        assert!(issues.iter().filter(|i| i.text == "speling").count() == 2);
        assert!(issues.iter().any(|i| !i.spelling));
        for (issue, corrections) in found {
            assert_eq!(
                corrections,
                proofing::suggestions(&mut s, &issue),
                "{issue:?}"
            );
        }
    }
    assert!(proofing::issues_with_corrections(&s, &mut known, || true).is_none());
}
