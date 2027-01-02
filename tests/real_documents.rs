//! What saving did to documents written in Word, found by opening 5,000 public ones.
use serde_json::json;
use std::io::{Read, Write};
use std::path::PathBuf;
use wordcraft_doc::{Document, Pos, StoryRef, para::InlineObject, props::Rgb};
use wordcraft_engine::{
    Session,
    layout::{
        Placed,
        display::{Draw, page_display},
    },
};
use wordcraft_gnome::{open_document, references, saving, selection};

const W: &str = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";

fn file(name: &str) -> PathBuf {
    std::env::temp_dir().join(format!("leaf-real-{}-{name}", std::process::id()))
}

/// A DOCX with this body, styles and settings.
fn docx(name: &str, body: &str, styles: &str, settings: &str) -> PathBuf {
    docx_with_lists(name, body, styles, settings, "")
}

/// The same, with these list definitions.
fn docx_with_lists(name: &str, body: &str, styles: &str, settings: &str, lists: &str) -> PathBuf {
    let path = file(name);
    let mut zip = zip::ZipWriter::new(std::fs::File::create(&path).unwrap());
    let relationships = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
    let kind = "application/vnd.openxmlformats-officedocument.wordprocessingml";
    let parts = [
        (
            "[Content_Types].xml",
            format!(
                r#"<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Override PartName="/word/document.xml" ContentType="{kind}.document.main+xml"/><Override PartName="/word/styles.xml" ContentType="{kind}.styles+xml"/><Override PartName="/word/settings.xml" ContentType="{kind}.settings+xml"/><Override PartName="/word/header1.xml" ContentType="{kind}.header+xml"/><Override PartName="/word/numbering.xml" ContentType="{kind}.numbering+xml"/></Types>"#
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
                r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="{relationships}/styles" Target="styles.xml"/><Relationship Id="rId2" Type="{relationships}/settings" Target="settings.xml"/><Relationship Id="rId3" Type="{relationships}/header" Target="header1.xml"/><Relationship Id="rId4" Type="{relationships}/image" Target="https://example.invalid/logo.png" TargetMode="External"/><Relationship Id="rId5" Type="{relationships}/numbering" Target="numbering.xml"/></Relationships>"#
            ),
        ),
        (
            "word/numbering.xml",
            format!(r#"<w:numbering xmlns:w="{W}">{lists}</w:numbering>"#),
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

/// Word closes an automatic index in a paragraph of its own, which shows as an empty line.
#[test]
fn the_empty_line_below_an_automatic_index_stays() {
    let mark = |kind: &str| format!(r#"<w:r><w:fldChar w:fldCharType="{kind}"/></w:r>"#);
    let (begin, separate, end) = (mark("begin"), mark("separate"), mark("end"));
    let body = format!(
        r#"<w:sdt><w:sdtPr><w:docPartObj><w:docPartGallery w:val="Table of Contents"/><w:docPartUnique/></w:docPartObj></w:sdtPr><w:sdtContent><w:p><w:pPr><w:pStyle w:val="TOCHeading"/></w:pPr><w:r><w:t>Contents</w:t></w:r></w:p><w:p><w:pPr><w:pStyle w:val="TOC1"/></w:pPr>{begin}<w:r><w:instrText xml:space="preserve"> TOC \o "1-1" </w:instrText></w:r>{separate}<w:r><w:t>First chapter</w:t></w:r></w:p><w:p>{end}</w:p></w:sdtContent></w:sdt><w:p><w:pPr><w:pStyle w:val="Heading1"/></w:pPr><w:r><w:t>First chapter</w:t></w:r></w:p>"#
    );
    let heading = r#"<w:style w:type="paragraph" w:styleId="TOCHeading"><w:name w:val="TOC Heading"/><w:basedOn w:val="Normal"/></w:style>"#;
    let path = docx("index-end.docx", &body, heading, "");
    let empty_lines = |s: &Session| {
        let (text, chapter) = (text(s), "First chapter");
        let from = text.find(chapter).unwrap() + chapter.len();
        let between = &text[from..text.rfind(chapter).unwrap()];
        between.matches('\n').count() - 1
    };
    let mut s = open_document(&path).unwrap();
    assert_eq!(empty_lines(&s), 1, "{:?}", text(&s));
    // Saving neither loses it nor adds another.
    for _ in 0..2 {
        saving::save(&mut s, &path).unwrap();
        s = open_document(&path).unwrap();
        assert_eq!(empty_lines(&s), 1, "{:?}", text(&s));
    }
    references::update(&mut s).unwrap();
    assert_eq!(empty_lines(&s), 1, "{:?}", text(&s));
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

/// How far from the margin the text of each paragraph starts, points.
fn text_starts(s: &mut Session) -> Vec<f32> {
    let n = s.doc.body.len();
    let layout = s.layout();
    let mut out = Vec::new();
    for i in 0..n {
        out.push(layout.caret(&Pos::body(i, 0)).unwrap().x - 72.0);
    }
    out
}

#[test]
fn a_list_that_gives_no_indent_leaves_the_styles_also_after_saving() {
    let styles = r#"<w:style w:type="paragraph" w:styleId="Set"><w:name w:val="Set"/><w:basedOn w:val="Normal"/><w:pPr><w:ind w:left="1440"/></w:pPr></w:style>"#;
    let level = |id: u32, ind: &str| {
        format!(
            r#"<w:abstractNum w:abstractNumId="{id}"><w:lvl w:ilvl="0"><w:start w:val="1"/><w:numFmt w:val="decimal"/><w:lvlText w:val="%1."/><w:lvlJc w:val="left"/><w:pPr>{ind}</w:pPr></w:lvl></w:abstractNum>"#
        )
    };
    // Nothing said, only the hanging one, and a zero that is said.
    let lists = [
        "",
        r#"<w:ind w:hanging="360"/>"#,
        r#"<w:ind w:left="0" w:hanging="0"/>"#,
    ];
    let mut numbering = String::new();
    for (i, ind) in lists.iter().enumerate() {
        numbering += &level(i as u32, ind);
    }
    let mut body = String::new();
    for i in 1..=lists.len() {
        numbering += &format!(
            r#"<w:num w:numId="{i}"><w:abstractNumId w:val="{}"/></w:num>"#,
            i - 1
        );
        body += &format!(
            r#"<w:p><w:pPr><w:pStyle w:val="Set"/><w:numPr><w:ilvl w:val="0"/><w:numId w:val="{i}"/></w:numPr><w:ind w:hanging="360"/></w:pPr><w:r><w:t>Text</w:t></w:r></w:p>"#
        );
    }
    let path = docx_with_lists("unsaid.docx", &body, styles, "", &numbering);
    let mut s = open_document(&path).unwrap();
    let starts = text_starts(&mut s);
    assert!((starts[0] - 72.0).abs() < 0.5, "{starts:?}");
    assert!((starts[1] - 72.0).abs() < 0.5, "{starts:?}");
    assert!(starts[2] < 36.0, "{starts:?}");
    for kind in ["docx", "odt"] {
        let copy = file(&format!("unsaid-copy.{kind}"));
        saving::save(&mut s, &copy).unwrap();
        let mut saved = open_document(&copy).unwrap();
        for (a, b) in starts.iter().zip(text_starts(&mut saved)) {
            assert!((a - b).abs() < 0.5, "{kind}: {a} became {b}");
        }
        std::fs::remove_file(copy).unwrap();
    }
    std::fs::remove_file(path).unwrap();
}

#[test]
fn a_frame_takes_what_it_does_not_say_from_the_style_also_after_saving() {
    // Word leaves out of a paragraph's frame what its style says too.
    let styles = r#"<w:style w:type="paragraph" w:styleId="Base"><w:name w:val="Base"/><w:basedOn w:val="Normal"/><w:pPr><w:framePr w:w="2400" w:hSpace="180" w:wrap="around" w:vAnchor="text" w:hAnchor="margin" w:xAlign="right" w:y="61"/></w:pPr></w:style><w:style w:type="paragraph" w:styleId="Framed"><w:name w:val="Framed"/><w:basedOn w:val="Base"/></w:style>"#;
    let framed = |frame: &str| {
        format!(
            r#"<w:p><w:r><w:t>Before</w:t></w:r></w:p><w:p><w:pPr><w:pStyle w:val="Framed"/>{frame}</w:pPr><w:r><w:t>Framed</w:t></w:r></w:p><w:p><w:r><w:t>After</w:t></w:r></w:p>"#
        )
    };
    let whole = r#"<w:framePr w:w="2400" w:hSpace="180" w:wrap="around" w:vAnchor="text" w:hAnchor="margin" w:xAlign="right" w:y="61"/>"#;
    let near = r#"<w:framePr w:w="2400" w:wrap="around" w:vAnchor="text" w:hAnchor="margin" w:xAlign="right" w:y="61"/>"#;
    let automatic = r#"<w:framePr w:hSpace="180" w:wrap="around" w:vAnchor="text" w:hAnchor="margin" w:xAlign="right" w:y="61"/>"#;
    let moved = r#"<w:framePr w:w="2400" w:hSpace="180" w:wrap="around" w:vAnchor="text" w:hAnchor="margin" w:x="2880" w:y="61"/>"#;
    let place = |s: &mut Session| {
        let layout = s.layout();
        let at = |i| layout.caret(&Pos::body(i, 0)).unwrap();
        [at(1).x, at(1).top - at(0).top, at(2).top - at(0).top]
    };
    for (own, same_as) in [
        ("", whole),
        (r#"<w:framePr w:wrap="around"/>"#, whole),
        (r#"<w:framePr w:hSpace="0" w:wrap="around"/>"#, near),
        // An automatic width isn't the style's.
        (r#"<w:framePr w:w="0" w:wrap="around"/>"#, automatic),
        // An offset takes the place of the style's alignment.
        (r#"<w:framePr w:wrap="around" w:x="2880"/>"#, moved),
    ] {
        let path = docx("frame.docx", &framed(own), styles, "");
        let mut s = open_document(&path).unwrap();
        let other = docx("frame-whole.docx", &framed(same_as), "", "");
        let expected = place(&mut open_document(&other).unwrap());
        assert!(expected[0] > 150.0, "{expected:?}");
        assert_eq!(place(&mut s), expected, "{own}");
        let copy = file("frame-copy.docx");
        saving::save(&mut s, &copy).unwrap();
        let mut again = open_document(&copy).unwrap();
        assert_eq!(place(&mut again), expected, "{own}, saved");
        let frame = |s: &Session| {
            let path = &s.doc.para_paths(StoryRef::Body)[1];
            s.doc
                .para(StoryRef::Body, path)
                .unwrap()
                .props
                .frame
                .clone()
        };
        assert_eq!(frame(&again), frame(&s), "{own}, saved");
        for f in [path, other, copy] {
            std::fs::remove_file(f).unwrap();
        }
    }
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

/// The drawings of the first paragraph of a document with this run content.
fn drawings(name: &str, runs: &str) -> Vec<InlineObject> {
    drawings_and_saved(name, runs).0
}

/// Those, and the body of the document after saving it.
fn drawings_and_saved(name: &str, runs: &str) -> (Vec<InlineObject>, String) {
    let names = [
        ("v", "urn:schemas-microsoft-com:vml"),
        ("o", "urn:schemas-microsoft-com:office:office"),
        (
            "wp",
            "http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing",
        ),
        ("a", "http://schemas.openxmlformats.org/drawingml/2006/main"),
        (
            "wps",
            "http://schemas.microsoft.com/office/word/2010/wordprocessingShape",
        ),
        (
            "wpc",
            "http://schemas.microsoft.com/office/word/2010/wordprocessingCanvas",
        ),
    ]
    .map(|(prefix, uri)| format!(r#" xmlns:{prefix}="{uri}""#))
    .concat();
    let path = docx(name, &format!("<w:p{names}>{runs}</w:p>"), "", "");
    let mut s = open_document(&path).unwrap();
    let objects = |s: &Session| {
        let p = s
            .doc
            .para(StoryRef::Body, &wordcraft_doc::Path(vec![0]))
            .unwrap();
        p.objects.iter().cloned().collect::<Vec<_>>()
    };
    let read = objects(&s);
    // What is drawn is what is saved.
    saving::save(&mut s, &path).unwrap();
    assert_eq!(
        objects(&open_document(&path).unwrap()).len(),
        read.len(),
        "{name}"
    );
    let mut zip = zip::ZipArchive::new(std::fs::File::open(&path).unwrap()).unwrap();
    let mut saved = String::new();
    zip.by_name("word/document.xml")
        .unwrap()
        .read_to_string(&mut saved)
        .unwrap();
    std::fs::remove_file(path).unwrap();
    (read, saved)
}

fn anchor(uri: &str, order: u32, content: &str) -> String {
    format!(
        r#"<w:r><w:drawing><wp:anchor distT="0" distB="0" distL="0" distR="0" simplePos="0" relativeHeight="{order}" behindDoc="0" locked="0" layoutInCell="1" allowOverlap="1"><wp:simplePos x="0" y="0"/><wp:positionH relativeFrom="column"><wp:posOffset>0</wp:posOffset></wp:positionH><wp:positionV relativeFrom="paragraph"><wp:posOffset>0</wp:posOffset></wp:positionV><wp:extent cx="1270000" cy="1270000"/><wp:wrapNone/><wp:docPr id="{order}" name="Drawing"/><a:graphic><a:graphicData uri="http://schemas.microsoft.com/office/word/2010/{uri}">{content}</a:graphicData></a:graphic></wp:anchor></w:drawing></w:r>"#
    )
}

#[test]
fn an_older_text_box_keeps_its_place_above_a_picture() {
    let old = |z: i64| {
        format!(
            r#"<w:r><w:pict><v:shape type="\#_x0000_t202" style="position:absolute;margin-left:0;margin-top:0;width:100pt;height:50pt;z-index:{z}" filled="f" stroked="f"><v:textbox><w:txbxContent><w:p><w:r><w:t>Title</w:t></w:r></w:p></w:txbxContent></v:textbox></v:shape></w:pict></w:r>"#
        )
    };
    let shape = anchor(
        "wordprocessingShape",
        251_658_240,
        r#"<wps:wsp><wps:cNvSpPr/><wps:spPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="1270000" cy="1270000"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom><a:solidFill><a:srgbClr val="FF0000"/></a:solidFill></wps:spPr><wps:bodyPr/></wps:wsp>"#,
    );
    // Word numbers what is behind the text from below zero, in the same order.
    let runs = [
        old(251_659_264),
        shape,
        old(-251_645_952),
        old(-251_650_000),
    ]
    .concat();
    let order: Vec<u32> = drawings("order.docx", &runs)
        .iter_mut()
        .map(|o| o.float_mut().unwrap().z)
        .collect();
    assert!(order[0] > order[1], "{order:?}");
    assert!(order[2] > order[3] && order[3] > 0, "{order:?}");
}

#[test]
fn a_shape_whose_paths_are_left_open_is_filled() {
    let shape = |line: &str| {
        let open = r#"<a:custGeom><a:avLst/><a:gdLst/><a:pathLst><a:path w="100" h="100"><a:moveTo><a:pt x="0" y="0"/></a:moveTo><a:lnTo><a:pt x="100" y="0"/></a:lnTo><a:lnTo><a:pt x="100" y="100"/></a:lnTo></a:path></a:pathLst></a:custGeom>"#;
        let xml = format!(
            r#"<wps:wsp><wps:cNvSpPr/><wps:spPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="1270000" cy="1270000"/></a:xfrm>{open}<a:solidFill><a:srgbClr val="AA0022"/></a:solidFill>{line}</wps:spPr><wps:bodyPr/></wps:wsp>"#
        );
        let read = drawings("open.docx", &anchor("wordprocessingShape", 1, &xml));
        let InlineObject::Shape {
            freeform: Some(f), ..
        } = &read[0]
        else {
            panic!("{read:?}")
        };
        let paths = f.paths.iter();
        paths.map(|p| (p.closed, p.no_stroke)).collect::<Vec<_>>()
    };
    assert_eq!(shape("<a:ln><a:noFill/></a:ln>"), [(true, false)]);
    // The side that closes it is filled up to and has no outline.
    assert_eq!(
        shape(r#"<a:ln w="12700"><a:solidFill><a:srgbClr val="000000"/></a:solidFill></a:ln>"#),
        [(true, true), (false, false)]
    );
}

#[test]
fn a_canvas_shows_the_picture_it_has_as_background() {
    let canvas = r#"<wpc:wpc><wpc:bg><a:blipFill><a:blip r:link="rId4"/><a:stretch><a:fillRect/></a:stretch></a:blipFill></wpc:bg><wpc:whole/></wpc:wpc>"#;
    let read = drawings("canvas.docx", &anchor("wordprocessingCanvas", 1, canvas));
    let InlineObject::Group { children, w, h, .. } = &read[0] else {
        panic!("{read:?}")
    };
    let [picture] = &children[..] else {
        panic!("{children:?}")
    };
    let InlineObject::Image { w: pw, h: ph, .. } = &picture.obj else {
        panic!("{picture:?}")
    };
    assert_eq!((pw, ph), (w, h));
}

#[test]
fn older_wordart_is_sized_for_all_its_text_to_show() {
    let art = r#"<w:r><w:pict><v:shape type="_x0000_t136" o:spt="136" style="position:absolute;width:200pt;height:60pt" fillcolor="blue"><v:textpath style="font-family:Arial" string="The complete name of the school"/></v:shape></w:pict></w:r>"#;
    let read = drawings("wordart.docx", art);
    let InlineObject::Shape {
        story: Some(id), ..
    } = &read[0]
    else {
        panic!("{read:?}")
    };
    assert!(*id > 0);
    let path = docx(
        "wordart-lines.docx",
        &format!(
            r#"<w:p xmlns:v="urn:schemas-microsoft-com:vml" xmlns:o="urn:schemas-microsoft-com:office:office">{art}</w:p>"#
        ),
        "",
        "",
    );
    let mut s = open_document(&path).unwrap();
    let lines: Vec<usize> = s.layout().pages[0]
        .items
        .iter()
        .filter_map(|it| match it {
            wordcraft_engine::layout::Placed::Lines {
                story: StoryRef::Part(part),
                para,
                ..
            } if part == id => Some(para.lines.len()),
            _ => None,
        })
        .collect();
    assert_eq!(lines, [1]);
    std::fs::remove_file(path).unwrap();
}

/// Text of automatic color is white on a dark cell or paragraph, and a pattern is as dark as the
/// share of its color that it covers.
#[test]
fn automatic_text_is_read_on_dark_shading_and_patterns() {
    let shading =
        |val: &str, fill: &str| format!(r#"<w:shd w:val="{val}" w:color="auto" w:fill="{fill}"/>"#);
    let cell = |shading: String, text: &str| {
        format!(
            r#"<w:tc><w:tcPr><w:tcW w:w="4000" w:type="dxa"/>{shading}</w:tcPr><w:p><w:r><w:t>{text}</w:t></w:r></w:p></w:tc>"#
        )
    };
    let body = format!(
        r#"<w:tbl><w:tblPr><w:tblW w:w="8000" w:type="dxa"/></w:tblPr><w:tblGrid><w:gridCol w:w="4000"/><w:gridCol w:w="4000"/></w:tblGrid><w:tr>{}{}</w:tr><w:tr>{}{}</w:tr></w:tbl><w:p><w:pPr>{}</w:pPr><w:r><w:t>Paragraph</w:t></w:r></w:p>"#,
        cell(shading("clear", "000000"), "Black"),
        cell(shading("clear", "DDDDDD"), "Light"),
        cell(shading("pct80", "FFFFFF"), "Dense"),
        cell(shading("pct10", "auto"), "Sparse"),
        shading("clear", "003366"),
    );
    let path = docx("dark.docx", &body, "", "");
    let mut s = open_document(&path).unwrap();
    std::fs::remove_file(path).unwrap();
    let layout = s.layout();
    let mut colors = std::collections::HashMap::new();
    for draw in page_display(&s.doc, &layout.pages[0], &Default::default()) {
        if let Draw::Glyphs { text, color, .. } = draw {
            colors.insert(text.trim().to_owned(), color);
        }
    }
    for (text, color) in [
        ("Black", Rgb::WHITE),
        ("Light", Rgb::BLACK),
        ("Dense", Rgb::WHITE),
        ("Sparse", Rgb::BLACK),
        ("Paragraph", Rgb::WHITE),
    ] {
        assert_eq!(colors.get(text), Some(&color), "{text}");
    }
    let table = s.doc.body[0].as_table().unwrap();
    let sparse = table.rows[1].cells[1].props.shading.unwrap();
    assert!(sparse != Rgb::WHITE && sparse.luma() > 200.0, "{sparse:?}");
}

/// Word may wrap the letter's own paragraph, or the text it starts, in custom XML.
#[test]
fn a_drop_cap_joins_its_text_through_custom_xml() {
    let para = |properties: &str, text: &str| {
        format!("<w:p><w:pPr>{properties}</w:pPr><w:r><w:t>{text}</w:t></w:r></w:p>")
    };
    let wrap = |inner: &str| format!(r#"<w:customXml w:element="part">{inner}</w:customXml>"#);
    let letter = para(
        r#"<w:keepNext/><w:framePr w:dropCap="drop" w:lines="3" w:wrap="around" w:vAnchor="text" w:hAnchor="text"/>"#,
        "O",
    );
    let (rest, next) = (para("", "nce"), para("", "Next"));
    for (name, body) in [
        ("cap-letter.docx", [wrap(&letter), rest.clone()].concat()),
        ("cap-text.docx", [letter.clone(), wrap(&rest)].concat()),
        ("cap-both.docx", [wrap(&letter), wrap(&rest)].concat()),
    ] {
        let path = docx(name, &[body, next.clone()].concat(), "", "");
        assert_eq!(text(&open_document(&path).unwrap()), "Once\nNext", "{name}");
        std::fs::remove_file(path).unwrap();
    }
}

#[test]
fn a_picture_bullet_stays_after_saving_until_its_list_changes() {
    let level = |bullet: &str| {
        format!(
            r#"<w:abstractNum w:abstractNumId="3"><w:lvl w:ilvl="0"><w:start w:val="1"/><w:numFmt w:val="bullet"/><w:lvlText w:val="•"/>{bullet}</w:lvl></w:abstractNum><w:num w:numId="5"><w:abstractNumId w:val="3"/></w:num>"#
        )
    };
    let picture = r#"<w:numPicBullet w:numPicBulletId="7"><w:pict xmlns:v="urn:schemas-microsoft-com:vml" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><v:shape style="width:12pt;height:9pt"><v:imagedata r:id="rId1"/></v:shape></w:pict></w:numPicBullet>"#;
    let lists = format!("{picture}{}", level(r#"<w:lvlPicBulletId w:val="7"/>"#));
    let body = r#"<w:p><w:pPr><w:numPr><w:ilvl w:val="0"/><w:numId w:val="5"/></w:numPr></w:pPr><w:r><w:t>One</w:t></w:r></w:p>"#;
    let plain = docx_with_lists("bullet-plain.docx", body, "", "", &lists);
    // The same file, with the picture the list names.
    let image = wordcraft_engine::cmd::insert::base64_decode(include_str!("fixtures/picture.b64"));
    let path = file("bullet.docx");
    let mut package = zip::ZipArchive::new(std::fs::File::open(&plain).unwrap()).unwrap();
    let mut out = zip::ZipWriter::new(std::fs::File::create(&path).unwrap());
    let options = zip::write::SimpleFileOptions::default();
    for i in 0..package.len() {
        out.raw_copy_file(package.by_index(i).unwrap()).unwrap();
    }
    out.start_file("word/media/dot.png", options).unwrap();
    out.write_all(&image.unwrap()).unwrap();
    out.start_file("word/_rels/numbering.xml.rels", options)
        .unwrap();
    out.write_all(br#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/image" Target="media/dot.png"/></Relationships>"#).unwrap();
    out.finish().unwrap();
    let bullet = |s: &Session| {
        let level = s.doc.numbering.level(5, 0).unwrap();
        let picture = level.picture.clone()?;
        let bytes = s.doc.media.get(&picture.media).unwrap();
        Some((bytes.to_vec(), picture.w, picture.h))
    };
    let mut s = open_document(&path).unwrap();
    let read = bullet(&s);
    assert!(matches!(&read, Some((_, w, h)) if (*w, *h) == (12.0, 9.0)));
    saving::save(&mut s, &path).unwrap();
    let mut s = open_document(&path).unwrap();
    assert_eq!(bullet(&s), read);
    assert!(!wordcraft_gnome::losses::in_file(&path).is_empty());
    assert_eq!(
        wordcraft_gnome::losses::lost(&wordcraft_gnome::losses::in_file(&path), &s.doc, false),
        [],
        "nothing is said to be lost"
    );
    s.run("list.define", &json!({"num": 5, "levels": [{"text": "-"}]}))
        .unwrap();
    assert_eq!(bullet(&s), None);
    for f in [plain, path] {
        std::fs::remove_file(f).unwrap();
    }
}

#[test]
fn the_shadow_of_an_older_shape_is_shown_and_stays_after_saving() {
    let shape = |shadow: &str| {
        format!(
            r##"<w:p><w:r><w:pict xmlns:v="urn:schemas-microsoft-com:vml"><v:rect style="width:80pt;height:40pt" fillcolor="#ffffff">{shadow}</v:rect></w:pict></w:r></w:p>"##
        )
    };
    let shadow = |s: &Session| {
        let p = s
            .doc
            .para(StoryRef::Body, &s.doc.para_paths(StoryRef::Body)[0]);
        match p.unwrap().objects.first() {
            Some(InlineObject::Shape { effects, .. }) => effects.shadow,
            other => panic!("{other:?}"),
        }
    };
    for (written, expected) in [
        // Without its second part Word takes 2 pt for it.
        (
            r##"<v:shadow on="t" color="#365f91" opacity=".5" offset="6pt"/>"##,
            Some((Rgb(0x36, 0x5f, 0x91), 6.0, 2.0, 50.0)),
        ),
        (
            r#"<v:shadow on="t"/>"#,
            Some((Rgb(0x80, 0x80, 0x80), 2.0, 2.0, 0.0)),
        ),
        (r#"<v:shadow color="red"/>"#, None),
    ] {
        let path = docx("shadow.docx", &shape(written), "", "");
        let mut s = open_document(&path).unwrap();
        let check = |s: &Session| {
            let found = shadow(s);
            assert_eq!(found.is_some(), expected.is_some(), "{written}");
            if let (Some(found), Some((color, x, y, transparency))) = (found, expected) {
                let (dx, dy) = found.offset();
                assert!((dx - x).abs() < 0.01 && (dy - y).abs() < 0.01, "{found:?}");
                assert_eq!((found.color, found.transparency), (color, transparency));
            }
        };
        check(&s);
        saving::save(&mut s, &path).unwrap();
        check(&open_document(&path).unwrap());
        std::fs::remove_file(path).unwrap();
    }
}

/// A shape filled with a pattern opens with it and keeps it after saving, and its bevel too.
#[test]
fn a_pattern_fill_and_a_bevel_stay_after_saving() {
    use wordcraft_doc::fill::Fill;
    let body = r#"<w:p><w:r><w:drawing><wp:inline xmlns:wp="http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing"><wp:extent cx="1270000" cy="635000"/><wp:docPr id="1" name="Shape"/><a:graphic xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main"><a:graphicData uri="http://schemas.microsoft.com/office/word/2010/wordprocessingShape"><wps:wsp xmlns:wps="http://schemas.microsoft.com/office/word/2010/wordprocessingShape"><wps:cNvSpPr/><wps:spPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="1270000" cy="635000"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom><a:pattFill prst="wdUpDiag"><a:fgClr><a:srgbClr val="92D050"><a:alpha val="80000"/></a:srgbClr></a:fgClr><a:bgClr><a:srgbClr val="FFFFFF"/></a:bgClr></a:pattFill><a:sp3d prstMaterial="matte"><a:bevelT w="57150" h="57150"/></a:sp3d></wps:spPr><wps:bodyPr/></wps:wsp></a:graphicData></a:graphic></wp:inline></w:drawing></w:r></w:p>"#;
    let path = docx("pattern.docx", body, "", "");
    let fill = |s: &Session| {
        let p = s
            .doc
            .para(StoryRef::Body, &s.doc.para_paths(StoryRef::Body)[0]);
        match p.unwrap().objects.first() {
            Some(InlineObject::Shape {
                fill: Some(Fill::Pattern(p)),
                ..
            }) => (p.preset.clone(), p.fg, p.fg_transparency.round(), p.bg),
            other => panic!("{other:?}"),
        }
    };
    let mut s = open_document(&path).unwrap();
    let expected = (
        "wdUpDiag".to_string(),
        Rgb(0x92, 0xd0, 0x50),
        20.0,
        Rgb::WHITE,
    );
    assert_eq!(fill(&s), expected);
    use wordcraft_gnome::losses::{Part, in_file, lost, only_for_leaf};
    assert_eq!(lost(&in_file(&path), &s.doc, false), []);
    assert_eq!(only_for_leaf(&s.doc), [Part::Effects, Part::Patterns]);
    saving::save(&mut s, &path).unwrap();
    assert_eq!(fill(&open_document(&path).unwrap()), expected);
    std::fs::remove_file(path).unwrap();
}

/// Shapes other than the few Leaf can insert are drawn as they are, with their text inside, and are
/// still themselves after saving. An older file names them by number.
#[test]
fn shapes_keep_their_own_geometry_after_saving() {
    let new = r#"<wps:wsp><wps:cNvSpPr/><wps:spPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="1270000" cy="1270000"/></a:xfrm><a:prstGeom prst="hexagon"><a:avLst><a:gd name="adj" fmla="val 30000"/><a:gd name="vf" fmla="val 115470"/></a:avLst></a:prstGeom><a:solidFill><a:srgbClr val="FF0000"/></a:solidFill></wps:spPr><wps:txbx><w:txbxContent><w:p><w:r><w:t>Six</w:t></w:r></w:p></w:txbxContent></wps:txbx><wps:bodyPr/></wps:wsp>"#;
    let old = r##"<w:r><w:pict><v:shape type="#_x0000_t61" adj="0,32400" style="position:absolute;margin-left:0;margin-top:0;width:100pt;height:50pt"><v:stroke dashstyle="dash"/></v:shape></w:pict></w:r>"##;
    let runs = anchor("wordprocessingShape", 1, new) + old;
    let check = |s: &Session| {
        let p = s
            .doc
            .para(StoryRef::Body, &wordcraft_doc::Path(vec![0]))
            .unwrap();
        let mut seen = Vec::new();
        for o in p.objects.iter() {
            let InlineObject::Shape {
                freeform: Some(f),
                extra,
                story,
                ..
            } = o
            else {
                panic!("{o:?}")
            };
            let area = story.and_then(|id| s.doc.parts[&id].body.area);
            let low = f.paths[0].pts.iter().map(|p| p[1]).fold(0.0, f32::max);
            seen.push((
                extra.preset.as_deref().cloned().unwrap(),
                f.paths[0].pts.len(),
                area.is_some(),
                low.round(),
            ));
        }
        assert!(
            seen[0].0.contains(r#""hexagon""#) && seen[0].0.contains("30000"),
            "{seen:?}"
        );
        assert!(seen[0].1 >= 6 && seen[0].2, "{seen:?}");
        // The tip of the callout, below its box.
        assert!(
            seen[1].0.contains(r#""wedgeRectCallout""#) && seen[1].3 == 75.0,
            "{seen:?}"
        );
    };
    let names = r#" xmlns:v="urn:schemas-microsoft-com:vml" xmlns:wp="http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:wps="http://schemas.microsoft.com/office/word/2010/wordprocessingShape""#;
    let path = docx("shapes.docx", &format!("<w:p{names}>{runs}</w:p>"), "", "");
    let mut s = open_document(&path).unwrap();
    check(&s);
    saving::save(&mut s, &path).unwrap();
    check(&open_document(&path).unwrap());
    std::fs::remove_file(path).unwrap();
}

/// A drawing in line with text of an older file is a floating canvas and, in the line, a shape that
/// shows nothing: that one keeps its room, and the canvas' members are where its fine units say.
#[test]
fn an_older_canvas_keeps_its_place_and_its_room() {
    let canvas = r##"<w:r><w:pict><v:group editas="canvas" style="position:absolute;margin-left:0;margin-top:0;width:200pt;height:100pt;mso-position-horizontal-relative:char;mso-position-vertical-relative:line" coordsize="25400,12700"><v:rect style="position:absolute;left:2540;top:1270;width:20320;height:10160" fillcolor="#ff0000"/></v:group></w:pict></w:r><w:r><w:pict><v:shape type="#_x0000_t75" style="width:200pt;height:100pt"><v:imagedata croptop="-65520f" cropbottom="65520f"/></v:shape></w:pict></w:r>"##;
    let check = |s: &Session| {
        let p = s
            .doc
            .para(StoryRef::Body, &wordcraft_doc::Path(vec![0]))
            .unwrap();
        let [
            InlineObject::Group {
                ch_w,
                ch_h,
                children,
                ..
            },
            InlineObject::Shape {
                w,
                h,
                float,
                fill: None,
                stroke: None,
                ..
            },
        ] = &p.objects[..]
        else {
            panic!("{:?}", p.objects)
        };
        assert!(float.wrap == wordcraft_doc::para::Wrap::Inline && *w == 200.0 && *h == 100.0);
        let (wide, high) = match &children[0].obj {
            InlineObject::Shape { w, h, .. } => (*w, *h),
            o => panic!("{o:?}"),
        };
        for (at, share) in [
            (children[0].x / ch_w, 0.1),
            (children[0].y / ch_h, 0.1),
            (wide / ch_w, 0.8),
            (high / ch_h, 0.8),
        ] {
            assert!((at - share).abs() < 0.001, "{children:?}");
        }
    };
    let body = format!(r#"<w:p xmlns:v="urn:schemas-microsoft-com:vml">{canvas}</w:p>"#);
    let path = docx("canvas.docx", &body, "", "");
    let mut s = open_document(&path).unwrap();
    check(&s);
    saving::save(&mut s, &path).unwrap();
    check(&open_document(&path).unwrap());
    std::fs::remove_file(path).unwrap();
}

/// Shading taken off a text, a paragraph or a cell stays off over a style that has it, also after
/// saving.
#[test]
fn shading_taken_off_stays_off_after_saving() {
    let style = r#"<w:style w:type="paragraph" w:styleId="Dark"><w:name w:val="Dark"/><w:pPr><w:shd w:val="clear" w:color="auto" w:fill="333333"/></w:pPr><w:rPr><w:shd w:val="clear" w:color="auto" w:fill="444444"/></w:rPr></w:style>"#;
    let none = r#"<w:shd w:val="clear" w:color="auto" w:fill="auto"/>"#;
    let body = format!(
        r#"<w:p><w:pPr><w:pStyle w:val="Dark"/>{none}</w:pPr><w:r><w:rPr>{none}</w:rPr><w:t>Plain</w:t></w:r></w:p><w:p><w:pPr><w:pStyle w:val="Dark"/></w:pPr><w:r><w:t>Dark</w:t></w:r></w:p>"#
    );
    let path = docx("no-shading.docx", &body, style, "");
    let shades = |s: &Session| {
        [0, 1].map(|i| {
            let p = s
                .doc
                .para(StoryRef::Body, &wordcraft_doc::Path(vec![i]))
                .unwrap();
            let run = s
                .doc
                .styles
                .resolve_char(p.props.style.as_deref(), &p.runs[0].props);
            (
                s.doc.styles.resolve_para(&p.props).shading.is_some(),
                run.shading.is_some(),
            )
        })
    };
    let mut s = open_document(&path).unwrap();
    assert_eq!(shades(&s), [(false, false), (true, true)]);
    saving::save(&mut s, &path).unwrap();
    assert_eq!(
        shades(&open_document(&path).unwrap()),
        [(false, false), (true, true)]
    );
    std::fs::remove_file(path).unwrap();
}

#[test]
fn a_text_box_filled_with_a_picture_keeps_its_text() {
    let filled = |text: &str, rect: &str| {
        format!(
            r#"<wps:wsp><wps:cNvSpPr txBox="1"/><wps:spPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="1270000" cy="1270000"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom><a:blipFill><a:blip r:link="rId4"/><a:stretch><a:fillRect {rect}/></a:stretch></a:blipFill></wps:spPr><wps:txbx><w:txbxContent><w:p>{text}</w:p></w:txbxContent></wps:txbx><wps:bodyPr/></wps:wsp>"#
        )
    };
    let run = r#"<w:r><w:t>Text on a picture</w:t></w:r>"#;
    let box_of = |text, rect| {
        drawings_and_saved(
            "filled.docx",
            &anchor("wordprocessingShape", 1, &filled(text, rect)),
        )
    };
    let (read, saved) = box_of(run, r#"r="-25000""#);
    let InlineObject::Group { children, .. } = &read[0] else {
        panic!("{read:?}")
    };
    let [picture, shape] = &children[..] else {
        panic!("{children:?}")
    };
    let InlineObject::Image { crop, .. } = &picture.obj else {
        panic!("{picture:?}")
    };
    // A fifth of the picture is past the right side of the box.
    assert!(crop[0] == 0.0 && (crop[2] - 0.2).abs() < 0.001, "{crop:?}");
    assert!(
        matches!(&shape.obj, InlineObject::Shape { story: Some(_), .. }),
        "{shape:?}"
    );
    assert!(saved.contains("Text on a picture"));
    // With nothing written in it, it is that picture.
    assert!(matches!(box_of("", "").0[0], InlineObject::Image { .. }));
}

#[test]
fn an_older_text_box_with_a_picture_in_it_keeps_its_text() {
    let run = r#"<w:r><w:pict><v:shape style="position:absolute;width:200pt;height:60pt"><v:textbox><w:txbxContent><w:p><w:r><w:t>Before</w:t></w:r><w:r><w:pict><v:shape style="width:20pt;height:20pt"><v:imagedata r:href="rId4"/></v:shape></w:pict></w:r></w:p></w:txbxContent></v:textbox></v:shape></w:pict></w:r>"#;
    let (read, saved) = drawings_and_saved("old-box.docx", run);
    assert!(
        matches!(&read[0], InlineObject::Shape { story: Some(_), .. }),
        "{read:?}"
    );
    assert!(saved.contains("Before"));
}

#[test]
fn a_wrapped_object_behind_the_text_stays_behind_after_saving() {
    let wrapped = |behind: u8| {
        let run = anchor(
            "wordprocessingShape",
            1,
            r#"<wps:wsp><wps:cNvSpPr/><wps:spPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="1270000" cy="1270000"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom><a:solidFill><a:srgbClr val="FF0000"/></a:solidFill></wps:spPr><wps:bodyPr/></wps:wsp>"#,
        )
        .replace("<wp:wrapNone/>", r#"<wp:wrapSquare wrapText="bothSides"/>"#)
        .replace(r#"behindDoc="0""#, &format!(r#"behindDoc="{behind}""#));
        drawings_and_saved("behind.docx", &run).1
    };
    for behind in [0, 1] {
        let saved = wrapped(behind);
        assert!(saved.contains("<wp:wrapSquare"), "{saved}");
        assert!(
            saved.contains(&format!(r#"behindDoc="{behind}""#)),
            "{saved}"
        );
    }
}

#[test]
fn a_margin_the_header_overlaps_stays_exact_after_saving() {
    let section = r#"<w:p><w:pPr><w:sectPr><w:pgSz w:w="11906" w:h="16838"/><w:pgMar w:top="-851" w:right="1440" w:bottom="-600" w:left="1440" w:header="708" w:footer="708" w:gutter="0"/></w:sectPr></w:pPr></w:p><w:p/>"#;
    let path = docx("exact.docx", section, "", "");
    let mut s = open_document(&path).unwrap();
    saving::save(&mut s, &path).unwrap();
    let s = open_document(&path).unwrap();
    std::fs::remove_file(path).unwrap();
    let page = s.doc.sections()[0].1.clone();
    assert_eq!((page.margin_top, page.margin_bottom), (-42.55, -30.0));
    // The page setup shows its size, and a new one is exact too.
    let mut setup = wordcraft_gnome::document_properties::PageSetup::current(&s);
    assert_eq!((setup.top, setup.bottom), (42.55, 30.0));
    assert_eq!(setup.section(page.clone()).unwrap(), page);
    setup.top = 50.0;
    assert_eq!(setup.section(page).unwrap().margin_top, -50.0);
}

#[test]
fn older_wordart_in_a_group_fits_its_box_and_keeps_its_outline() {
    let run = r##"<w:r><w:pict><v:group style="position:absolute;width:300pt;height:100pt" coordorigin="0,0" coordsize="6000,2000"><v:shape type="#_x0000_t136" style="position:absolute;left:0;top:0;width:6000;height:2000" fillcolor="yellow" strokecolor="red"><v:textpath on="t" string="Two&#xA;lines"/></v:shape></v:group></w:pict></w:r>"##;
    let (read, saved) = drawings_and_saved("grouped-art.docx", run);
    let InlineObject::Group { ch_w, ch_h, .. } = &read[0] else {
        panic!("{read:?}")
    };
    assert_eq!((*ch_w, *ch_h), (300.0, 100.0));
    let size = saved.split(r#"<w:sz w:val=""#).nth(1).unwrap();
    let size: f32 = size.split('"').next().unwrap().parse().unwrap();
    // Half points: both lines in 100 pt.
    assert!((32.0..=100.0).contains(&size), "{size}");
    assert!(saved.contains("<w14:textOutline"), "{saved}");
    assert!(saved.contains("FF0000"), "{saved}");
}

#[test]
fn an_older_picture_keeps_its_outline() {
    let picture = |outline: &str| {
        let run = format!(
            r#"<w:r><w:pict><v:shape style="width:40pt;height:40pt" {outline}><v:imagedata r:href="rId4"/></v:shape></w:pict></w:r>"#
        );
        match &drawings_and_saved("outlined.docx", &run).0[0] {
            InlineObject::Image { fx, .. } => fx.outline.map(|o| (o.color, o.width)),
            other => panic!("{other:?}"),
        }
    };
    assert_eq!(picture(""), None);
    assert_eq!(
        picture(r##"stroked="t" strokecolor="#FF0000" strokeweight="2.25pt""##),
        Some((Rgb(0xFF, 0, 0), 28_575))
    );
}

#[test]
fn objects_of_different_paragraphs_are_drawn_in_the_order_of_the_file() {
    let shape = r#"<wps:wsp><wps:cNvSpPr/><wps:spPr><a:prstGeom prst="rect"><a:avLst/></a:prstGeom></wps:spPr><wps:bodyPr/></wps:wsp>"#;
    let names = r#"xmlns:wp="http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:wps="http://schemas.microsoft.com/office/word/2010/wordprocessingShape""#;
    let drawn = |orders: [u32; 2]| {
        let body = orders
            .map(|z| {
                let object = anchor("wordprocessingShape", z, shape);
                format!("<w:p {names}>{object}</w:p>")
            })
            .concat();
        let path = docx("stacked.docx", &body, "", "");
        let mut s = open_document(&path).unwrap();
        std::fs::remove_file(path).unwrap();
        let layout = s.layout();
        let items = layout.pages[0].items.iter();
        items
            .filter_map(|it| match it {
                Placed::Object { path, .. } => Some(path.0[0]),
                _ => None,
            })
            .collect::<Vec<_>>()
    };
    assert_eq!(drawn([2000, 3000]), [0, 1]);
    assert_eq!(drawn([3000, 2000]), [1, 0]);
}

/// A number made in Word 6 takes the width its list gives it, and the tab stop after a number
/// doesn't hold where the paragraph clears it; both stay so after saving.
#[test]
fn what_follows_a_list_number_stays_after_saving() {
    let level = |id: u32, what: &str, tabs: &str| {
        format!(
            r#"<w:abstractNum w:abstractNumId="{id}"><w:lvl w:ilvl="0"><w:start w:val="1"/><w:numFmt w:val="decimal"/><w:lvlText w:val="%1."/>{what}<w:lvlJc w:val="left"/><w:pPr>{tabs}<w:ind w:left="1440" w:hanging="1440"/></w:pPr></w:lvl></w:abstractNum>"#
        )
    };
    let legacy = r#"<w:legacy w:legacy="1" w:legacySpace="0" w:legacyIndent="500"/>"#;
    let tab = r#"<w:tabs><w:tab w:val="num" w:pos="600"/></w:tabs>"#;
    let numbering = [
        level(0, legacy, ""),
        level(1, "", tab),
        r#"<w:num w:numId="1"><w:abstractNumId w:val="0"/></w:num><w:num w:numId="2"><w:abstractNumId w:val="1"/></w:num>"#.to_string(),
    ]
    .concat();
    let item = |num: u32, tabs: &str| {
        format!(
            r#"<w:p><w:pPr><w:numPr><w:ilvl w:val="0"/><w:numId w:val="{num}"/></w:numPr>{tabs}</w:pPr><w:r><w:t>Text</w:t></w:r></w:p>"#
        )
    };
    let clear = r#"<w:tabs><w:tab w:val="clear" w:pos="600"/></w:tabs>"#;
    let body = [item(1, ""), item(2, ""), item(2, clear)].concat();
    let path = docx_with_lists("after-number.docx", &body, "", "", &numbering);
    for _ in 0..2 {
        let mut s = open_document(&path).unwrap();
        let starts = text_starts(&mut s);
        for (x, want) in starts.iter().zip([25.0, 30.0, 72.0]) {
            assert!((x - want).abs() < 0.1, "{starts:?}");
        }
        saving::save(&mut s, &path).unwrap();
    }
    std::fs::remove_file(path).unwrap();
}

#[test]
fn a_box_takes_the_sides_it_does_not_say_from_the_style_also_after_saving() {
    // Word takes each side of a box on its own: an unsaid one comes from the style.
    let side = |name: &str, sz: u8| {
        format!(r#"<w:{name} w:val="single" w:sz="{sz}" w:space="4" w:color="auto"/>"#)
    };
    let all = ["top", "left", "bottom", "right"]
        .map(|n| side(n, 8))
        .concat();
    let styles = format!(
        r#"<w:style w:type="paragraph" w:styleId="Base"><w:name w:val="Base"/><w:basedOn w:val="Normal"/><w:pPr><w:pBdr>{all}</w:pBdr></w:pPr></w:style><w:style w:type="paragraph" w:styleId="Boxed"><w:name w:val="Boxed"/><w:basedOn w:val="Base"/><w:pPr><w:pBdr>{}</w:pBdr></w:pPr></w:style>"#,
        side("top", 16)
    );
    let body = format!(
        r#"<w:p><w:pPr><w:pStyle w:val="Boxed"/><w:pBdr>{}<w:bottom w:val="nil"/></w:pBdr></w:pPr><w:r><w:t>Boxed</w:t></w:r></w:p>"#,
        side("left", 24)
    );
    let widths = |s: &Session| {
        let path = &s.doc.para_paths(StoryRef::Body)[0];
        let b = s
            .doc
            .para(StoryRef::Body, path)
            .unwrap()
            .props
            .borders
            .unwrap();
        [b.top, b.left, b.bottom, b.right].map(|b| b.filter(|b| b.is_visible()).map(|b| b.width))
    };
    let path = docx("box.docx", &body, &styles, "");
    let mut s = open_document(&path).unwrap();
    assert_eq!(widths(&s), [Some(2.0), Some(3.0), None, Some(1.0)]);
    // A side taken away in Leaf doesn't come back from the style.
    let at = s.doc.para_paths(StoryRef::Body)[0].clone();
    s.doc
        .para_mut(StoryRef::Body, &at)
        .unwrap()
        .props
        .borders
        .as_mut()
        .unwrap()
        .right = None;
    let copy = file("box-copy.docx");
    saving::save(&mut s, &copy).unwrap();
    assert_eq!(
        widths(&open_document(&copy).unwrap()),
        [Some(2.0), Some(3.0), None, None]
    );
    for f in [path, copy] {
        std::fs::remove_file(f).unwrap();
    }
}
