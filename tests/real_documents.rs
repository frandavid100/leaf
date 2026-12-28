//! What saving did to documents written in Word, found by opening 5,000 public ones.
use serde_json::json;
use std::io::Write;
use std::path::PathBuf;
use wordcraft_doc::{Document, Pos, StoryRef, para::InlineObject};
use wordcraft_engine::Session;
use wordcraft_gnome::{open_document, references, saving, selection};

const W: &str = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";

fn file(name: &str) -> PathBuf {
    std::env::temp_dir().join(format!("leaf-real-{}-{name}", std::process::id()))
}

/// A DOCX with this body, styles and settings.
fn docx(name: &str, body: &str, styles: &str, settings: &str) -> PathBuf {
    let path = file(name);
    let mut zip = zip::ZipWriter::new(std::fs::File::create(&path).unwrap());
    let relationships = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
    let kind = "application/vnd.openxmlformats-officedocument.wordprocessingml";
    let parts = [
        (
            "[Content_Types].xml",
            format!(
                r#"<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Override PartName="/word/document.xml" ContentType="{kind}.document.main+xml"/><Override PartName="/word/styles.xml" ContentType="{kind}.styles+xml"/><Override PartName="/word/settings.xml" ContentType="{kind}.settings+xml"/><Override PartName="/word/header1.xml" ContentType="{kind}.header+xml"/></Types>"#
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
                r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="{relationships}/styles" Target="styles.xml"/><Relationship Id="rId2" Type="{relationships}/settings" Target="settings.xml"/><Relationship Id="rId3" Type="{relationships}/header" Target="header1.xml"/></Relationships>"#
            ),
        ),
        (
            "word/document.xml",
            format!(
                r#"<w:document xmlns:w="{W}" xmlns:r="{relationships}"><w:body>{body}<w:sectPr><w:pgSz w:w="11906" w:h="16838"/><w:pgMar w:top="1440" w:right="1440" w:bottom="1440" w:left="1440" w:header="708" w:footer="708" w:gutter="0"/></w:sectPr></w:body></w:document>"#
            ),
        ),
        (
            "word/styles.xml",
            format!(
                r#"<w:styles xmlns:w="{W}"><w:style w:type="paragraph" w:default="1" w:styleId="Normal"><w:name w:val="Normal"/></w:style><w:style w:type="paragraph" w:styleId="Heading1"><w:name w:val="heading 1"/><w:basedOn w:val="Normal"/><w:next w:val="Normal"/><w:pPr><w:outlineLvl w:val="0"/></w:pPr></w:style><w:style w:type="paragraph" w:styleId="TOC1"><w:name w:val="toc 1"/><w:basedOn w:val="Normal"/><w:next w:val="Normal"/></w:style>{styles}</w:styles>"#
            ),
        ),
        (
            "word/settings.xml",
            format!(r#"<w:settings xmlns:w="{W}">{settings}</w:settings>"#),
        ),
        (
            "word/header1.xml",
            format!(
                r#"<w:hdr xmlns:w="{W}"><w:p><w:r><w:t>Cover header</w:t></w:r></w:p></w:hdr>"#
            ),
        ),
    ];
    for (name, content) in parts {
        zip.start_file(name, zip::write::SimpleFileOptions::default())
            .unwrap();
        zip.write_all(content.as_bytes()).unwrap();
    }
    zip.finish().unwrap();
    path
}

/// An index whose author shortened an entry, ending in the paragraph that ends the cover's
/// section, and the heading it points at three pages further on.
fn with_index(name: &str) -> PathBuf {
    let run = |text: &str| format!("<w:r><w:t>{text}</w:t></w:r>");
    let mark = |kind: &str| format!(r#"<w:r><w:fldChar w:fldCharType="{kind}"/></w:r>"#);
    let code = |text: &str| {
        format!(r#"<w:r><w:instrText xml:space="preserve"> {text} </w:instrText></w:r>"#)
    };
    let (begin, separate, end) = (mark("begin"), mark("separate"), mark("end"));
    let body = [
        format!(
            r#"<w:p><w:pPr><w:pStyle w:val="TOCHeading"/></w:pPr>{}</w:p>"#,
            run("Contents")
        ),
        format!(
            r#"<w:p><w:pPr><w:pStyle w:val="TOC1"/></w:pPr>{begin}{}{separate}<w:hyperlink w:anchor="_Toc1">{}<w:r><w:tab/></w:r>{begin}{}{separate}{}{end}</w:hyperlink></w:p>"#,
            code(r#"TOC \o "1-1" \h"#),
            run("Short title"),
            code(r"PAGEREF _Toc1 \h"),
            run("9")
        ),
        format!(
            r#"<w:p><w:pPr><w:pStyle w:val="TOC1"/><w:sectPr><w:headerReference w:type="default" r:id="rId3"/><w:pgSz w:w="11906" w:h="16838"/><w:pgMar w:top="1440" w:right="1440" w:bottom="1440" w:left="1440" w:header="708" w:footer="708" w:gutter="0"/></w:sectPr></w:pPr>{end}</w:p>"#
        ),
        format!("<w:p>{}</w:p>", run("Before")),
        format!(
            r#"<w:p><w:pPr><w:pStyle w:val="Heading1"/><w:pageBreakBefore/></w:pPr><w:bookmarkStart w:id="1" w:name="_Toc1"/>{}<w:bookmarkEnd w:id="1"/></w:p>"#,
            run("The complete title of the chapter")
        ),
    ]
    .concat();
    let heading = r#"<w:style w:type="paragraph" w:styleId="TOCHeading"><w:name w:val="TOC Heading"/><w:basedOn w:val="Normal"/></w:style>"#;
    docx(name, &body, heading, "")
}

fn text(s: &Session) -> String {
    s.doc.plain_text(StoryRef::Body)
}

fn page_numbers(s: &Session) -> Vec<String> {
    let paths = s.doc.para_paths(StoryRef::Body);
    paths
        .iter()
        .flat_map(|path| s.doc.para(StoryRef::Body, path).unwrap().objects.clone())
        .filter_map(|o| match o {
            InlineObject::Field { instr, result, .. } if instr.contains("PAGEREF") => Some(result),
            _ => None,
        })
        .collect()
}

#[test]
fn saving_leaves_the_entries_of_an_index_written_elsewhere() {
    let path = with_index("index.docx");
    let mut s = open_document(&path).unwrap();
    assert_eq!(s.doc.sections().len(), 2);
    saving::save(&mut s, &path).unwrap();
    let saved = open_document(&path).unwrap();
    for s in [&s, &saved] {
        assert!(text(s).contains("Short title"), "{}", text(s));
        assert_eq!(text(s).matches("The complete title").count(), 1);
        assert_eq!(s.doc.sections().len(), 2);
        assert!(s.doc.sections()[0].1.headers.default.is_some());
        // The page number is still brought up to date.
        assert_eq!(page_numbers(s), ["3"]);
    }
    std::fs::remove_file(path).unwrap();
}

#[test]
fn updating_an_index_keeps_the_section_it_ends() {
    let path = with_index("update.docx");
    let mut s = open_document(&path).unwrap();
    references::update(&mut s).unwrap();
    assert!(!text(&s).contains("Short title"));
    assert_eq!(text(&s).matches("The complete title").count(), 2);
    assert_eq!(s.doc.sections().len(), 2);
    assert!(s.doc.sections()[0].1.headers.default.is_some());
    std::fs::remove_file(path).unwrap();
}

#[test]
fn a_protected_document_with_fields_can_be_saved() {
    let body = r#"<w:p><w:r><w:fldChar w:fldCharType="begin"/></w:r><w:r><w:instrText> NUMPAGES </w:instrText></w:r><w:r><w:fldChar w:fldCharType="separate"/></w:r><w:r><w:t>7</w:t></w:r><w:r><w:fldChar w:fldCharType="end"/></w:r></w:p><w:p><w:r><w:t>Text</w:t></w:r></w:p>"#;
    for edit in ["readOnly", "forms", "comments", "trackedChanges"] {
        let protection = format!(r#"<w:documentProtection w:edit="{edit}" w:enforcement="1"/>"#);
        let path = docx(&format!("{edit}.docx"), body, "", &protection);
        let mut s = open_document(&path).unwrap();
        assert!(s.doc.settings.protection.is_some(), "{edit}");
        let copy = file(&format!("{edit}-copy.docx"));
        saving::save(&mut s, &copy).unwrap_or_else(|e| panic!("{edit}: {e}"));
        let saved = open_document(&copy).unwrap();
        assert_eq!(saved.doc.settings.protection, s.doc.settings.protection);
        assert!(text(&saved).contains("Text"));
        std::fs::remove_file(path).unwrap();
        std::fs::remove_file(copy).unwrap();
    }
}

#[test]
fn no_list_with_words_level_twelve_takes_the_paragraph_out_of_its_styles_list() {
    let styles = r#"<w:style w:type="paragraph" w:styleId="Numbered"><w:name w:val="Numbered"/><w:basedOn w:val="Normal"/><w:pPr><w:numPr><w:numId w:val="3"/></w:numPr></w:pPr></w:style>"#;
    let body = r#"<w:p><w:pPr><w:pStyle w:val="Numbered"/><w:numPr><w:ilvl w:val="12"/><w:numId w:val="0"/></w:numPr></w:pPr><w:r><w:t>Plain</w:t></w:r></w:p>"#;
    let path = docx("level.docx", body, styles, "");
    for _ in 0..2 {
        let mut s = open_document(&path).unwrap();
        let p = s.doc.para_at(&Pos::body(0, 0)).unwrap();
        assert_eq!(p.props.numbering.map(|n| n.num), Some(0));
        saving::save(&mut s, &path).unwrap();
    }
    std::fs::remove_file(path).unwrap();
}

#[test]
fn odt_keeps_the_style_of_the_following_paragraph() {
    let mut s = Session::new(Document::from_text("Note\nHeading\nPlain"));
    let mut create = |name: &str| {
        s.run("styles.create", &json!({"name": name})).unwrap();
        let styles = &s.doc.styles.styles;
        styles.iter().find(|st| st.name == name).unwrap().id.clone()
    };
    // The last one is only named as what follows a heading: no paragraph uses it.
    let (note, answer, intro) = (create("Note"), create("Answer"), create("Intro"));
    let mut next = |style: &str, next: &str| {
        s.run("styles.modify", &json!({"style": style, "next": next}))
            .unwrap();
    };
    next(&note, &answer);
    next(&answer, "Heading2");
    next("Heading1", &intro);
    next("Heading2", "Heading2");
    for (paragraph, style) in [(0, note.as_str()), (1, "Heading1"), (2, "Normal")] {
        selection::set_caret(&mut s, &Pos::body(paragraph, 0), false).unwrap();
        s.run("para.style", &json!({"style": style})).unwrap();
    }
    let path = file("next.odt");
    // Twice: the second save starts from what the first one wrote.
    for _ in 0..2 {
        assert!(!saving::requires_docx(&s));
        saving::save(&mut s, &path).unwrap();
        s = open_document(&path).unwrap();
        let style = |name: &str| {
            let mut styles = s.doc.styles.styles.iter();
            styles.find(|st| st.name == name || st.id == name).cloned()
        };
        let follows = |name: &str| {
            let st = style(name).unwrap_or_else(|| panic!("{name}"));
            let next = st.next.clone().unwrap_or(st.id);
            style(&next).unwrap().name
        };
        assert_eq!(follows("Note"), "Answer");
        assert_eq!(follows("Answer"), style("Heading2").unwrap().name);
        assert_eq!(follows("Heading1"), "Intro");
        assert_eq!(follows("Heading2"), style("Heading2").unwrap().name);
        assert_eq!(follows("Title"), "Normal");
    }
    std::fs::remove_file(path).unwrap();
}
