//! Drawings that another format describes with the properties of this one: RTF's `\shp`, whose
//! `\sp` names are those of [MS-ODRAW]. They become the same objects as a `.doc` file's.

use std::cell::RefCell;
use std::collections::HashMap;

use craft_wordmodel::Document;
use craft_wordmodel::para::InlineObject;

use crate::drawing::{self, Build, Placed};
use crate::media::Pictures;
use crate::officeart::{Node, Props, Sp};

/// A shape, or a group of them.
#[derive(Default)]
pub struct Art {
    /// What it is (`MSOSPT`).
    pub shape_type: u16,
    pub flip: [bool; 2],
    /// Its place among the other shapes: each is drawn over those of a lower number.
    pub z: u32,
    /// Its place in its group (left, top, right, bottom), in the group's units.
    pub place: Option<[i32; 4]>,
    /// A group's own units: the corners of its box.
    pub space: Option<[i32; 4]>,
    /// The part of the document with its text.
    pub story: Option<u32>,
    /// The media entries of the picture it is, and of the one that fills it.
    pub picture: Option<String>,
    pub fill_picture: Option<String>,
    /// A group's members.
    pub members: Option<Vec<Art>>,
    props: Props,
}

/// The properties of a shape whose value is a switch: in RTF one each, here bits of a set.
const SWITCHES: &[(&str, u16, u32)] = &[
    ("fFitShapeToText", 0x00BF, 1),
    ("gtextFItalic", 0x00FF, 4),
    ("gtextFBold", 0x00FF, 5),
    ("fFilled", 0x01BF, 4),
    ("fLine", 0x01FF, 3),
    ("fShadow", 0x023F, 1),
    ("f3D", 0x02BF, 3),
    ("fBehindDocument", 0x03BF, 5),
    ("fLayoutInCell", 0x03BF, 15),
];

/// The properties whose value is a number.
const NUMBERS: &[(&str, u16)] = &[
    ("rotation", 0x0004),
    ("dxTextLeft", 0x0081),
    ("dyTextTop", 0x0082),
    ("dxTextRight", 0x0083),
    ("dyTextBottom", 0x0084),
    ("WrapText", 0x0085),
    ("anchorText", 0x0087),
    ("txflTextFlow", 0x0088),
    ("cropFromTop", 0x0100),
    ("cropFromBottom", 0x0101),
    ("cropFromLeft", 0x0102),
    ("cropFromRight", 0x0103),
    ("geoLeft", 0x0140),
    ("geoTop", 0x0141),
    ("geoRight", 0x0142),
    ("geoBottom", 0x0143),
    ("shapePath", 0x0144),
    ("adjustValue", 0x0147),
    ("adjust2Value", 0x0148),
    ("fillType", 0x0180),
    ("fillColor", 0x0181),
    ("fillOpacity", 0x0182),
    ("fillBackColor", 0x0183),
    ("fillBackOpacity", 0x0184),
    ("fillAngle", 0x018B),
    ("fillFocus", 0x018C),
    ("fillToLeft", 0x018D),
    ("fillToTop", 0x018E),
    ("lineColor", 0x01C0),
    ("lineWidth", 0x01CB),
    ("lineDashing", 0x01CE),
    ("lineStartArrowhead", 0x01D0),
    ("lineEndArrowhead", 0x01D1),
    ("lineStartArrowWidth", 0x01D2),
    ("lineStartArrowLength", 0x01D3),
    ("lineEndArrowWidth", 0x01D4),
    ("lineEndArrowLength", 0x01D5),
    ("shadowColor", 0x0201),
    ("shadowOpacity", 0x0204),
    ("shadowOffsetX", 0x0205),
    ("shadowOffsetY", 0x0206),
    ("shadowSoftness", 0x021C),
    ("dxWrapDistLeft", 0x0384),
    ("dyWrapDistTop", 0x0385),
    ("dxWrapDistRight", 0x0386),
    ("dyWrapDistBottom", 0x0387),
    ("posh", 0x038F),
    ("posrelh", 0x0390),
    ("posv", 0x0391),
    ("posrelv", 0x0392),
];

/// The properties that are text, and those that are a list.
const TEXTS: &[(&str, u16)] = &[("gtextUNICODE", 0x00C0), ("gtextFont", 0x00C5), ("wzName", 0x0380), ("wzDescription", 0x0381)];
const LISTS: &[(&str, u16)] = &[("pVertices", 0x0145), ("pSegmentInfo", 0x0146), ("fillShadeColors", 0x0197)];

fn number(text: &str) -> Option<u32> {
    // Some writers give a colour or a distance without its sign.
    text.trim().parse::<i64>().ok().map(|v| v as u32)
}

/// A list as RTF writes it (`8;2;(0,0);(10,20)`: the size of each element, how many, and them),
/// as an `IMsoArray`.
fn list(text: &str) -> Option<Vec<u8>> {
    let mut parts = text.split(';');
    let (size, count) = (parts.next()?.trim().parse::<u16>().ok()?, parts.next()?.trim().parse::<u16>().ok()?);
    let mut items = Vec::new();
    for item in parts.take(count.into()) {
        let values = item.trim().trim_start_matches('(').trim_end_matches(')').split(',').filter_map(number);
        match size {
            2 => items.extend(values.take(1).flat_map(|v| (v as u16).to_le_bytes())),
            4 => items.extend(values.take(2).flat_map(|v| (v as u16).to_le_bytes())),
            8 => items.extend(values.take(2).flat_map(u32::to_le_bytes)),
            _ => return None,
        }
    }
    let mut out: Vec<u8> = [count, count, size].into_iter().flat_map(u16::to_le_bytes).collect();
    out.append(&mut items);
    Some(out)
}

impl Art {
    /// A shape of this type.
    pub fn new(shape_type: u16) -> Self {
        Art { shape_type, ..Art::default() }
    }

    /// A group with no members yet.
    pub fn group() -> Self {
        Art { members: Some(Vec::new()), ..Art::default() }
    }

    /// Sets the property `name` to what RTF writes as its value.
    pub fn set(&mut self, name: &str, value: &str) {
        let find = |table: &[(&str, u16)]| table.iter().find(|(n, _)| *n == name).map(|(_, id)| *id);
        if let Some((_, id, bit)) = SWITCHES.iter().find(|(n, ..)| *n == name) {
            let Some(on) = number(value).map(|v| v != 0) else { return };
            // The set's other switches stay as they were.
            let (italic, bold) = (self.props.art_italic, self.props.art_bold);
            self.number(*id, 1 << (bit + 16) | u32::from(on) << bit);
            match name {
                "gtextFItalic" => self.props.art_bold = bold,
                "gtextFBold" => self.props.art_italic = italic,
                _ => {}
            }
        } else if let Some(id) = find(NUMBERS) {
            if let Some(v) = number(value) {
                self.number(id, v);
            }
        } else if let Some(id) = find(TEXTS) {
            let units = value.encode_utf16().chain([0]).flat_map(u16::to_le_bytes).collect::<Vec<u8>>();
            self.data(id, &units);
        } else if let Some(data) = find(LISTS).and_then(|id| Some((id, list(value)?))) {
            self.data(data.0, &data.1);
        }
    }

    fn number(&mut self, id: u16, value: u32) {
        let [v0, v1, v2, v3] = value.to_le_bytes();
        let [i0, i1] = id.to_le_bytes();
        self.props.apply(&[i0, i1, v0, v1, v2, v3], 1);
    }

    fn data(&mut self, id: u16, data: &[u8]) {
        let mut entry = (id | 0x8000).to_le_bytes().to_vec();
        entry.extend_from_slice(&(data.len() as u32).to_le_bytes());
        entry.extend_from_slice(data);
        self.props.apply(&entry, 1);
    }

    /// Whether it can be drawn: a freeform needs its points, and not in a way that isn't read.
    pub fn is_known(&self) -> bool {
        self.shape_type != 0 || self.picture.is_some() || self.props.path.figures().is_some()
    }

    /// Its alternative text.
    pub fn alt(&self) -> &str {
        &self.props.alt
    }

    /// The colour that fills it, when it has one.
    pub fn fill(&self) -> Option<craft_wordmodel::fill::Fill> {
        drawing::fill(&self.props).filter(|_| self.props.filled != Some(false))
    }

    /// The shape as the records of a `.doc` file, with its text and pictures noted.
    fn node(self, stories: &mut HashMap<u32, u32>, pics: &mut Pictures, pictures: &mut u32) -> Node {
        let mut known = |key: Option<String>| {
            let key = key?;
            *pictures += 1;
            pics.known(*pictures, key);
            Some(*pictures)
        };
        let mut props = self.props;
        (props.pib, props.fill_pib) = (known(self.picture), known(self.fill_picture));
        let spid = stories.len() as u32 + 1;
        let textbox = self.story.is_some();
        if let Some(story) = self.story {
            stories.insert(spid, story);
        }
        let [h, v] = self.flip.map(u32::from);
        let sp = Sp {
            spid: if textbox { spid } else { 0 },
            spt: self.shape_type,
            flags: h << 6 | v << 7,
            props,
            child: self.place,
            group_space: self.space,
            textbox,
            z: self.z,
        };
        match self.members {
            Some(members) => Node::Group(sp, members.into_iter().map(|m| m.node(stories, pics, pictures)).collect()),
            None => Node::Shape(sp),
        }
    }
}

/// What a shape of another format becomes.
pub enum Drawn {
    Object(Box<InlineObject>),
    /// The document's watermark, now in its settings.
    Watermark,
    /// It couldn't be drawn.
    Nothing,
}

/// Adds to `doc` what the shape `art` needs and gives the object it is: `rect` is its place
/// (left, top, right, bottom, twips), `flags` how it is anchored and wrapped ([MS-DOC] §2.9.253
/// Spa) and `header` whether it is in a header.
pub fn draw(doc: &mut Document, art: Art, rect: [i32; 4], flags: u16, header: bool) -> Drawn {
    let (mut stories, mut pics) = (HashMap::new(), Pictures::default());
    let node = art.node(&mut stories, &mut pics, &mut 0);
    let build = Build { bstore: &[], delay: &[], stories: &stories, doc: RefCell::new(doc) };
    match drawing::placed(&node, rect, flags, header, &build, &mut pics) {
        Placed::Object(object) => Drawn::Object(Box::new(object)),
        Placed::Watermark => Drawn::Watermark,
        Placed::Nothing => Drawn::Nothing,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_shape_described_in_words_is_the_one_its_records_describe() {
        let mut art = Art { shape_type: 0, ..Art::default() };
        for (name, value) in [
            ("geoRight", "100"),
            ("geoBottom", "50"),
            ("pVertices", "8;3;(0,0);(100,0);(100,50)"),
            ("pSegmentInfo", "2;4;16384;2;24577;32768"),
            ("gtextFBold", "1"),
            ("gtextFItalic", "1"),
            ("fillColor", "255"),
            ("wzDescription", "A triangle"),
        ] {
            art.set(name, value);
        }
        assert!(art.props.art_bold && art.props.art_italic);
        assert_eq!(art.alt(), "A triangle");
        let mut doc = Document::default();
        let Drawn::Object(object) = draw(&mut doc, art, [0, 0, 2000, 1000], 0, false) else { panic!("not drawn") };
        assert!(matches!(*object, InlineObject::Shape { freeform: Some(_), fill: Some(_), .. }), "{object:?}");
    }
}
