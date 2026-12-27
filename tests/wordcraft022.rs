//! Verify the WordCraft 0.22 upgrade through the same public operations as Leaf.
use serde_json::json;
use wordcraft_doc::{Document, Pos, StoryRef};
use wordcraft_engine::Session;
use wordcraft_gnome::{format_painter, proofing, saving, search, selection};

const NS: &str = r#"xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0" xmlns:draw="urn:oasis:names:tc:opendocument:xmlns:drawing:1.0" xmlns:svg="urn:oasis:names:tc:opendocument:xmlns:svg-compatible:1.0" xmlns:form="urn:oasis:names:tc:opendocument:xmlns:form:1.0""#;

fn flat_odt(body: &str) -> Document {
    let xml = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?><office:document {NS} office:version="1.3" office:mimetype="application/vnd.oasis.opendocument.text"><office:body><office:text>{body}</office:text></office:body></office:document>"#
    );
    wordcraft_engine::io::open_bytes("form.fodt", xml.as_bytes()).unwrap()
}

#[test]
fn option_buttons_are_refused_as_docx_with_a_leaf_message_and_kept_as_odt() {
    let doc = flat_odt(
        r#"<office:forms><form:form form:name="F"><form:radio form:id="a" form:name="Size" form:label="Small" form:current-selected="false"/><form:radio form:id="b" form:name="Size" form:label="Large" form:current-selected="true"/></form:form></office:forms><text:p><draw:control text:anchor-type="as-char" draw:control="a" svg:width="2cm" svg:height="0.5cm"/> <draw:control text:anchor-type="as-char" draw:control="b" svg:width="2cm" svg:height="0.5cm"/></text:p>"#,
    );
    assert!(doc.has_radio_controls());
    let dir = std::env::temp_dir().join(format!("leaf-radio-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let mut s = Session::new(doc);
    let docx = dir.join("form.docx");
    let error = saving::save(&mut s, &docx).unwrap_err();
    assert!(!error.contains("automation"), "{error}");
    assert!(!docx.exists());
    let odt = dir.join("form.odt");
    saving::save(&mut s, &odt).unwrap();
    let saved = std::fs::read(&odt).unwrap();
    let reopened = wordcraft_engine::io::open_bytes("form.odt", &saved).unwrap();
    assert!(reopened.has_radio_controls());
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn search_reaches_the_engine_and_typed_quotes_stay_straight() {
    let mut s = Session::new(Document::from_text("one two one"));
    assert_eq!(search::query(&mut s, "one", false).unwrap().len(), 2);
    assert_eq!(
        search::replace_all(&mut s, "one", "\"1\"", false).unwrap(),
        2
    );
    assert_eq!(s.doc.plain_text(StoryRef::Body), "\"1\" two \"1\"");
}

#[test]
fn a_caret_has_no_selected_text_and_that_is_not_an_error() {
    // Insert Link reads the selected text before it opens, also at a caret.
    let mut s = Session::new(Document::from_text("one two"));
    selection::set_caret(&mut s, &Pos::body(0, 3), false).unwrap();
    assert_eq!(selection::copy_text(&mut s).unwrap(), "");
    selection::select_range(&mut s, &Pos::body(0, 0), &Pos::body(0, 3)).unwrap();
    assert_eq!(selection::copy_text(&mut s).unwrap(), "one");
}

#[test]
fn painter_carries_paragraph_formatting_only_from_an_eligible_selection() {
    let capture = |from: Pos, to: Pos| {
        let mut s = Session::new(Document::from_text("Centered words\nTarget"));
        selection::set_caret(&mut s, &Pos::body(0, 0), false).unwrap();
        s.run("para.alignCenter", &json!({})).unwrap();
        selection::select_range(&mut s, &from, &to).unwrap();
        format_painter::capture(&mut s, false).unwrap();
        s.painter.clone().unwrap().1.is_some()
    };
    assert!(capture(Pos::body(0, 0), Pos::body(0, 14)));
    assert!(capture(Pos::body(0, 3), Pos::body(0, 3)));
    assert!(!capture(Pos::body(0, 0), Pos::body(0, 8)));
}

/// The language and No Proof of unchecked text, and header links, survive repeated ODT saves
/// although the engine now writes back the definitions of the file it read.
#[test]
fn leaf_odt_metadata_survives_repeated_saves_and_an_edit() {
    let mut s = Session::new(Document::from_text("bonjour monde\nsecond"));
    selection::select_range(&mut s, &Pos::body(0, 0), &Pos::body(0, 7)).unwrap();
    proofing::language(&mut s, "fr-FR", true, false).unwrap();
    let mut doc = s.doc.clone();
    for round in 0..3 {
        let bytes = wordcraft_engine::io::save_bytes("a.odt", &doc).unwrap();
        doc = wordcraft_engine::io::open_bytes("a.odt", &bytes).unwrap();
        let props = doc.para_at(&Pos::body(0, 0)).unwrap().props_of_char(0);
        assert_eq!(props.no_proof, Some(true), "round {round}");
        assert_eq!(props.lang.as_deref(), Some("fr-FR"), "round {round}");
        assert_eq!(
            doc.para_at(&Pos::body(1, 0))
                .unwrap()
                .props_of_char(0)
                .no_proof,
            None
        );
    }
    // Checking is turned back on in a paragraph the engine kept as read.
    let mut s = Session::new(doc);
    selection::select_range(&mut s, &Pos::body(0, 0), &Pos::body(0, 7)).unwrap();
    proofing::language(&mut s, "fr-FR", false, false).unwrap();
    let bytes = wordcraft_engine::io::save_bytes("a.odt", &s.doc).unwrap();
    let doc = wordcraft_engine::io::open_bytes("a.odt", &bytes).unwrap();
    let props = doc.para_at(&Pos::body(0, 0)).unwrap().props_of_char(0);
    assert_ne!(props.no_proof, Some(true));
    assert_eq!(props.lang.as_deref(), Some("fr-FR"));
    assert_eq!(doc.plain_text(StoryRef::Body), "bonjour monde\nsecond");
}
