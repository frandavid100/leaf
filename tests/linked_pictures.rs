//! A DOCX picture that is only linked to a file outside the document survives being saved.
use serde_json::json;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use wordcraft_engine::Session;
use wordcraft_gnome::losses::{self, Part};
use wordcraft_gnome::{open_document, pdf_export, pictures, saving};

const RELATIONSHIP: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";

fn folder() -> PathBuf {
    static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let p = std::env::temp_dir().join(format!(
        "leaf-linked-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
    ));
    std::fs::create_dir_all(&p).unwrap();
    p
}

fn picture(source: &str, id: &str) -> String {
    format!(
        r#"<pic:pic><pic:nvPicPr><pic:cNvPr id="0" name="p"/><pic:cNvPicPr/></pic:nvPicPr><pic:blipFill><a:blip {source}="{id}"/><a:srcRect l="10000"/><a:stretch><a:fillRect/></a:stretch></pic:blipFill><pic:spPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="1270000" cy="635000"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom></pic:spPr></pic:pic>"#
    )
}

fn drawing(kind: &str, content: &str) -> String {
    format!(
        r#"<w:p><w:r><w:drawing><wp:inline><wp:extent cx="1270000" cy="635000"/><wp:docPr id="7" name="Foto" descr="Una foto"/><a:graphic><a:graphicData uri="http://schemas.microsoft.com/office/word/2010/{kind}">{content}</a:graphicData></a:graphic></wp:inline></w:drawing></w:r></w:p>"#
    )
}

/// A picture for each way a DOCX can point outside itself.
fn fixture(path: &Path) {
    let body = [
        drawing("picture", &picture("r:link", "rId1")),
        drawing("picture", &picture("r:embed", "rId2")),
        drawing(
            "wordprocessingGroup",
            &format!(
                r#"<wpg:wgp><wpg:cNvGrpSpPr/><wpg:grpSpPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="1270000" cy="635000"/><a:chOff x="0" y="0"/><a:chExt cx="1270000" cy="635000"/></a:xfrm></wpg:grpSpPr>{}</wpg:wgp>"#,
                picture("r:link", "rId3")
            ),
        ),
        r#"<w:p><w:r><w:pict><v:shape style="width:100pt;height:50pt"><v:imagedata r:href="rId4"/></v:shape></w:pict></w:r></w:p>"#.into(),
    ]
    .concat();
    let document = format!(
        r#"<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" xmlns:r="{RELATIONSHIP}" xmlns:wp="http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:pic="http://schemas.openxmlformats.org/drawingml/2006/picture" xmlns:wpg="http://schemas.microsoft.com/office/word/2010/wordprocessingGroup" xmlns:v="urn:schemas-microsoft-com:vml"><w:body><w:p><w:r><w:t>Texto</w:t></w:r></w:p>{body}</w:body></w:document>"#
    );
    let links: String = targets()
        .iter()
        .enumerate()
        .map(|(i, target)| {
            format!(
                r#"<Relationship Id="rId{}" Type="{RELATIONSHIP}/image" Target="{}" TargetMode="External"/>"#,
                i + 1,
                target.replace('&', "&amp;")
            )
        })
        .collect();
    let package = "http://schemas.openxmlformats.org/package/2006";
    let parts = [
        (
            "[Content_Types].xml",
            format!(
                r#"<Types xmlns="{package}/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/></Types>"#
            ),
        ),
        (
            "_rels/.rels",
            format!(
                r#"<Relationships xmlns="{package}/relationships"><Relationship Id="rId1" Type="{RELATIONSHIP}/officeDocument" Target="word/document.xml"/></Relationships>"#
            ),
        ),
        ("word/document.xml", document),
        (
            "word/_rels/document.xml.rels",
            format!(r#"<Relationships xmlns="{package}/relationships">{links}</Relationships>"#),
        ),
    ];
    let mut zip = zip::ZipWriter::new(std::fs::File::create(path).unwrap());
    for (name, xml) in parts {
        zip.start_file(name, zip::write::SimpleFileOptions::default())
            .unwrap();
        zip.write_all(xml.as_bytes()).unwrap();
    }
    zip.finish().unwrap();
}

fn targets() -> [&'static str; 4] {
    [
        "file:///no-existe/una%20foto.png",
        "https://example.invalid/foto.png?a=1&b=2",
        r"C:\Fotos\grupo.png",
        "../fotos/antigua.png",
    ]
}

fn part(package: &Path, name: &str) -> String {
    let mut zip = zip::ZipArchive::new(std::fs::File::open(package).unwrap()).unwrap();
    let mut xml = String::new();
    zip.by_name(name).unwrap().read_to_string(&mut xml).unwrap();
    xml
}

fn assert_kept(path: &Path) {
    let document = part(path, "word/document.xml");
    assert_eq!(document.matches("<pic:pic").count(), 4, "{document}");
    assert_eq!(document.matches("r:link=").count(), 4, "{document}");
    assert!(!document.contains("r:embed="), "{document}");
    assert!(document.contains(r#"l="10000""#) && document.contains("Una foto"));
    let links = part(path, "word/_rels/document.xml.rels");
    for target in targets() {
        let link = format!(
            r#"Target="{}" TargetMode="External""#,
            target.replace('&', "&amp;")
        );
        assert_eq!(links.matches(&link).count(), 1, "{target}: {links}");
    }
}

#[test]
fn linked_pictures_survive_editing_and_saving() {
    let dir = folder();
    let original = dir.join("original.docx");
    fixture(&original);
    let mut s = open_document(&original).unwrap();
    assert!(pictures::has_linked(&s.doc));
    s.run("text.insert", &json!({"text":"Más "})).unwrap();
    let first = dir.join("una.docx");
    saving::save(&mut s, &first).unwrap();
    assert_kept(&first);
    // And again from what Leaf wrote.
    let mut again = open_document(&first).unwrap();
    let second = dir.join("dos.docx");
    again.run("text.insert", &json!({"text":"Y "})).unwrap();
    saving::save(&mut again, &second).unwrap();
    assert_kept(&second);
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn linked_pictures_travel_with_copy_and_paste() {
    let dir = folder();
    let original = dir.join("original.docx");
    fixture(&original);
    let fragment = open_document(&original).unwrap().doc.body_fragment();
    let mut to = Session::new(wordcraft_doc::Document::new());
    let at = to.sel.focus.clone();
    to.doc.insert_fragment(&at, &fragment).unwrap();
    assert!(pictures::has_linked(&to.doc));
    let path = dir.join("copia.docx");
    saving::save(&mut to, &path).unwrap();
    assert_kept(&path);
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn odt_keeps_linked_pictures_and_pdf_says_it_cannot() {
    let dir = folder();
    let original = dir.join("original.docx");
    fixture(&original);
    let mut s = open_document(&original).unwrap();
    let odt = dir.join("texto.odt");
    saving::save(&mut s, &odt).unwrap();
    assert_eq!(losses::only_for_leaf(&s.doc), [Part::LinkedPictures]);
    let back = dir.join("vuelta.docx");
    saving::save(&mut open_document(&odt).unwrap(), &back).unwrap();
    assert_kept(&back);
    let missing = pdf_export::export_if_complete(&mut s, &dir.join("texto.pdf"))
        .unwrap()
        .expect("the PDF lacks the linked pictures");
    assert_eq!(missing.pictures, 4);
    std::fs::remove_dir_all(dir).unwrap();
}
