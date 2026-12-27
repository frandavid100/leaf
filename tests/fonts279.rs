//! Acceptance of the missing-font notice (issue 279) without a window.
use serde_json::json;
use wordcraft_doc::{Document, Pos};
use wordcraft_engine::Session;
use wordcraft_gnome::{document_fonts, font_install as fonts, saving, selection};

/// One paragraph per (font, bold, italic).
fn document(rows: &[(&str, bool, bool)]) -> Session {
    let text = vec!["Sample text"; rows.len()].join("\n");
    let mut s = Session::new(Document::from_text(&text));
    for (i, (font, bold, italic)) in rows.iter().enumerate() {
        selection::select_range(&mut s, &Pos::body(i, 0), &Pos::body(i, 11)).unwrap();
        s.run("format.font", &json!({"name":font})).unwrap();
        s.run(
            "format.set",
            &json!({"props":{"bold":bold,"italic":italic}}),
        )
        .unwrap();
    }
    s
}
fn report(s: &mut Session) -> Vec<(String, Vec<&'static str>)> {
    fonts::missing(s)
        .into_iter()
        .map(|f| (f.font, f.faces))
        .collect()
}

#[test]
fn available_fonts_are_not_announced() {
    for font in ["Inter", "Inter SemiBold", "Inter Medium"] {
        assert_eq!(report(&mut document(&[(font, false, false)])), [], "{font}");
    }
    for (bold, italic) in [(true, false), (false, true), (true, true)] {
        assert_eq!(report(&mut document(&[("Inter", bold, italic)])), []);
    }
}

/// Only the Bold of a family is there: its Regular and Italic really are missing.
#[test]
fn a_family_without_its_regular_face_is_announced() {
    let bold = wordcraft_fonts::FontDb::global().face("Inter", "Bold");
    let utf16 = |s: &str| {
        s.encode_utf16()
            .flat_map(u16::to_be_bytes)
            .collect::<Vec<_>>()
    };
    let mut bytes = bold.data().to_vec();
    let from = utf16("Inter");
    for i in 0..bytes.len() - from.len() {
        if bytes[i..].starts_with(&from) {
            bytes[i..i + from.len()].copy_from_slice(&utf16("Lfccc"));
        }
    }
    let db = wordcraft_fonts::FontDb::global();
    assert_eq!(db.add_document_fonts(vec![(bytes, "Lfccc".into())]), 1);
    assert_eq!(report(&mut document(&[("Lfccc", true, false)])), []);
    for (bold, italic, style) in [
        (false, false, "Regular"),
        (false, true, "Italic"),
        (true, true, "Bold Italic"),
    ] {
        assert_eq!(
            report(&mut document(&[("Lfccc", bold, italic)])),
            [("Lfccc".to_owned(), vec![style])]
        );
    }
}

#[test]
fn a_new_document_saved_and_reopened_is_not_announced() {
    let dir = std::env::temp_dir().join(format!("leaf279-new-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    for name in ["new.docx", "new.odt"] {
        let mut s = wordcraft_gnome::proofing_defaults::new_document();
        s.run("text.insert", &json!({"text":"New text"})).unwrap();
        let path = dir.join(name);
        saving::save(&mut s, &path).unwrap();
        let bytes = std::fs::read(&path).unwrap();
        let mut s = Session::new(wordcraft_engine::io::open_bytes(name, &bytes).unwrap());
        assert_eq!(report(&mut s), [], "{name}");
    }
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn several_missing_families_keep_their_names_after_docx_and_odt_reopening() {
    let dir = std::env::temp_dir().join(format!("leaf279-many-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let names = ["Aptos", "Leaf279 Proprietary", "Leaf279 Second"];
    for file in ["many.docx", "many.odt"] {
        let mut s = document(&[
            (names[0], false, false),
            (names[1], true, false),
            (names[2], false, true),
        ]);
        let path = dir.join(file);
        saving::save(&mut s, &path).unwrap();
        for _ in 0..2 {
            let bytes = std::fs::read(&path).unwrap();
            let mut s = Session::new(wordcraft_engine::io::open_bytes(file, &bytes).unwrap());
            let missing = fonts::missing(&mut s);
            assert_eq!(
                missing.iter().map(|f| f.font.as_str()).collect::<Vec<_>>(),
                names,
                "{file}"
            );
            assert!(missing.iter().all(|f| !f.shown_as.is_empty()));
            assert_eq!(missing[0].shown_as, ["Inter"]);
            let used = document_fonts::inventory(&s);
            assert!(
                names
                    .iter()
                    .all(|n| used.iter().any(|f| f.name == *n && !f.uses.is_empty()))
            );
            saving::save(&mut s, &path).unwrap();
        }
    }
    std::fs::remove_dir_all(dir).unwrap();
}
