//! Files in the text (`\object`): what they show is read from `\result`, like any text, and the
//! file itself from `\objdata`, which holds it as OLE 1 does ([MS-OLEDS] §2.2).

use craft_wordmodel::graphic::Embedded;
use craft_wordmodel::{Document, InlineObject};

use super::esc;
use super::reader::Reader;
use super::state::{Dest, MAX_PICT};

/// Most objects read of one file.
const MAX_OBJECTS: usize = 2_000;
/// What a compound file starts with.
const COMPOUND: &[u8] = &[0xD0, 0xCF, 0x11, 0xE0, 0xA1, 0xB1, 0x1A, 0xE1];

/// An `\object` group being read.
#[derive(Default)]
pub(super) struct ObjectSt {
    depth: usize,
    embedded: bool,
    icon: bool,
    control: bool,
    class: String,
    data: Vec<u8>,
    half: Option<u8>,
}

/// An embedded file read: its program, whether it shows as an icon, and the compound file it is.
pub(super) struct ObjectData {
    program: String,
    icon: bool,
    data: Vec<u8>,
}

/// The program and the bytes of an embedded object as OLE 1 writes it ([MS-OLEDS] §2.2.5).
fn embedded(data: &[u8]) -> Option<(String, &[u8])> {
    let number = |b: &mut &[u8]| -> Option<u32> {
        let (n, rest) = b.split_first_chunk::<4>()?;
        *b = rest;
        Some(u32::from_le_bytes(*n))
    };
    let mut b = data;
    let (_version, format) = (number(&mut b)?, number(&mut b)?);
    // 1 is a link.
    if format != 2 {
        return None;
    }
    let mut names = [&b""[..]; 3];
    for name in &mut names {
        let n = number(&mut b)? as usize;
        (*name, b) = b.split_at_checked(n)?;
    }
    let n = number(&mut b)? as usize;
    let class = names[0].iter().take_while(|c| **c != 0).map(|c| char::from(*c)).collect();
    Some((class, b.get(..n).unwrap_or(b)))
}

impl Reader {
    /// A word of an `\object` group: true when it was one.
    pub(super) fn object_word(&mut self, w: &str, p: Option<i32>) -> bool {
        if !self.marks_on || self.st.dest != Dest::Body {
            return matches!(self.st.dest, Dest::ObjClass | Dest::ObjData);
        }
        let depth = self.depth();
        if w == "object" {
            if self.object.is_none() && self.objects.len() < MAX_OBJECTS {
                self.object = Some(Box::new(ObjectSt { depth, ..Default::default() }));
            }
            return true;
        }
        let Some(o) = self.object.as_deref_mut().filter(|o| depth == o.depth || depth == o.depth + 1) else { return false };
        match w {
            "objemb" => o.embedded = true,
            "objicemb" => (o.embedded, o.icon) = (true, true),
            "objocx" => o.control = true,
            "objclass" => self.st.dest = Dest::ObjClass,
            "objdata" if p.is_none() => self.st.dest = Dest::ObjData,
            _ => return false,
        }
        true
    }

    /// The characters of an object's program or data.
    pub(super) fn object_text(&mut self, text: &str) {
        let data = self.st.dest == Dest::ObjData;
        let Some(o) = self.object.as_deref_mut() else { return };
        if !data {
            o.class.extend(text.chars().take(256_usize.saturating_sub(o.class.len())));
            return;
        }
        for v in text.chars().filter_map(|c| c.to_digit(16)) {
            match o.half.take() {
                Some(h) if o.data.len() < MAX_PICT => o.data.push(h << 4 | v as u8),
                Some(_) => {}
                None => o.half = Some(v as u8),
            }
        }
    }

    /// Bytes of an object's data, as they are.
    pub(super) fn object_bytes(&mut self, bytes: &[u8]) {
        if let Some(o) = self.object.as_deref_mut()
            && o.data.len() + bytes.len() <= MAX_PICT
        {
            o.data.extend_from_slice(bytes);
        }
    }

    /// After a group closed: if it was the object's, mark its picture, the last thing before.
    pub(super) fn after_object_group(&mut self) {
        if self.object.as_deref().is_none_or(|o| self.depth() >= o.depth) {
            return;
        }
        let Some(o) = self.object.take() else { return };
        let Some((class, data)) = embedded(&o.data).filter(|(_, data)| o.embedded && data.starts_with(COMPOUND)) else {
            if o.control {
                self.more.left.form_fields += 1;
            } else if !o.data.is_empty() {
                self.more.left.embedded += 1;
            }
            return;
        };
        let program = if class.is_empty() { o.class.trim().to_string() } else { class };
        let fmt = self.st.fmt.clone();
        self.push_mark('O', self.objects.len() as i64, fmt);
        self.objects.push(ObjectData { program, icon: o.icon, data: data.to_vec() });
    }
}

impl ObjectData {
    /// Gives `image` this file.
    pub(super) fn attach(&self, to: &mut craft_doc_binary::Embedder, image: &mut InlineObject) {
        to.attach(image, &self.program, self.icon, &self.data);
    }
}

/// The `\object` group whose `\result` is `result`, for the file `ole` of `doc`; none for a file
/// RTF has no form for.
pub(super) fn write(doc: &Document, ole: &Embedded, (w, h): (f32, f32), result: &str) -> Option<String> {
    let part = ole.refs.iter().find(|r| !r.external && (r.kind.ends_with("/oleObject") || r.kind.ends_with("/package")))?;
    let bytes = doc.passthrough.get(&part.target)?;
    let attribute = |name: &str| {
        let from = ole.xml.find(&format!(" {name}=\""))? + name.len() + 3;
        let rest = ole.xml.get(from..)?;
        rest.get(..rest.find('"')?).map(|v| v.replace("&quot;", "\"").replace("&lt;", "<").replace("&gt;", ">").replace("&amp;", "&"))
    };
    let program = attribute("ProgID").unwrap_or_default();
    let wrapped;
    let data: &[u8] = if bytes.starts_with(COMPOUND) {
        bytes
    } else {
        wrapped = package(&program, bytes)?;
        &wrapped
    };
    let icon = attribute("DrawAspect").as_deref() == Some("Icon");
    let class: Vec<u8> = program.bytes().filter(|b| b.is_ascii() && *b != 0).take(255).chain([0]).collect();
    let mut head: Vec<u8> = [0x0501_u32, 2, class.len() as u32].iter().flat_map(|v| v.to_le_bytes()).collect();
    head.extend(class);
    head.extend([0_u32, 0, data.len() as u32].iter().flat_map(|v| v.to_le_bytes()));
    let twips = |v: f32| (v.clamp(0.0, 1584.0) * 20.0).round() as i32;
    let kind = if icon { "\\objicemb" } else { "\\objemb" };
    let mut out = format!("{{\\object{kind}\\objw{}\\objh{}{{\\*\\objclass {}}}{{\\*\\objdata ", twips(w), twips(h), esc(&program));
    out.reserve(data.len() * 2 + data.len() / 32);
    for chunk in [&head[..], data].into_iter().flat_map(|d| d.chunks(64)) {
        super::save_shape::hex(chunk, &mut out);
        out.push('\n');
    }
    // No picture of it in the old form.
    super::save_shape::hex(&[0x01, 0x05, 0, 0, 0, 0, 0, 0], &mut out);
    out.push_str(&format!("}}{{\\result {{{result}}}}}}}"));
    Some(out)
}

/// A file of Office 2007 or later as the compound file that holds it in an older one.
fn package(program: &str, bytes: &[u8]) -> Option<Vec<u8>> {
    const OFFICE: [u8; 8] = [0xC0, 0, 0, 0, 0, 0, 0, 0x46];
    let office = |a: u32| {
        let mut id = [0; 16];
        id[..4].copy_from_slice(&a.to_le_bytes());
        id[8..].copy_from_slice(&OFFICE);
        id
    };
    let class = match program {
        "Excel.Sheet.12" => office(0x0002_0830),
        "Excel.SheetMacroEnabled.12" => office(0x0002_0832),
        "Excel.SheetBinaryMacroEnabled.12" => office(0x0002_0833),
        "Word.Document.12" => [0x9B, 0x4C, 0x75, 0xF4, 0xF5, 0x64, 0x40, 0x4B, 0x8A, 0xF4, 0x67, 0x97, 0x32, 0xAC, 0x06, 0x07],
        "PowerPoint.Show.12" => [0xF4, 0x55, 0x4F, 0xCF, 0x87, 0x8F, 0x47, 0x4D, 0x80, 0xBB, 0x58, 0x08, 0x16, 0x4B, 0xB3, 0xF8],
        _ => return None,
    };
    let mut out = craft_cfb::Writer::new(craft_cfb::Version::V3);
    out.set_clsid(craft_cfb::Writer::ROOT, class);
    out.stream(craft_cfb::Writer::ROOT, "Package", bytes.to_vec()).ok()?;
    Some(out.finish())
}
