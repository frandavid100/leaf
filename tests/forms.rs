//! Forms made in Word: their fields can be filled in, and nothing else, while they are protected.
use std::io::{Read, Write};
use std::path::PathBuf;
use wordcraft_doc::{Pos, StoryRef};
use wordcraft_engine::Session;
use wordcraft_gnome::{
    editing::{self, Edit},
    formatting::{self, Format},
    forms::{self, Field, Kind, Restriction},
    open_document, saving, selection,
};

const W: &str = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";
const W14: &str = "http://schemas.microsoft.com/office/word/2010/wordml";
const FORM: &str = r#"<w:documentProtection w:edit="forms" w:enforcement="1"/>"#;

fn field(instruction: &str, data: &str, result: &str) -> String {
    let result = if result.is_empty() {
        String::new()
    } else {
        format!(r#"<w:r><w:t xml:space="preserve">{result}</w:t></w:r>"#)
    };
    format!(
        r#"<w:r><w:fldChar w:fldCharType="begin"><w:ffData><w:name w:val="{instruction}1"/><w:enabled/><w:calcOnExit w:val="0"/>{data}</w:ffData></w:fldChar></w:r><w:r><w:instrText xml:space="preserve"> {instruction} </w:instrText></w:r><w:r><w:fldChar w:fldCharType="separate"/></w:r>{result}<w:r><w:fldChar w:fldCharType="end"/></w:r>"#
    )
}

fn control(properties: &str, content: &str) -> String {
    format!(
        r#"<w:sdt><w:sdtPr>{properties}</w:sdtPr><w:sdtContent><w:r><w:t>{content}</w:t></w:r></w:sdtContent></w:sdt>"#
    )
}

/// An older form's three fields, then the same as content controls and a date.
fn body() -> String {
    let blank = "\u{2002}".repeat(5);
    let paragraphs = [
        format!(
            "<w:r><w:t>Name: </w:t></w:r>{}",
            field(
                "FORMTEXT",
                r#"<w:textInput><w:maxLength w:val="8"/></w:textInput>"#,
                &blank
            )
        ),
        format!(
            "<w:r><w:t>Agree: </w:t></w:r>{}",
            field(
                "FORMCHECKBOX",
                r#"<w:checkBox><w:sizeAuto/><w:default w:val="0"/></w:checkBox>"#,
                ""
            )
        ),
        format!(
            "<w:r><w:t>City: </w:t></w:r>{}",
            field(
                "FORMDROPDOWN",
                r#"<w:ddList><w:listEntry w:val="Vigo"/><w:listEntry w:val="Lugo"/></w:ddList>"#,
                ""
            )
        ),
        control(
            r#"<w:alias w:val="Member"/><w14:checkbox><w14:checked w14:val="0"/><w14:checkedState w14:val="2612" w14:font="MS Gothic"/><w14:uncheckedState w14:val="2610" w14:font="MS Gothic"/></w14:checkbox>"#,
            "☐",
        ),
        control(
            r#"<w:alias w:val="Size"/><w:dropDownList><w:listItem w:displayText="Small" w:value="S"/><w:listItem w:displayText="Large" w:value="L"/></w:dropDownList>"#,
            "Small",
        ),
        control(
            r#"<w:alias w:val="Day"/><w:date w:fullDate="2026-12-01T00:00:00Z"><w:dateFormat w:val="dd/MM/yyyy"/><w:lid w:val="es-ES"/></w:date>"#,
            "01/12/2026",
        ),
        control(r#"<w:alias w:val="Notes"/><w:text/>"#, "None"),
        control(
            r#"<w:alias w:val="Fixed"/><w:lock w:val="sdtContentLocked"/><w:text/>"#,
            "Locked",
        ),
    ];
    paragraphs.map(|p| format!("<w:p>{p}</w:p>")).concat()
}

fn docx(name: &str, body: &str, settings: &str) -> PathBuf {
    let path = std::env::temp_dir().join(format!("leaf-forms-{}-{name}.docx", std::process::id()));
    let mut zip = zip::ZipWriter::new(std::fs::File::create(&path).unwrap());
    let relationships = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
    let kind = "application/vnd.openxmlformats-officedocument.wordprocessingml";
    for (name, text) in [
        (
            "[Content_Types].xml",
            format!(
                r#"<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Override PartName="/word/document.xml" ContentType="{kind}.document.main+xml"/><Override PartName="/word/settings.xml" ContentType="{kind}.settings+xml"/></Types>"#
            ),
        ),
        (
            "_rels/.rels",
            format!(
                r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="{relationships}/officeDocument" Target="word/document.xml"/></Relationships>"#
            ),
        ),
        (
            "word/_rels/document.xml.rels",
            format!(
                r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="{relationships}/settings" Target="settings.xml"/></Relationships>"#
            ),
        ),
        (
            "word/document.xml",
            format!(
                r#"<w:document xmlns:w="{W}" xmlns:w14="{W14}"><w:body>{body}<w:sectPr/></w:body></w:document>"#
            ),
        ),
        (
            "word/settings.xml",
            format!(r#"<w:settings xmlns:w="{W}">{settings}</w:settings>"#),
        ),
    ] {
        zip.start_file(name, zip::write::SimpleFileOptions::default())
            .unwrap();
        zip.write_all(text.as_bytes()).unwrap();
    }
    zip.finish().unwrap();
    path
}

fn open(name: &str, body: &str, settings: &str) -> Session {
    let path = docx(name, body, settings);
    let session = open_document(&path).unwrap();
    std::fs::remove_file(path).unwrap();
    session
}

fn named(session: &Session, name: &str) -> Field {
    let found = forms::fields(&session.doc);
    found
        .iter()
        .find(|f| f.name == name)
        .unwrap_or_else(|| panic!("no {name} in {found:?}"))
        .clone()
}

fn fill(s: &mut Session) {
    let f = named(s, "FORMTEXT1");
    forms::write(s, &f, "Ana María Gil").unwrap();
    let f = named(s, "FORMCHECKBOX1");
    forms::toggle(s, &f).unwrap();
    let f = named(s, "FORMDROPDOWN1");
    forms::choose(s, &f, 1).unwrap();
    let f = named(s, "Member");
    forms::toggle(s, &f).unwrap();
    let f = named(s, "Size");
    forms::choose(s, &f, 1).unwrap();
    let f = named(s, "Day");
    forms::set_date(s, &f, (2027, 2, 5)).unwrap();
    let f = named(s, "Notes");
    forms::select(s, &f).unwrap();
    editing::apply(s, Edit::Insert("Vegan".into())).unwrap();
}

fn assert_filled(s: &Session) {
    let kinds: Vec<_> = forms::fields(&s.doc).into_iter().map(|f| f.kind).collect();
    let list = |items: [&str; 2]| Kind::List {
        items: items.map(str::to_owned).to_vec(),
        chosen: Some(1),
    };
    assert_eq!(
        kinds,
        [
            Kind::Entry {
                value: "Ana Marí".into(),
                max: Some(8)
            },
            Kind::CheckBox { checked: true },
            list(["Vigo", "Lugo"]),
            Kind::CheckBox { checked: true },
            list(["Small", "Large"]),
            Kind::Date {
                value: Some((2027, 2, 5))
            },
            Kind::Text,
        ]
    );
    let shown: Vec<_> = s.doc.body.iter().filter_map(|b| b.as_para()).collect();
    assert!(shown[5].text.contains("05/02/2027"));
    assert!(shown[6].text.contains("Vegan"));
}

#[test]
fn every_field_is_filled_in_and_saved_with_the_form_still_protected() {
    let mut s = open("fill", &body(), FORM);
    assert_eq!(forms::restriction(&s), Some(Restriction::Form));
    fill(&mut s);
    assert_filled(&s);
    let path = std::env::temp_dir().join(format!("leaf-forms-{}-saved.docx", std::process::id()));
    saving::save(&mut s, &path).unwrap();
    let mut xml = String::new();
    zip::ZipArchive::new(std::fs::File::open(&path).unwrap())
        .unwrap()
        .by_name("word/settings.xml")
        .unwrap()
        .read_to_string(&mut xml)
        .unwrap();
    assert!(xml.contains("documentProtection") && xml.contains("forms"));
    let back = open_document(&path).unwrap();
    std::fs::remove_file(path).unwrap();
    assert_filled(&back);
    assert_eq!(forms::restriction(&back), Some(Restriction::Form));
}

#[test]
fn only_the_fields_change_while_the_form_is_protected() {
    let mut s = open("locked", &body(), FORM);
    selection::set_caret(&mut s, &Pos::body(0, 2), false).unwrap();
    let before = s.doc.clone();
    assert!(editing::apply(&mut s, Edit::Insert("x".into())).is_err());
    assert_eq!(s.doc, before);
    assert!(forms::refusal(&s.doc).is_some());
    let filled = named(&s, "Size");
    forms::choose(&mut s, &filled, 1).unwrap();
    editing::apply(&mut s, Edit::Undo).unwrap();
    assert_eq!(named(&s, "Size").kind, filled.kind);
}

#[test]
fn tab_goes_round_the_fields_that_can_be_filled_in() {
    let s = open("tab", &body(), FORM);
    let found = forms::fields(&s.doc);
    assert_eq!(found.len(), 7, "a locked field isn't one of them");
    let mut at = Pos::body(0, 0);
    let mut names = Vec::new();
    for _ in 0..8 {
        let next = forms::next(&found, &at, false).unwrap();
        names.push(next.name.clone());
        at = next.from.clone();
    }
    assert_eq!(names[0], names[7]);
    assert_eq!(names[1], "FORMCHECKBOX1");
    let back = forms::next(&found, &found[1].from, true).unwrap();
    assert_eq!(back.name, names[0]);
    assert_eq!(
        forms::next(&found, &found[0].from, true).unwrap().name,
        "Notes"
    );
    assert_eq!(forms::at(&found, &found[4].to), Some(&found[4]));
    assert_eq!(forms::at(&found, &Pos::body(0, 1)), None);
    assert!(forms::tab_moves(&s));
    assert_eq!(s.sel.focus.story, StoryRef::Body);
}

#[test]
fn the_restriction_is_explained_and_lifted() {
    let text = "<w:p><w:r><w:t>Text</w:t></w:r></w:p>";
    let part = r#"<w:p><w:permStart w:id="1" w:edGrp="everyone"/><w:r><w:t>Open</w:t></w:r><w:permEnd w:id="1"/></w:p>"#;
    let with = |mode: &str| format!(r#"<w:documentProtection w:edit="{mode}" w:enforcement="1"/>"#);
    for (name, body, mode, expected) in [
        ("read", text, "readOnly", Restriction::ReadOnly),
        ("part", part, "readOnly", Restriction::Parts),
        ("form", text, "forms", Restriction::ReadOnly),
        ("comments", text, "comments", Restriction::Comments),
        ("tracked", text, "trackedChanges", Restriction::Tracked),
    ] {
        let mut s = open(name, body, &with(mode));
        assert_eq!(forms::restriction(&s), Some(expected), "{name}");
        assert_eq!(forms::locked(&s.doc), mode != "trackedChanges");
        assert!(!forms::needs_password(&s.doc));
        forms::allow_editing(&mut s, "").unwrap();
        assert_eq!(forms::restriction(&s), None);
        selection::set_caret(&mut s, &Pos::body(0, 0), false).unwrap();
        editing::apply(&mut s, Edit::Insert("x".into())).unwrap();
    }
    assert_eq!(forms::restriction(&open("free", text, "")), None);
}

#[test]
fn a_password_guards_the_restriction() {
    let mut s = open("password", &body(), "");
    s.run(
        "review.restrict",
        &serde_json::json!({"mode": "forms", "password": "secreto"}),
    )
    .unwrap();
    assert!(forms::needs_password(&s.doc));
    assert!(forms::allow_editing(&mut s, "").is_err());
    assert!(forms::allow_editing(&mut s, "otra").is_err());
    assert_eq!(forms::restriction(&s), Some(Restriction::Form));
    fill(&mut s);
    forms::allow_editing(&mut s, "secreto").unwrap();
    assert_eq!(forms::restriction(&s), None);
}

#[test]
fn a_section_left_out_of_the_protection_is_edited_freely() {
    let text = r#"<w:p><w:r><w:t>Locked</w:t></w:r></w:p>"#;
    let open_section = r#"<w:p><w:pPr><w:sectPr><w:formProt w:val="0"/></w:sectPr></w:pPr><w:r><w:t>Open</w:t></w:r></w:p>"#;
    let mut s = open("section", &format!("{open_section}{text}{}", body()), FORM);
    assert_eq!(forms::restriction(&s), Some(Restriction::Parts));
    selection::set_caret(&mut s, &Pos::body(0, 0), false).unwrap();
    assert!(!forms::tab_moves(&s) && !forms::tools_locked(&s));
    editing::apply(&mut s, Edit::Insert("Now ".into())).unwrap();
    formatting::apply(&mut s, Format::Bold).unwrap();
    selection::set_caret(&mut s, &Pos::body(1, 0), false).unwrap();
    assert!(forms::tab_moves(&s) && forms::tools_locked(&s));
    assert!(editing::apply(&mut s, Edit::Insert("x".into())).is_err());
    assert_eq!(forms::fields(&s.doc).len(), 7);
}

#[test]
fn a_read_only_document_offers_no_fields() {
    let read_only = r#"<w:documentProtection w:edit="readOnly" w:enforcement="1"/>"#;
    assert!(forms::fields(&open("fields", &body(), read_only).doc).is_empty());
}
