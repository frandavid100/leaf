//! Embedded files, equations and controls: an `EMBED` or `CONTROL` field whose separator names
//! a storage of the `ObjectPool` (`sprmCPicLocation` with `sprmCFOle2`, [MS-DOC] §2.6.1) and whose
//! result is the object's picture. Kept as a DOCX keeps them, the `w:object` of the picture with
//! its parts, so that saving as DOCX writes the object and not only its picture.

use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap};
use std::fmt::Write as _;
use std::sync::Arc;

use craft_cfb::{CompoundFile, EntryKind, NodeId, Version, Writer};
use craft_wordmodel::Document;
use craft_wordmodel::graphic::{Embedded, EmbeddedRef};
use craft_wordmodel::para::InlineObject;

use crate::{C_OLE2, sprm};

/// Most objects kept of one document: each has up to three parts, and the DOCX writer keeps 4,096.
const MAX_OBJECTS: usize = 1_300;
/// Most bytes of objects kept of one document, all together.
const MAX_BYTES: u64 = 256 << 20;
/// Most storages and streams in one object, and how deep they may be.
const MAX_ENTRIES: usize = 4_096;
const MAX_DEPTH: usize = 32;

/// The entry of `Document::passthrough` that lists the kept parts: `craft_docx`'s manifest.
const MANIFEST: &str = "wordcraft:embedded.parts";

const REL: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
const BINARY_REL: &str = "http://schemas.microsoft.com/office/2006/relationships/activeXControlBinary";

/// What a field's object is.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Kind {
    File,
    Control,
}

/// A part written for an object: its name, type, bytes and the binary part it uses.
struct Part {
    content_type: &'static str,
    bytes: Arc<Vec<u8>>,
    uses: Option<String>,
}

/// An object read from its storage.
#[derive(Clone)]
struct Object {
    /// Its first part, and the relationship to it.
    part: String,
    rel: &'static str,
    icon: bool,
    /// A control's name.
    name: String,
}

/// The objects met so far, each read once.
#[derive(Default)]
struct State {
    read: HashMap<(u32, Kind), Option<Object>>,
    parts: BTreeMap<String, Part>,
    /// The media entries their pictures are in.
    pictures: Vec<String>,
    bytes: u64,
    shapes: usize,
}

impl State {
    /// Gives `doc` the parts of the objects; `media` has their pictures.
    fn finish(mut self, doc: &mut Document, media: &BTreeMap<String, Arc<Vec<u8>>>) {
        if self.pictures.is_empty() {
            return;
        }
        for key in self.pictures {
            if let Some(bytes) = media.get(&key) {
                let part = Part { content_type: media_type(&key), bytes: Arc::clone(bytes), uses: None };
                self.parts.insert(format!("word/media/{key}"), part);
            }
        }
        let mut manifest = String::new();
        for (name, part) in &self.parts {
            let _ = writeln!(manifest, "P\t{name}\t{}", part.content_type);
        }
        for (name, part) in &self.parts {
            if let Some(binary) = &part.uses {
                let _ = writeln!(manifest, "R\t{name}\trId1\t{BINARY_REL}\t{binary}\tI");
            }
        }
        doc.passthrough.insert(MANIFEST.into(), Arc::new(manifest.into_bytes()));
        doc.passthrough.extend(self.parts.into_iter().map(|(name, part)| (name, part.bytes)));
    }
}

/// The objects of a document, taken from its `ObjectPool` when a field asks for them.
pub(crate) struct Objects<'a> {
    /// None of an encrypted file, whose storages aren't decrypted.
    file: Option<&'a CompoundFile<'a>>,
    pool: Option<usize>,
    state: RefCell<State>,
}

/// The object a field separator with this CHPX names.
pub(crate) fn id(chpx: &[u8]) -> Option<u32> {
    sprm::iter(chpx).any(|p| p.op == C_OLE2 && p.operand.first() == Some(&1)).then(|| crate::pic_location(chpx)).flatten()
}

impl<'a> Objects<'a> {
    /// The objects of `file`.
    pub(crate) fn new(file: &'a CompoundFile<'a>, encrypted: bool) -> Self {
        let file = (!encrypted).then_some(file);
        Objects { file, pool: file.and_then(|f| f.find("ObjectPool").ok()), state: RefCell::default() }
    }

    /// The file doesn't have the object `id` that a field names.
    pub(crate) fn lacks(&self, id: u32) -> bool {
        self.file.is_some() && self.storage(id).is_none()
    }

    fn storage(&self, id: u32) -> Option<usize> {
        let (file, pool) = (self.file?, self.pool?);
        // The number is signed in the names of some files.
        let storage = file.child(pool, &format!("_{id}")).or_else(|| file.child(pool, &format!("_{}", id.cast_signed())))?;
        file.entry(storage).filter(|e| e.kind == EntryKind::Storage).map(|_| storage)
    }

    /// Gives the picture `image` the object `id` of a field whose code is `instr`: whether it
    /// could be read.
    pub(crate) fn attach(&self, image: &mut InlineObject, id: u32, instr: &str) -> bool {
        let InlineObject::Image { media, .. } = image else { return false };
        let mut words = instr.split_whitespace();
        let kind = match words.next() {
            Some(k) if k.eq_ignore_ascii_case("EMBED") => Kind::File,
            Some(k) if k.eq_ignore_ascii_case("CONTROL") => Kind::Control,
            _ => return false,
        };
        let mut program = words.next().unwrap_or_default().trim_matches('"').to_string();
        if words.next().is_some_and(|w| !w.starts_with('\\')) {
            // A program's title instead of its name.
            program = self.program(id).unwrap_or(program);
        }
        let picture_type = media_type(media);
        if picture_type.is_empty() {
            return false;
        }
        let mut state = self.state.borrow_mut();
        let state = &mut *state;
        let object = match state.read.get(&(id, kind)) {
            Some(known) => known.clone(),
            None => {
                let object = self.read(state, id, kind, &program);
                state.read.insert((id, kind), object.clone());
                object
            }
        };
        let Some(object) = object else { return false };
        show(state, image, kind, &object, &program, id);
        true
    }

    /// The program of the object `id`, in its `CompObj` stream ([MS-OLEDS] §2.3.8).
    fn program(&self, id: u32) -> Option<String> {
        let (file, storage) = (self.file?, self.storage(id)?);
        let bytes = file.read_capped(file.child(storage, "\u{1}CompObj")?, 1 << 12).ok()?;
        let counted = |b: &[u8]| {
            let (len, rest) = b.split_first_chunk::<4>()?;
            rest.split_at_checked(u32::from_le_bytes(*len) as usize).map(|(text, rest)| (text.to_vec(), rest.to_vec()))
        };
        let (_, rest) = counted(bytes.get(28..)?)?;
        // The clipboard format: none, a number or a name.
        let rest = match rest.split_first_chunk::<4>()? {
            ([0xFE | 0xFF, 0xFF, 0xFF, 0xFF], rest) => rest.get(4..)?.to_vec(),
            _ => counted(&rest)?.1,
        };
        let (name, _) = counted(&rest)?;
        let name: String = name.iter().take_while(|b| **b != 0).map(|b| char::from(*b)).collect();
        Some(name).filter(|n| !n.is_empty())
    }

    /// Reads the object `id` and keeps its parts.
    fn read(&self, state: &mut State, id: u32, kind: Kind, program: &str) -> Option<Object> {
        let (file, storage) = (self.file?, self.storage(id)?);
        if state.read.len() >= MAX_OBJECTS {
            return None;
        }
        let small = |name: &str| file.child(storage, name).and_then(|at| file.read_capped(at, 1 << 12).ok());
        // ODT ([MS-DOC] §2.9.165): a link, an icon, a control and how it is stored.
        let flags = small("\u{3}ObjInfo").and_then(|b| b.first_chunk().map(|b| u16::from_le_bytes(*b))).unwrap_or(0);
        if flags & 0x10 != 0 || (flags & 0x1000 != 0) != (kind == Kind::Control) {
            return None;
        }
        let at = state.read.len() + 1;
        let mut left = MAX_BYTES.checked_sub(state.bytes)?;
        let room = left;
        let keep = |state: &mut State, name: &str, content_type, bytes, uses| {
            state.parts.insert(name.to_string(), Part { content_type, bytes: Arc::new(bytes), uses });
        };
        let object = match kind {
            Kind::File => return keep_file(state, file, storage, at, program).map(|o| Object { icon: flags & 0x40 != 0, ..o }),
            Kind::Control => {
                let (bytes, persistence) = if flags & 0x2000 != 0 {
                    (take(file, file.child(storage, "\u{3}OCXDATA")?, &mut left)?, "persistStream")
                } else {
                    (copy(file, storage, &mut left)?, "persistStorage")
                };
                let class = class_id(&file.entry(storage)?.clsid);
                let name = small("\u{3}OCXNAME").map(|b| utf16(&b)).unwrap_or_default();
                let (part, binary) = (format!("word/activeX/activeX{at}.xml"), format!("word/activeX/activeX{at}.bin"));
                let xml = format!(
                    concat!(
                        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
                        "\n",
                        r#"<ax:ocx ax:classid="{}" ax:persistence="{}" r:id="rId1" "#,
                        r#"xmlns:ax="http://schemas.microsoft.com/office/2006/activeX" xmlns:r="{}"/>"#,
                    ),
                    class, persistence, REL,
                );
                keep(state, &part, "application/vnd.ms-office.activeX+xml", xml.into_bytes(), Some(binary.clone()));
                keep(state, &binary, "application/vnd.ms-office.activeX", bytes, None);
                Object { part, rel: "control", icon: false, name }
            }
        };
        state.bytes += room - left;
        Some(object)
    }

    /// Gives `doc` the parts of the objects; `media` has their pictures.
    pub(crate) fn finish(self, doc: &mut Document, media: &BTreeMap<String, Arc<Vec<u8>>>) {
        self.state.into_inner().finish(doc, media);
    }
}

/// Gives the picture `image` its object, as a DOCX has it.
fn show(state: &mut State, image: &mut InlineObject, kind: Kind, object: &Object, program: &str, id: u32) {
    let InlineObject::Image { media, w, h, crop, ole, .. } = image else { return };
    let picture = format!("word/media/{media}");
    if !state.pictures.contains(media) {
        state.pictures.push(media.clone());
    }
    state.shapes += 1;
    let shape = format!("_x0000_i{}", 1024 + state.shapes);
    let mut xml = format!(
        concat!(
            r#"<w:object xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" xmlns:r="{rel}" "#,
            r#"xmlns:v="urn:schemas-microsoft-com:vml" xmlns:o="urn:schemas-microsoft-com:office:office" "#,
            r#"xmlns:w10="urn:schemas-microsoft-com:office:word" w:dxaOrig="{dxa}" w:dyaOrig="{dya}">"#,
            r##"<v:shapetype id="_x0000_t75" coordsize="21600,21600" o:spt="75" o:preferrelative="t" "##,
            r#"path="m@4@5l@4@11@9@11@9@5xe" filled="f" stroked="f"><v:stroke joinstyle="miter"/>"#,
            r#"<v:formulas><v:f eqn="if lineDrawn pixelLineWidth 0"/><v:f eqn="sum @0 1 0"/>"#,
            r#"<v:f eqn="sum 0 0 @1"/><v:f eqn="prod @2 1 2"/><v:f eqn="prod @3 21600 pixelWidth"/>"#,
            r#"<v:f eqn="prod @3 21600 pixelHeight"/><v:f eqn="sum @0 0 1"/><v:f eqn="prod @6 1 2"/>"#,
            r#"<v:f eqn="prod @7 21600 pixelWidth"/><v:f eqn="sum @8 21600 0"/>"#,
            r#"<v:f eqn="prod @7 21600 pixelHeight"/><v:f eqn="sum @10 21600 0"/></v:formulas>"#,
            r#"<v:path o:extrusionok="f" gradientshapeok="t" o:connecttype="rect"/>"#,
            r#"<o:lock v:ext="edit" aspectratio="t"/></v:shapetype>"#,
            r##"<v:shape id="{shape}" type="#_x0000_t75" style="width:{w:.2}pt;height:{h:.2}pt" o:ole="">"##,
            r#"<v:imagedata r:id="rId1" o:title=""{crop}/></v:shape>"#,
        ),
        rel = REL,
        shape = shape,
        w = *w,
        h = *h,
        dxa = twips(*w),
        dya = twips(*h),
        crop = crops(crop),
    );
    // Writing to a `String` can't fail.
    let _ = match kind {
        Kind::File => write!(
            xml,
            r#"<o:OLEObject Type="Embed" ProgID="{}" ShapeID="{shape}" DrawAspect="{}" ObjectID="_{id}" r:id="rId2"/>"#,
            attribute(&program),
            if object.icon { "Icon" } else { "Content" },
        ),
        Kind::Control => write!(xml, r#"<w:control r:id="rId2" w:name="{}" w:shapeid="{shape}"/>"#, attribute(&object.name)),
    };
    xml.push_str("</w:object>");
    let reference = |id: &str, kind: String, target: String| EmbeddedRef { id: id.into(), kind, target, external: false };
    *ole = Some(Arc::new(Embedded {
        xml,
        refs: vec![reference("rId1", format!("{REL}/image"), picture), reference("rId2", format!("{REL}/{}", object.rel), object.part.clone())],
    }));
}

/// Objects that come one by one, each as a compound file of its own: those of an RTF file.
#[derive(Default)]
pub struct Embedder {
    state: State,
}

impl Embedder {
    /// Gives the picture `image` the object of `program` that the compound file `data` holds:
    /// whether it could be read.
    pub fn attach(&mut self, image: &mut InlineObject, program: &str, icon: bool, data: &[u8]) -> bool {
        let InlineObject::Image { media, .. } = image else { return false };
        let Ok(file) = CompoundFile::open(data) else { return false };
        if media_type(media).is_empty() || self.state.pictures.len() >= MAX_OBJECTS {
            return false;
        }
        let id = self.state.shapes as u32 + 1;
        let Some(part) = keep_file(&mut self.state, &file, 0, id as usize, program) else { return false };
        show(&mut self.state, image, Kind::File, &Object { icon, ..part }, program, id);
        true
    }

    /// Gives `doc`, which has their pictures, the parts of the objects.
    pub fn finish(self, doc: &mut Document) {
        let media = doc.media.clone();
        self.state.finish(doc, &media);
    }
}

/// Keeps the file that the storage `storage` holds, as the part number `at`.
fn keep_file(state: &mut State, file: &CompoundFile<'_>, storage: usize, at: usize, program: &str) -> Option<Object> {
    let room = MAX_BYTES.checked_sub(state.bytes)?;
    let mut left = room;
    let package = file.child(storage, "Package").zip(package_type(program));
    let (part, rel, content_type, bytes) = match package.and_then(|(at, kind)| Some((take(file, at, &mut left)?, kind))) {
        Some((bytes, (ext, content_type))) if bytes.starts_with(b"PK\x03\x04") => (format!("word/embeddings/object{at}.{ext}"), "package", content_type, bytes),
        _ => {
            let content_type = "application/vnd.openxmlformats-officedocument.oleObject";
            (format!("word/embeddings/oleObject{at}.bin"), "oleObject", content_type, copy(file, storage, &mut left)?)
        }
    };
    state.parts.insert(part.clone(), Part { content_type, bytes: Arc::new(bytes), uses: None });
    state.bytes += room - left;
    Some(Object { part, rel, icon: false, name: String::new() })
}

/// The stream `at`, if `left` has room for it.
fn take(file: &CompoundFile<'_>, at: usize, left: &mut u64) -> Option<Vec<u8>> {
    let bytes = file.read_capped(at, *left).ok()?;
    *left = left.checked_sub(bytes.len() as u64)?;
    Some(bytes)
}

/// The storage `from` as a file of its own, without what Word keeps only to show or print it.
fn copy(file: &CompoundFile<'_>, from: usize, left: &mut u64) -> Option<Vec<u8>> {
    let mut out = Writer::new(Version::V3);
    out.set_clsid(Writer::ROOT, file.entry(from)?.clsid);
    let mut todo: Vec<(usize, NodeId, usize)> = vec![(from, Writer::ROOT, 0)];
    let mut entries = 0usize;
    while let Some((storage, to, depth)) = todo.pop() {
        for &at in &file.entry(storage)?.children {
            let entry = file.entry(at)?;
            entries += 1;
            if entries > MAX_ENTRIES || depth > MAX_DEPTH {
                return None;
            }
            if depth == 0 && matches!(entry.name.as_str(), "\u{3}PRINT" | "\u{3}EPRINT" | "\u{3}META" | "\u{3}PIC" | "\u{3}OCXNAME") {
                continue;
            }
            if entry.kind == EntryKind::Storage {
                let node = out.storage(to, &entry.name, entry.clsid).ok()?;
                todo.push((at, node, depth + 1));
            } else {
                out.stream(to, &entry.name, take(file, at, left)?).ok()?;
            }
        }
    }
    Some(out.finish())
}

/// The extension and type of the file an object of `program` holds, for those of Office 2007 on.
fn package_type(program: &str) -> Option<(&'static str, &'static str)> {
    let (name, version) = program.rsplit_once('.')?;
    if version != "12" {
        return None;
    }
    Some(match name.to_ascii_lowercase().as_str() {
        "excel.sheet" => ("xlsx", "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet"),
        "excel.sheetmacroenabled" => ("xlsm", "application/vnd.ms-excel.sheet.macroEnabled.12"),
        "excel.sheetbinarymacroenabled" => ("xlsb", "application/vnd.ms-excel.sheet.binary.macroEnabled.12"),
        "word.document" => ("docx", "application/vnd.openxmlformats-officedocument.wordprocessingml.document"),
        "word.documentmacroenabled" => ("docm", "application/vnd.ms-word.document.macroEnabled.12"),
        "powerpoint.show" => ("pptx", "application/vnd.openxmlformats-officedocument.presentationml.presentation"),
        "powerpoint.showmacroenabled" => ("pptm", "application/vnd.ms-powerpoint.presentation.macroEnabled.12"),
        "powerpoint.slide" => ("sldx", "application/vnd.openxmlformats-officedocument.presentationml.slide"),
        "powerpoint.slidemacroenabled" => ("sldm", "application/vnd.ms-powerpoint.slide.macroEnabled.12"),
        _ => return None,
    })
}

/// The type of the picture `key`; empty for those the reader doesn't give.
fn media_type(key: &str) -> &'static str {
    match key.rsplit('.').next().unwrap_or_default() {
        "png" => "image/png",
        "jpeg" | "jpg" => "image/jpeg",
        "tiff" => "image/tiff",
        "bmp" => "image/bmp",
        "gif" => "image/gif",
        "emf" => "image/x-emf",
        "wmf" => "image/x-wmf",
        "pict" => "image/x-pict",
        _ => "",
    }
}

fn twips(points: f32) -> i32 {
    (points.clamp(0.0, 1584.0) * 20.0).round() as i32
}

/// The attributes of a cropped picture, in 65,536ths.
fn crops(crop: &[f32; 4]) -> String {
    ["cropleft", "croptop", "cropright", "cropbottom"]
        .iter()
        .zip(crop)
        .filter(|(_, c)| **c != 0.0 && c.is_finite())
        .fold(String::new(), |all, (name, c)| format!("{all} {name}=\"{}f\"", (c * 65_536.0).round() as i32))
}

fn class_id(b: &[u8; 16]) -> String {
    let [a0, a1, a2, a3, b0, b1, c0, c1, rest @ ..] = *b;
    let (a, b, c) = (u32::from_le_bytes([a0, a1, a2, a3]), u16::from_le_bytes([b0, b1]), u16::from_le_bytes([c0, c1]));
    let [d0, d1, rest @ ..] = rest;
    let rest = rest.iter().fold(String::new(), |all, b| format!("{all}{b:02X}"));
    format!("{{{a:08X}-{b:04X}-{c:04X}-{d0:02X}{d1:02X}-{rest}}}")
}

fn utf16(bytes: &[u8]) -> String {
    let (units, _) = bytes.as_chunks::<2>();
    let units = units.iter().map(|b| u16::from_le_bytes(*b)).take_while(|u| *u != 0);
    char::decode_utf16(units).map(|c| c.unwrap_or('\u{FFFD}')).collect()
}

/// `text` inside an XML attribute's quotes.
fn attribute(text: &str) -> String {
    let mut out = String::new();
    for c in text.chars().take(255) {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            c if c < ' ' || matches!(c, '\u{FFFE}' | '\u{FFFF}') => {}
            c => out.push(c),
        }
    }
    out
}
