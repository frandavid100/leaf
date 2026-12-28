//! What a Word file contains that Leaf neither shows nor keeps when it saves.
//!
//! Nothing here lists what the engine supports: the file is compared with what would be
//! written in its place, so a part stops being reported as soon as the engine keeps it.
use quick_xml::events::{BytesStart, Event};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::io::{Cursor, Read, Seek};
use std::path::Path;
use wordcraft_doc::Document;
use wordcraft_gnome::t;

/// More than any part of a real document; a damaged or hostile file stops here.
const LARGEST_PART: u64 = 256 << 20;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Part {
    CellSpacing,
    FittedText,
    PictureBullets,
    Effects,
    Patterns,
    PictureColors,
    EmbeddedFiles,
}

impl Part {
    pub fn text(self) -> &'static str {
        match self {
            Self::CellSpacing => t!("Space between table cells"),
            Self::FittedText => t!("Text stretched to fit its cell"),
            Self::PictureBullets => t!("Bullets that are pictures"),
            Self::Effects => t!("Shadows, 3D and other effects"),
            Self::Patterns => t!("Shapes filled with a pattern"),
            Self::PictureColors => t!("Color changes in pictures"),
            Self::EmbeddedFiles => t!("Files embedded in the document"),
        }
    }
}

pub type Parts = BTreeMap<Part, usize>;

/// The parts of a DOCX file that may be lost, and how many of each it has.
pub fn in_file(path: &Path) -> Parts {
    if !path
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("docx"))
    {
        return Parts::new();
    }
    // A file with a password isn't a ZIP package, so nothing is said about it.
    std::fs::File::open(path).map_or_else(|_| Parts::new(), count)
}

/// The parts of `file` that saving `doc` as DOCX would leave out.
pub fn lost(file: &Parts, doc: &Document) -> Vec<Part> {
    if file.is_empty() {
        return Vec::new();
    }
    let Ok(bytes) = wordcraft_engine::io::save_bytes("copy.docx", doc) else {
        return Vec::new();
    };
    let kept = count(Cursor::new(bytes));
    file.iter()
        .filter(|(part, n)| kept.get(part).unwrap_or(&0) < n)
        .map(|(part, _)| *part)
        .collect()
}

fn count(file: impl Read + Seek) -> Parts {
    let mut scan = Scan::default();
    let Ok(mut package) = zip::ZipArchive::new(std::io::BufReader::new(file)) else {
        return Parts::new();
    };
    let names: Vec<String> = package
        .file_names()
        .filter_map(|name| Some(name.ok()?.into_owned()))
        .collect();
    for name in names {
        let Some(part) = name
            .strip_prefix("word/")
            .and_then(|name| name.strip_suffix(".xml"))
        else {
            continue;
        };
        let part = part.trim_end_matches(|c: char| c.is_ascii_digit());
        if ![
            "document",
            "header",
            "footer",
            "footnotes",
            "endnotes",
            "styles",
            "numbering",
        ]
        .contains(&part)
        {
            continue;
        }
        let mut xml = Vec::new();
        if let Ok(file) = package.by_name(&name)
            && file.take(LARGEST_PART).read_to_end(&mut xml).is_ok()
        {
            scan.read(part, &xml);
        }
    }
    scan.finish()
}

#[derive(Default)]
struct Scan {
    found: Parts,
    /// Levels with a picture as their bullet, by abstract list.
    pictures: BTreeSet<(String, String)>,
    /// The abstract list of each list.
    lists: HashMap<String, String>,
    /// The lists and levels that paragraphs name, and those of each paragraph style.
    used: BTreeSet<(String, String)>,
    styles: HashMap<String, (String, String)>,
    used_styles: BTreeSet<String>,
}

fn attribute(tag: &BytesStart, name: &str) -> Option<String> {
    let value = tag.try_get_attribute(name).ok()??.value;
    Some(String::from_utf8_lossy(&value).into_owned())
}

fn is_on(value: Option<String>) -> bool {
    !matches!(value.as_deref(), Some("0" | "f" | "false" | "off" | "none"))
}

impl Scan {
    fn read(&mut self, part: &str, xml: &[u8]) {
        let mut reader = quick_xml::Reader::from_reader(xml);
        let (mut depth, mut skipped) = (0usize, None);
        let (mut list, mut level, mut style) = (String::new(), String::new(), String::new());
        loop {
            let (tag, empty) = match reader.read_event() {
                Ok(Event::Start(tag)) => (tag, false),
                Ok(Event::Empty(tag)) => (tag, true),
                Ok(Event::End(_)) => {
                    depth = depth.saturating_sub(1);
                    if skipped == Some(depth) {
                        skipped = None;
                    }
                    continue;
                }
                Ok(Event::Eof) | Err(_) => return,
                Ok(_) => continue,
            };
            let outer = depth;
            depth += usize::from(!empty);
            if skipped.is_some() {
                continue;
            }
            let name = tag.name();
            let name = std::str::from_utf8(name.as_ref()).unwrap_or("");
            // The older copy of a drawing, and what Word remembers of effects turned off.
            if name == "mc:Fallback" || name.starts_with("a14:hidden") {
                skipped = (!empty).then_some(outer);
                continue;
            }
            let value = || attribute(&tag, "w:val").unwrap_or_default();
            match (part, name) {
                ("numbering", "w:abstractNum") => {
                    list = attribute(&tag, "w:abstractNumId").unwrap_or_default();
                }
                ("numbering", "w:num") => {
                    list = attribute(&tag, "w:numId").unwrap_or_default();
                }
                ("numbering", "w:lvl") => {
                    level = attribute(&tag, "w:ilvl").unwrap_or_default();
                }
                ("numbering", "w:abstractNumId") => {
                    self.lists.insert(list.clone(), value());
                }
                ("numbering", "w:lvlPicBulletId") => {
                    self.pictures.insert((list.clone(), level.clone()));
                }
                ("numbering", _) => {}
                ("styles", "w:style") => {
                    style = attribute(&tag, "w:styleId").unwrap_or_default();
                }
                (_, "w:numPr") => level = "0".into(),
                (_, "w:ilvl") => level = value(),
                ("styles", "w:numId") => {
                    self.styles.insert(style.clone(), (value(), level.clone()));
                }
                (_, "w:numId") => {
                    self.used.insert((value(), level.clone()));
                }
                ("styles", _) => {}
                (_, "w:pStyle") => {
                    self.used_styles.insert(value());
                }
                _ => {
                    if let Some(found) = drawn(name, &tag) {
                        *self.found.entry(found).or_default() += 1;
                    }
                }
            }
        }
    }

    /// Only the bullets that a paragraph shows: Word lists many more than are used.
    fn finish(mut self) -> Parts {
        let styles = self.used_styles.iter().filter_map(|s| self.styles.get(s));
        let bullets = self
            .used
            .iter()
            .chain(styles)
            .filter(|(list, level)| {
                self.lists
                    .get(list)
                    .is_some_and(|list| self.pictures.contains(&(list.clone(), level.clone())))
            })
            .collect::<BTreeSet<_>>()
            .len();
        if bullets > 0 {
            self.found.insert(Part::PictureBullets, bullets);
        }
        self.found
    }
}

fn drawn(name: &str, tag: &BytesStart) -> Option<Part> {
    Some(match name {
        "w:tblCellSpacing" if is_on(attribute(tag, "w:w")) => Part::CellSpacing,
        "w:tcFitText" if is_on(attribute(tag, "w:val")) => Part::FittedText,
        "a:outerShdw" | "a:innerShdw" | "a:prstShdw" | "a:glow" | "a:reflection" | "a:softEdge"
        | "a:bevelT" | "a:bevelB" => Part::Effects,
        // The plain front view that Word writes with every effect changes nothing.
        "a:camera" if attribute(tag, "prst").as_deref() != Some("orthographicFront") => {
            Part::Effects
        }
        "v:shadow" | "o:extrusion"
            if attribute(tag, "on").is_some() && is_on(attribute(tag, "on")) =>
        {
            Part::Effects
        }
        "a:pattFill" => Part::Patterns,
        "a:clrChange" | "a:grayscl" | "a:duotone" | "a:biLevel" => Part::PictureColors,
        "o:OLEObject" => Part::EmbeddedFiles,
        _ => return None,
    })
}
