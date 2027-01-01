//! Files, equations and controls behind a picture: a storage of the `ObjectPool` built in code.

use std::io::Write;

use craft_wordmodel::Document;
use craft_wordmodel::graphic::Embedded;
use craft_wordmodel::para::InlineObject;

use super::{StructSpec, grpprl, picf_with_png, read, struct_doc, structured_spec};
use crate::Unread;

const ID: u32 = 1_234_567;
const CLASS: &str = "00020820-0000-0000-C000-000000000046";

/// A document whose one field, with the code `instr`, shows a picture and names the object [`ID`],
/// and whose pool has `streams` under that number, if any.
fn with_object(instr: &str, streams: &[(&str, &[u8])]) -> Vec<u8> {
    let text: &'static str = Box::leak(format!("A\u{13}{instr}\u{14}\u{1}\u{15}B\r").into_boxed_str());
    let separator = instr.chars().count() as u32 + 2;
    let spec = StructSpec {
        data_stream: picf_with_png(64),
        chpx_runs: vec![
            (0, Vec::new()),
            (separator, grpprl(&[(0x6A03, &ID.to_le_bytes()), (0x080A, &[1]), (0x0855, &[1])])),
            (separator + 1, grpprl(&[(0x6A03, &0u32.to_le_bytes()), (0x0855, &[1])])),
            (separator + 2, Vec::new()),
        ],
        ..structured_spec(text, text.chars().count() as u32)
    };
    let mut file = cfb::CompoundFile::open(std::io::Cursor::new(struct_doc(&spec))).expect("a compound file");
    if !streams.is_empty() {
        let pool = format!("/ObjectPool/_{ID}");
        file.create_storage_all(&pool).expect("storage");
        file.set_storage_clsid(&pool, CLASS.parse().expect("class")).expect("class");
        for (name, bytes) in streams {
            file.create_stream(format!("{pool}/{name}")).expect("stream").write_all(bytes).expect("write");
        }
    }
    file.into_inner().into_inner()
}

/// The object of the only picture of `doc`, which must be all there is of its field.
fn object(doc: &Document) -> &Embedded {
    let p = doc.body.first().and_then(|b| b.as_para()).expect("paragraph");
    assert_eq!(p.text, "A\u{FFFC}B");
    match p.objects.as_slice() {
        [InlineObject::Image { ole: Some(object), .. }] => object,
        other => panic!("{other:?}"),
    }
}

fn part<'a>(doc: &'a Document, object: &Embedded, kind: &str) -> &'a [u8] {
    let r = object.refs.iter().find(|r| r.kind.ends_with(kind)).expect("relationship");
    doc.passthrough.get(&r.target).expect("part")
}

/// The object is its storage, whole and with its class, and is still there once saved as DOCX.
#[test]
fn an_embedded_file_is_kept_behind_its_picture() {
    let file = with_object("EMBED Excel.Sheet.8", &[("Workbook", b"cells"), ("\u{3}ObjInfo", &[0x40, 0, 3, 0])]);
    assert_eq!(crate::unread(&file, None).expect("opens"), Unread::default());
    let doc = read(&file).expect("opens");
    let saved = craft_docx::read(&craft_docx::write(&doc).expect("saves")).expect("reopens");
    for doc in [&doc, &saved] {
        let object = object(doc);
        assert!(object.xml.contains("Excel.Sheet.8") && object.xml.contains("\"Icon\""), "{}", object.xml);
        let mut kept = cfb::CompoundFile::open(std::io::Cursor::new(part(doc, object, "/oleObject"))).expect("a compound file");
        assert_eq!(kept.root_entry().clsid().to_string().to_uppercase(), CLASS);
        let mut cells = String::new();
        std::io::Read::read_to_string(&mut kept.open_stream("/Workbook").expect("stream"), &mut cells).expect("read");
        assert_eq!(cells, "cells");
        assert!(part(doc, object, "/image").starts_with(b"\x89PNG"));
    }
}

/// A file of Office 2007 or later is a part as it is.
#[test]
fn a_package_is_kept_as_its_own_file() {
    let package = b"PK\x03\x04 and the rest";
    let file = with_object("EMBED Word.Document.12 \\s", &[("Package", package)]);
    let doc = read(&file).expect("opens");
    assert_eq!(part(&doc, object(&doc), "/package"), package);
}

/// A control keeps its name and its state, stored as a stream or as a storage.
#[test]
fn a_control_is_kept_with_its_name() {
    let name: Vec<u8> = "Agree\0".encode_utf16().flat_map(u16::to_le_bytes).collect();
    for (flags, stream, how) in [(0x10, "contents", "persistStorage"), (0x30, "\u{3}OCXDATA", "persistStream")] {
        let file = with_object("CONTROL Forms.CheckBox.1 \\s", &[("\u{3}ObjInfo", &[0, flags, 3, 0]), ("\u{3}OCXNAME", &name), (stream, b"on")]);
        assert_eq!(crate::unread(&file, None).expect("opens"), Unread::default());
        let doc = read(&file).expect("opens");
        let saved = craft_docx::read(&craft_docx::write(&doc).expect("saves")).expect("reopens");
        for doc in [&doc, &saved] {
            let object = object(doc);
            assert!(object.xml.contains("w:name=\"Agree\""), "{}", object.xml);
            let xml = String::from_utf8_lossy(part(doc, object, "/control"));
            assert!(xml.contains(how) && xml.contains(CLASS), "{xml}");
            assert!(doc.passthrough.iter().any(|(name, _)| name.contains("activeX") && name.ends_with(".bin")));
        }
    }
}

/// What can't be kept counts as lost, except an object that the file itself lacks.
#[test]
fn an_object_that_stays_out_is_told() {
    let lost = |instr: &str, streams: &[(&str, &[u8])]| crate::unread(&with_object(instr, streams), None).expect("opens");
    assert_eq!(lost("EMBED Excel.Sheet.8", &[]), Unread::default());
    // A link, and a file where a control should be.
    let link: &[(&str, &[u8])] = &[("\u{3}ObjInfo", &[0x10, 0, 3, 0])];
    assert_eq!(lost("EMBED Excel.Sheet.8", link), Unread { embedded: 1, ..Default::default() });
    assert_eq!(lost("EMBED Equation.3", link), Unread { equations: 1, ..Default::default() });
    assert_eq!(lost("CONTROL Forms.CheckBox.1", &[("contents", b"on")]), Unread { form_fields: 1, ..Default::default() });
}
