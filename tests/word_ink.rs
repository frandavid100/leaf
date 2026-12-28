//! Ink drawn by hand in Word is as large as Word draws it, pen included, and survives saving.
use serde_json::json;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use wordcraft_doc::{Document, InlineObject, graphic::GraphicItem};
use wordcraft_gnome::{open_document, saving};

const OFFICE: &str = "http://schemas.microsoft.com/office/word/2010";
const RELATIONSHIP: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
const INK: &str = r#"<ink xmlns="http://www.w3.org/2003/InkML"><trace>0 0, 1 1</trace></ink>"#;

fn folder() -> PathBuf {
    static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let p = std::env::temp_dir().join(format!(
        "leaf-ink-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
    ));
    std::fs::create_dir_all(&p).unwrap();
    p
}

/// A paragraph holding ink of `size` EMU, whose picture is `picture` points wide and high.
fn ink(size: u32, picture: f32) -> String {
    format!(
        r#"<w:p><w:r><mc:AlternateContent><mc:Choice Requires="wpi"><w:drawing><wp:inline><wp:extent cx="{size}" cy="{size}"/><wp:effectExtent l="57150" t="57150" r="57150" b="57150"/><wp:docPr id="1" name="Ink"/><a:graphic><a:graphicData uri="{OFFICE}/wordprocessingInk"><w14:contentPart r:id="rInk"><w14:xfrm><a:off x="0" y="0"/><a:ext cx="{size}" cy="{size}"/></w14:xfrm></w14:contentPart></a:graphicData></a:graphic></wp:inline></w:drawing></mc:Choice><mc:Fallback><w:pict><v:shape style="width:{picture}pt;height:{picture}pt"><v:imagedata r:id="rPreview"/></v:shape></w:pict></mc:Fallback></mc:AlternateContent></w:r></w:p>"#
    )
}

/// A group 100 points wide with ink of 40 points at 20, its picture 3 points larger all around.
fn grouped_ink() -> String {
    format!(
        r#"<w:p><w:r><w:drawing><wp:inline><wp:extent cx="1270000" cy="1270000"/><wp:docPr id="4" name="Group"/><a:graphic><a:graphicData uri="{OFFICE}/wordprocessingGroup"><wpg:wgp><wpg:cNvGrpSpPr/><wpg:grpSpPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="1270000" cy="1270000"/><a:chOff x="0" y="0"/><a:chExt cx="1270000" cy="1270000"/></a:xfrm></wpg:grpSpPr><mc:AlternateContent><mc:Choice Requires="wpi"><w14:contentPart r:id="rInk"><w14:nvContentPartPr><w14:cNvPr id="5" name="Ink"/><w14:cNvContentPartPr/></w14:nvContentPartPr><w14:xfrm><a:off x="254000" y="254000"/><a:ext cx="508000" cy="508000"/></w14:xfrm></w14:contentPart></mc:Choice><mc:Fallback><pic:pic><pic:nvPicPr><pic:cNvPr id="5" name="Ink"/><pic:cNvPicPr/></pic:nvPicPr><pic:blipFill><a:blip r:embed="rPreview"/></pic:blipFill><pic:spPr><a:xfrm><a:off x="215900" y="215900"/><a:ext cx="584200" cy="584200"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom></pic:spPr></pic:pic></mc:Fallback></mc:AlternateContent></wpg:wgp></a:graphicData></a:graphic></wp:inline></w:drawing></w:r></w:p>"#
    )
}

fn fixture(path: &Path, body: &str) {
    let package = "http://schemas.openxmlformats.org/package/2006";
    let drawing = "http://schemas.openxmlformats.org/drawingml/2006";
    let parts = [
        (
            "[Content_Types].xml",
            format!(
                r#"<Types xmlns="{package}/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="png" ContentType="image/png"/><Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/><Override PartName="/word/ink/ink1.xml" ContentType="application/inkml+xml"/></Types>"#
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
                r#"<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" xmlns:r="{RELATIONSHIP}" xmlns:wp="{drawing}/wordprocessingDrawing" xmlns:a="{drawing}/main" xmlns:pic="{drawing}/picture" xmlns:mc="http://schemas.openxmlformats.org/markup-compatibility/2006" xmlns:wpg="{OFFICE}/wordprocessingGroup" xmlns:wpi="{OFFICE}/wordprocessingInk" xmlns:w14="{OFFICE}/wordml" xmlns:v="urn:schemas-microsoft-com:vml"><w:body><w:p><w:r><w:t>Texto</w:t></w:r></w:p>{body}</w:body></w:document>"#
            ),
        ),
        (
            "word/_rels/document.xml.rels",
            format!(
                r#"<Relationships xmlns="{package}/relationships"><Relationship Id="rInk" Type="{RELATIONSHIP}/customXml" Target="ink/ink1.xml"/><Relationship Id="rPreview" Type="{RELATIONSHIP}/image" Target="media/preview.png"/></Relationships>"#
            ),
        ),
        ("word/ink/ink1.xml", INK.into()),
        ("word/media/preview.png", "preview".into()),
    ];
    let mut zip = zip::ZipWriter::new(std::fs::File::create(path).unwrap());
    for (name, text) in parts {
        zip.start_file(name, zip::write::SimpleFileOptions::default())
            .unwrap();
        zip.write_all(text.as_bytes()).unwrap();
    }
    zip.finish().unwrap();
}

/// Of each piece of ink, how much larger than its strokes its picture is on each side.
fn pens(doc: &Document) -> Vec<[f32; 4]> {
    fn of(o: &InlineObject, out: &mut Vec<[f32; 4]>) {
        match o {
            InlineObject::Graphic { w, h, graphic, .. } => {
                let [GraphicItem::Image { rect, media }] = &graphic.items[..] else {
                    panic!("ink without its picture")
                };
                assert!(!media.is_empty());
                let [x, y, pw, ph] = *rect;
                out.push([-x, -y, x + pw - w, y + ph - h]);
            }
            InlineObject::Group { children, .. } => children.iter().for_each(|c| of(&c.obj, out)),
            _ => {}
        }
    }
    let mut out = Vec::new();
    for p in doc.body.iter().filter_map(|b| b.as_para()) {
        p.objects.iter().for_each(|o| of(o, &mut out));
    }
    out
}

fn assert_pens(doc: &Document, expected: &[f32]) {
    let found = pens(doc);
    assert_eq!(found.len(), expected.len());
    for (sides, pen) in found.iter().zip(expected) {
        assert!(
            sides.iter().all(|s| (s - pen).abs() < 0.05),
            "{sides:?} instead of {pen}"
        );
    }
}

#[test]
fn the_pen_counts_in_the_size_of_ink_and_survives_saving() {
    let dir = folder();
    let path = dir.join("tinta.docx");
    // A dot, a drawing, ink whose picture has a nonsensical size, and ink in a group.
    let body = [
        ink(360, 6.03),
        ink(1_270_000, 104.0),
        ink(1_270_000, 9000.0),
        grouped_ink(),
    ]
    .concat();
    fixture(&path, &body);
    let expected = [3.0, 2.0, 0.0, 3.0];
    for step in ["una.docx", "dos.docx"] {
        let from = if step == "una.docx" {
            path.clone()
        } else {
            dir.join("una.docx")
        };
        let mut s = open_document(&from).unwrap();
        assert_pens(&s.doc, &expected);
        s.run("text.insert", &json!({"text":"Más "})).unwrap();
        let saved = dir.join(step);
        saving::save(&mut s, &saved).unwrap();
        assert_pens(&open_document(&saved).unwrap().doc, &expected);
        let mut zip = zip::ZipArchive::new(std::fs::File::open(&saved).unwrap()).unwrap();
        let ink = (0..zip.len())
            .map(|i| zip.by_index(i).unwrap().name().unwrap().into_owned())
            .find(|n| n.starts_with("word/ink/"))
            .unwrap();
        let mut kept = String::new();
        zip.by_name(&ink)
            .unwrap()
            .read_to_string(&mut kept)
            .unwrap();
        assert_eq!(kept, INK);
    }
    std::fs::remove_dir_all(dir).unwrap();
}
