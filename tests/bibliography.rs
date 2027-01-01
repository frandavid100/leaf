//! What Word keeps about the sources of a document, and its bibliography, survive saving.
use serde_json::json;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use wordcraft_gnome::{open_document, saving};

const RELATIONSHIP: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
const SOURCES: &str = "http://schemas.openxmlformats.org/officeDocument/2006/bibliography";
/// A report, a web page and a chapter, as Word writes them.
const REPORT: &str = "<b:Source><b:Tag>Nic10</b:Tag><b:SourceType>Report</b:SourceType><b:Guid>{5C2D}</b:Guid><b:Author><b:Author><b:Corporate>NICE</b:Corporate></b:Author></b:Author><b:Title>Lower urinary tract symptoms</b:Title><b:Year>2010</b:Year><b:Institution>National Institute</b:Institution><b:ThesisType>Guidance</b:ThesisType><b:RefOrder>2</b:RefOrder></b:Source>";
const PAGE: &str = "<b:Source><b:Tag>Dep20</b:Tag><b:SourceType>DocumentFromInternetSite</b:SourceType><b:Guid>{77AB}</b:Guid><b:LCID>en-GB</b:LCID><b:Title>Recording attendance</b:Title><b:InternetSiteTitle>Gov.UK</b:InternetSiteTitle><b:Year>2020</b:Year><b:URL>https://example.org/a?b=1&amp;c=2</b:URL></b:Source>";
const CHAPTER: &str = "<b:Source><b:Tag>Per99</b:Tag><b:SourceType>BookSection</b:SourceType><b:Author><b:Author><b:NameList><b:Person><b:Last>Pérez</b:Last><b:First>Ana</b:First></b:Person></b:NameList></b:Author><b:Translator><b:NameList><b:Person><b:Last>Smith</b:Last><b:First>Jo</b:First></b:Person></b:NameList></b:Translator><b:BookAuthor><b:NameList><b:Person><b:Last>Gil</b:Last><b:First>Eva</b:First></b:Person></b:NameList></b:BookAuthor></b:Author><b:Title>Hornos</b:Title><b:BookTitle>Cerámica</b:BookTitle><b:Year>1999</b:Year></b:Source>";
const LIST: &str = r#"<w:sdt><w:sdtPr><w:id w:val="9"/><w:bibliography/></w:sdtPr><w:sdtContent><w:p><w:pPr><w:pStyle w:val="Bibliography"/></w:pPr><w:r><w:fldChar w:fldCharType="begin"/></w:r><w:r><w:instrText xml:space="preserve"> BIBLIOGRAPHY </w:instrText></w:r><w:r><w:fldChar w:fldCharType="separate"/></w:r><w:r><w:t xml:space="preserve">First. (2010). </w:t></w:r><w:r><w:rPr><w:i/></w:rPr><w:t>Lower</w:t></w:r></w:p><w:p><w:pPr><w:pStyle w:val="Bibliography"/></w:pPr><w:r><w:t>Second.</w:t></w:r></w:p><w:p><w:r><w:fldChar w:fldCharType="end"/></w:r></w:p></w:sdtContent></w:sdt>"#;

fn folder() -> PathBuf {
    static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let p = std::env::temp_dir().join(format!(
        "leaf-bibliography-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
    ));
    std::fs::create_dir_all(&p).unwrap();
    p
}

fn fixture(path: &Path, body: &str, sources: &str) {
    let package = "http://schemas.openxmlformats.org/package/2006";
    let word = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";
    let parts = [
        (
            "[Content_Types].xml",
            format!(
                r#"<Types xmlns="{package}/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/></Types>"#
            ),
        ),
        (
            "_rels/.rels",
            format!(
                r#"<Relationships xmlns="{package}/relationships"><Relationship Id="rId1" Type="{RELATIONSHIP}/officeDocument" Target="word/document.xml"/></Relationships>"#
            ),
        ),
        (
            "word/document.xml",
            format!(
                r#"<w:document xmlns:w="{word}"><w:body><w:p><w:r><w:t>Text</w:t></w:r></w:p>{body}<w:p><w:r><w:t>After</w:t></w:r></w:p></w:body></w:document>"#
            ),
        ),
        (
            "word/_rels/document.xml.rels",
            format!(
                r#"<Relationships xmlns="{package}/relationships"><Relationship Id="rId1" Type="{RELATIONSHIP}/customXml" Target="../customXml/item1.xml"/></Relationships>"#
            ),
        ),
        (
            "customXml/item1.xml",
            format!(
                r#"<b:Sources SelectedStyle="\APASixthEditionOfficeOnline.xsl" StyleName="APA" Version="6" xmlns:b="{SOURCES}" xmlns="{SOURCES}">{sources}</b:Sources>"#
            ),
        ),
    ];
    let mut zip = zip::ZipWriter::new(std::fs::File::create(path).unwrap());
    for (name, text) in parts {
        zip.start_file(name, zip::write::SimpleFileOptions::default())
            .unwrap();
        zip.write_all(text.as_bytes()).unwrap();
    }
    zip.finish().unwrap();
}

/// The parts of a saved document whose name passes `wanted`.
fn parts(path: &Path, wanted: impl Fn(&str) -> bool) -> Vec<String> {
    let mut zip = zip::ZipArchive::new(std::fs::File::open(path).unwrap()).unwrap();
    let names: Vec<String> = zip.file_names().map(|n| n.unwrap().into_owned()).collect();
    let mut out = Vec::new();
    for name in names.iter().filter(|n| wanted(n)) {
        let mut text = String::new();
        zip.by_name(name)
            .unwrap()
            .read_to_string(&mut text)
            .unwrap();
        out.push(text);
    }
    out
}

/// The stores of sources of a saved document.
fn stores(path: &Path) -> Vec<String> {
    let mut found = parts(path, |n| n.starts_with("customXml/item"));
    found.retain(|x| x.contains("<b:Sources"));
    found
}

fn saved(body: &str, sources: &str, edit: &[(&str, serde_json::Value)]) -> PathBuf {
    let folder = folder();
    let (from, to) = (folder.join("from.docx"), folder.join("to.docx"));
    fixture(&from, body, sources);
    let mut s = open_document(&from).unwrap();
    s.run("text.insert", &json!({"text": "New. "})).unwrap();
    for (command, args) in edit {
        s.run(command, args).unwrap();
    }
    saving::save(&mut s, &to).unwrap();
    to
}

#[test]
fn sources_keep_what_leaf_does_not_show() {
    let to = saved("", &[REPORT, PAGE, CHAPTER].concat(), &[]);
    let stores = stores(&to);
    assert_eq!(stores.len(), 1);
    for source in [REPORT, PAGE, CHAPTER] {
        assert!(stores[0].contains(source), "{}", stores[0]);
    }
    assert!(
        stores[0].contains(
            r#"SelectedStyle="\APASixthEditionOfficeOnline.xsl" StyleName="APA" Version="6""#
        ),
        "{}",
        stores[0]
    );
}

#[test]
fn an_edited_source_keeps_the_rest_of_its_fields() {
    let edit = json!({"add": {"tag": "Dep20", "kind": "website", "title": "Recording", "year": "2021", "url": "https://example.org/a"}});
    let to = saved(
        "",
        &[REPORT, PAGE].concat(),
        &[
            ("references.sources", edit),
            ("references.citationStyle", json!({"style": "MLA"})),
        ],
    );
    let store = stores(&to).remove(0);
    assert!(store.contains(REPORT), "{store}");
    for kept in [
        "<b:Title>Recording</b:Title>",
        "<b:Year>2021</b:Year>",
        "<b:SourceType>DocumentFromInternetSite</b:SourceType>",
        "<b:Guid>{77AB}</b:Guid>",
        "<b:InternetSiteTitle>Gov.UK</b:InternetSiteTitle>",
        r#"StyleName="MLA""#,
    ] {
        assert!(store.contains(kept), "{kept}: {store}");
    }
    assert!(!store.contains("Recording attendance") && !store.contains("APASixth"));
}

#[test]
fn an_edited_chapter_keeps_the_people_leaf_does_not_show() {
    let edit = json!({"add": {"tag": "Per99", "kind": "bookSection", "author": "Pérez, Ana", "title": "Kilns", "year": "1999"}});
    let to = saved("", CHAPTER, &[("references.sources", edit)]);
    let store = stores(&to).remove(0);
    for kept in [
        "<b:Title>Kilns</b:Title>",
        "<b:BookTitle>Cerámica</b:BookTitle>",
        "<b:BookAuthor><b:NameList><b:Person><b:Last>Gil</b:Last>",
        "<b:Translator><b:NameList><b:Person><b:Last>Smith</b:Last>",
    ] {
        assert_eq!(store.matches(kept).count(), 1, "{kept}: {store}");
    }
}

/// Word gives every document an empty store; one with sources beside it would be ignored.
#[test]
fn sources_added_to_an_empty_store_take_its_place() {
    let add =
        json!({"add": {"kind": "book", "author": "Gil, Eva", "title": "Barro", "year": "2001"}});
    let to = saved("", "", &[("references.sources", add)]);
    let found = stores(&to);
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(found[0].contains("<b:Title>Barro</b:Title>"));
    assert_eq!(stores(&saved("", "", &[])).len(), 1);
}

/// Its field went empty, with the entries after it: updating it in Word repeated the whole list.
#[test]
fn a_bibliography_stays_inside_its_field() {
    let to = saved(LIST, REPORT, &[]);
    let document = parts(&to, |n| n == "word/document.xml").remove(0);
    let at = |what: &str| {
        document
            .find(what)
            .unwrap_or_else(|| panic!("{what}: {document}"))
    };
    let (separate, end) = (
        at(r#"w:fldCharType="separate""#),
        at(r#"w:fldCharType="end""#),
    );
    for entry in ["First. (2010). ", ">Lower<", "Second."] {
        assert!(
            separate < at(entry) && at(entry) < end,
            "{entry}: {document}"
        );
    }
    assert!(at("After") > end);
    assert!(document.contains("<w:bibliography/>"), "{document}");
    assert!(document[separate..end].contains("<w:i/>"), "{document}");
}

/// Every save brings fields up to date, and the engine reads one source of each citation.
#[test]
fn saving_and_updating_keep_every_source_of_a_citation() {
    let field = |instr: &str, result: &str| {
        format!(r#"<w:fldSimple w:instr=" {instr} "><w:r><w:t>{result}</w:t></w:r></w:fldSimple>"#)
    };
    let body = format!(
        "<w:p>{}{}</w:p>{LIST}",
        field("PAGE", "1"),
        field(
            r"CITATION Nic10 \l 2057 \m Dep20",
            "(NICE, 2010; Recording, 2020)"
        )
    );
    for update in [false, true] {
        let folder = folder();
        let (from, to) = (folder.join("from.docx"), folder.join("to.docx"));
        fixture(&from, &body, &[REPORT, PAGE].concat());
        let mut s = open_document(&from).unwrap();
        s.run("text.insert", &json!({"text": "New. "})).unwrap();
        if update {
            wordcraft_gnome::references::update(&mut s).unwrap();
        }
        saving::save(&mut s, &to).unwrap();
        let document = parts(&to, |n| n == "word/document.xml").remove(0);
        for kept in [">(NICE, 2010; Recording, 2020)<", ">Lower<", "Second."] {
            assert!(document.contains(kept), "{kept}: {document}");
        }
        assert!(stores(&to)[0].contains(REPORT));
        assert!(!document.contains("fldLock"), "{document}");
    }
}
