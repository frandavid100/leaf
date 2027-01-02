//! What a file contains that Leaf neither shows nor keeps when it saves, and what an ODT file
//! that Leaf saves has only for Leaf.
//!
//! Nothing here lists what the engine supports: the file is compared with what would be
//! written in its place, so a part stops being reported as soon as the engine keeps it.
use quick_xml::events::{BytesStart, Event};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::io::{Cursor, Read, Seek};
use std::path::Path;
use wordcraft_doc::{
    Document, InlineObject, control::ControlKind, effects::ShapeEffects, section::SectionStart,
};
use wordcraft_gnome::t;

/// More than any part of a real document; a damaged or hostile file stops here.
const LARGEST_PART: u64 = 256 << 20;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Part {
    PictureBullets,
    Effects,
    Patterns,
    PictureColors,
    EmbeddedFiles,
    LinkedPictures,
    FormFields,
    Fields,
    Indexes,
    Sections,
    PageSetup,
    Changes,
    PageBreaks,
    TextFormat,
    ParagraphFormat,
    Images,
    Shapes,
    Tables,
    HeadersFooters,
    Notes,
    Links,
    Equations,
    Bookmarks,
    Comments,
    TrackedChanges,
    HiddenText,
    Password,
}

impl Part {
    pub fn text(self) -> &'static str {
        match self {
            Self::PictureBullets => t!("Bullets that are images"),
            Self::Effects => t!("Shadows, 3D and other effects"),
            Self::Patterns => t!("Shapes filled with a pattern"),
            Self::PictureColors => t!("Color changes in images"),
            Self::EmbeddedFiles => t!("Files embedded in the document"),
            Self::LinkedPictures => t!("Pictures linked to other files"),
            Self::FormFields => t!("Form fields"),
            Self::Fields => t!("Fields that update by themselves"),
            Self::Indexes => t!("Indexes"),
            Self::Sections => t!("Protected, hidden or linked sections"),
            Self::PageSetup => t!("Page setup of some sections"),
            Self::Changes => t!("Tracked moves and formatting changes"),
            Self::PageBreaks => t!("Page breaks"),
            Self::TextFormat => t!("Some fonts, sizes, colors and underlines of the text"),
            Self::ParagraphFormat => {
                t!("Some alignment, indents, spacing and borders of paragraphs")
            }
            Self::Images => t!("Images"),
            Self::Shapes => t!("Text boxes and shapes"),
            Self::Tables => t!("Merged or colored cells"),
            Self::HeadersFooters => t!("Headers and footers"),
            Self::Notes => t!("Footnotes and endnotes"),
            Self::Links => t!("Links"),
            Self::Equations => t!("Equations"),
            Self::Bookmarks => t!("Bookmarks"),
            Self::Comments => t!("Comments"),
            Self::TrackedChanges => t!("Tracked changes"),
            Self::HiddenText => t!("Text of the file that Leaf does not show"),
            Self::Password => t!("The password: anyone can read the file"),
        }
    }
}

pub type Parts = BTreeMap<Part, usize>;

/// Whether the file is an ODT file, by its name.
pub fn is_odt(path: &Path) -> bool {
    path.extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("odt"))
}

/// Whether the file is an older Word file, which Leaf opens but never writes.
pub fn is_doc(path: &Path) -> bool {
    path.extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("doc"))
}

/// What the reader of older Word files says it left out. With a password it says nothing.
/// None of it is in the document, however many of the same the document has: no count of what
/// saving keeps reaches these.
fn in_doc(path: &Path) -> Parts {
    let Some(left) = std::fs::read(path)
        .ok()
        .and_then(|bytes| craft_doc_binary::unread(&bytes, None).ok())
    else {
        return Parts::new();
    };
    [
        (Part::Images, left.pictures),
        (Part::Shapes, left.shapes),
        (Part::Effects, left.effects),
        (Part::Patterns, left.patterns),
        (Part::EmbeddedFiles, left.embedded),
        (Part::Equations, left.equations),
        (Part::FormFields, left.form_fields),
        (Part::Comments, left.comments),
        (Part::HeadersFooters, left.headers_footers),
        (Part::Notes, left.notes),
    ]
    .into_iter()
    .filter(|(_, n)| *n > 0)
    .map(|(part, _)| (part, usize::MAX))
    .collect()
}

/// The parts of a Word or ODT file that may be lost, and how many of each it has.
pub fn in_file(path: &Path) -> Parts {
    if is_doc(path) {
        return in_doc(path);
    }
    let docx = path
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("docx"));
    if !docx && !is_odt(path) {
        return Parts::new();
    }
    // A file with a password isn't a ZIP package, so nothing is said about it.
    std::fs::File::open(path).map_or_else(|_| Parts::new(), count)
}

/// The key under which the ODT reader leaves the source markup of what isn't edited.
const SOURCE_MARKUP: &str = "leaf-odf-kept";

/// The parts of `file` that saving `doc` in its format would leave out. An ODT file keeps
/// them until the text around them is edited, so they are looked for as if all of it was.
pub fn lost(file: &Parts, doc: &Document, odt: bool) -> Vec<Part> {
    if file.is_empty() {
        return Vec::new();
    }
    let bytes = if odt {
        let mut edited = doc.clone();
        edited.kept = Default::default();
        edited.passthrough.remove(SOURCE_MARKUP);
        wordcraft_formats::odt::export(&edited)
    } else {
        wordcraft_engine::io::save_bytes("copy.docx", doc)
    };
    let Ok(bytes) = bytes else {
        return Vec::new();
    };
    let kept = count(Cursor::new(bytes));
    file.iter()
        .filter(|(part, n)| kept.get(part).unwrap_or(&0) < n)
        .map(|(part, _)| *part)
        .collect()
}

/// The parts of `doc` that other applications won't find in it once it is saved as ODT. Leaf
/// does: the file carries what OpenDocument has no form for.
pub fn only_for_leaf(doc: &Document) -> Vec<Part> {
    let Ok(standard) = wordcraft_formats::odt::export(doc)
        .and_then(|bytes| wordcraft_formats::odt::import(&bytes).map_err(|e| e.to_string()))
    else {
        return Vec::new();
    };
    let standard = contents(&standard);
    let mut parts: Vec<Part> = contents(doc)
        .into_iter()
        .filter(|(what, n)| standard.get(what).unwrap_or(&0) < n)
        .map(|((part, _), _)| part)
        .collect();
    parts.dedup();
    parts
}

/// What the document shows that a format may have no form for, by its kind and name.
pub(crate) fn contents(doc: &Document) -> BTreeMap<(Part, String), usize> {
    let mut found = BTreeMap::new();
    let mut add = |part, name: &str| *found.entry((part, name.to_owned())).or_insert(0) += 1;
    for story in doc.shown_stories() {
        for path in doc.para_paths(story) {
            let Some(p) = doc.para(story, &path) else {
                continue;
            };
            p.objects.iter().for_each(|o| object(o, &mut add));
            let level = p
                .props
                .numbering
                .map(|n| doc.numbering.level(n.num, n.level));
            if level.flatten().is_some_and(|l| l.picture.is_some()) {
                add(Part::PictureBullets, "");
            }
        }
    }
    let sections = doc.sections();
    for (_, section) in &sections {
        for (name, on) in [
            ("lines", section.line_numbers.is_some()),
            ("alignment", section.valign != Default::default()),
            ("direction", section.text_direction != Default::default()),
            ("gutter", section.gutter != 0.),
        ] {
            if on {
                add(Part::PageSetup, name);
            }
        }
    }
    // The first one starts where the document does.
    for (_, section) in sections.iter().skip(1) {
        if matches!(
            section.start,
            SectionStart::EvenPage | SectionStart::OddPage
        ) {
            add(Part::PageSetup, "start");
        }
    }
    if wordcraft_engine::cmd::review::has_format_changes(doc) {
        add(Part::Changes, "format");
    }
    if doc.revisions.iter().any(|r| r.move_name.is_some()) {
        add(Part::Changes, "move");
    }
    // How often a field appears says little: the standard text repeats headers and footers.
    for ((part, _), n) in &mut found {
        if *part == Part::Fields {
            *n = 1;
        }
    }
    found
}

fn effects(kept: ShapeEffects, add: &mut impl FnMut(Part, &str)) {
    let kept = [
        kept.shadow.is_some(),
        kept.glow.is_some(),
        kept.soft_edge.is_some(),
    ];
    for _ in kept.iter().filter(|kept| **kept) {
        add(Part::Effects, "");
    }
}

fn object(object: &InlineObject, add: &mut impl FnMut(Part, &str)) {
    match object {
        InlineObject::Image { media, fx, ole, .. } => {
            if media.starts_with("linked:") {
                add(Part::LinkedPictures, "");
            }
            if ole.is_some() {
                add(Part::EmbeddedFiles, "");
            }
            if fx.changes_pixels() || fx.transparency != 0 {
                add(Part::PictureColors, "");
            }
            if fx.outline.is_some() {
                add(Part::Effects, "outline");
            }
            if fx.look_3d.is_some() {
                add(Part::Effects, "3d");
            }
            effects(fx.effects(), add);
        }
        InlineObject::Shape {
            effects: own,
            fill,
            extra,
            ..
        } => {
            if matches!(fill, Some(wordcraft_doc::fill::Fill::Pattern(_))) {
                add(Part::Patterns, "");
            }
            if extra.look_3d.is_some() {
                add(Part::Effects, "3d");
            }
            effects(*own, add);
        }
        InlineObject::Group { children, .. } => {
            children.iter().for_each(|c| self::object(&c.obj, add));
        }
        InlineObject::Field { instr, .. } | InlineObject::FieldStart { instr, .. } => {
            let name = instr.split_whitespace().next().unwrap_or_default();
            let name = name.to_ascii_uppercase();
            match name.as_str() {
                // These show nothing, or a link whose text says it all.
                "" | "HYPERLINK" | "PRIVATE" | "TC" | "XE" => {}
                _ if name.starts_with("FORM") => add(Part::FormFields, &name),
                _ if name.starts_with('=') => add(Part::Fields, "="),
                _ => add(Part::Fields, &name),
            }
        }
        InlineObject::ControlStart { control } => {
            let kind = match &control.kind {
                ControlKind::Text { .. } => "text",
                ControlKind::CheckBox { .. } => "check",
                ControlKind::ComboBox { .. } | ControlKind::DropDown { .. } => "list",
                ControlKind::Date { .. } => "date",
                // The rest only surround text that is there without them.
                _ => return,
            };
            add(Part::FormFields, kind);
        }
        _ => {}
    }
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
        if ["content.xml", "styles.xml"].contains(&name.as_str()) {
            let mut xml = Vec::new();
            if let Ok(file) = package.by_name(&name)
                && file.take(LARGEST_PART).read_to_end(&mut xml).is_ok()
            {
                scan.read_odf(name == "content.xml", &xml);
            }
            continue;
        }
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

    fn read_odf(&mut self, content: bool, xml: &[u8]) {
        let mut reader = quick_xml::Reader::from_reader(xml);
        // The frames open, and what each one holds.
        let mut frames: Vec<Frame> = Vec::new();
        loop {
            let event = reader.read_event();
            if let Ok(Event::Start(tag) | Event::Empty(tag)) = &event {
                if let Some(found) = in_odf(tag, content) {
                    *self.found.entry(found).or_default() += 1;
                }
                if let Some(frame) = frames.last_mut() {
                    frame.hold(tag);
                }
            }
            match event {
                // Headers and footers come back as many times as pages need them.
                Ok(Event::Start(tag)) if content && tag.name().as_ref() == b"draw:frame" => {
                    frames.push(Frame::Empty);
                }
                Ok(Event::End(tag)) if tag.name().as_ref() == b"draw:frame" => {
                    if let Some(part) = frames.pop().and_then(Frame::part) {
                        *self.found.entry(part).or_default() += 1;
                    }
                }
                Ok(Event::Eof) | Err(_) => return,
                Ok(_) => {}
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
        // Without a radius the edge is sharp.
        "a:softEdge" if attribute(tag, "rad").as_deref() == Some("0") => return None,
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

/// The elements of ODF's text fields (ODF 1.3 §7) that show something worked out.
const ODF_FIELDS: [&str; 47] = [
    "author-initials",
    "author-name",
    "bibliography-mark",
    "bookmark-ref",
    "chapter",
    "character-count",
    "conditional-text",
    "creation-date",
    "creation-time",
    "creator",
    "database-display",
    "database-name",
    "database-row-number",
    "date",
    "dde-connection",
    "description",
    "editing-cycles",
    "editing-duration",
    "execute-macro",
    "expression",
    "file-name",
    "hidden-paragraph",
    "hidden-text",
    "image-count",
    "initial-creator",
    "keywords",
    "measure",
    "modification-date",
    "modification-time",
    "note-ref",
    "page-continuation",
    "page-count",
    "page-number",
    "page-variable-get",
    "paragraph-count",
    "print-date",
    "print-time",
    "printed-by",
    "reference-ref",
    "sequence",
    "sequence-ref",
    "subject",
    "table-count",
    "template-name",
    "time",
    "title",
    "word-count",
];
const ODF_FIELD_GROUPS: [&str; 5] = [
    "sender-",
    "variable-",
    "user-field-",
    "user-defined",
    "text-input",
];
const ODF_INDEXES: [&str; 7] = [
    "alphabetical-index",
    "bibliography",
    "illustration-index",
    "object-index",
    "table-index",
    "table-of-content",
    "user-index",
];

/// What a frame of an ODT file holds: one thing, with pictures of it for who can't read it.
enum Frame {
    Empty,
    Picture,
    Linked,
    Text,
    /// An object, which counts for itself.
    Object,
}

impl Frame {
    fn hold(&mut self, tag: &BytesStart) {
        *self = match (&self, tag.name().as_ref()) {
            (_, b"draw:object" | b"draw:object-ole" | b"draw:plugin" | b"draw:applet") => {
                Self::Object
            }
            (Self::Empty | Self::Picture | Self::Linked, b"draw:text-box") => Self::Text,
            (Self::Empty, b"draw:image") => {
                match attribute(tag, "xlink:href").unwrap_or_default().as_str() {
                    "" => return,
                    link if link.starts_with("..") || link.contains("://") => Self::Linked,
                    _ => Self::Picture,
                }
            }
            _ => return,
        };
    }

    fn part(self) -> Option<Part> {
        match self {
            Self::Picture => Some(Part::Images),
            Self::Linked => Some(Part::LinkedPictures),
            Self::Text => Some(Part::Shapes),
            Self::Empty | Self::Object => None,
        }
    }
}

/// What element `tag` of an ODT file is, when Leaf may lose it. The common styles name bullets
/// that no list uses, so those count only in the content.
fn in_odf(tag: &BytesStart, content: bool) -> Option<Part> {
    let name = tag.name();
    let name = std::str::from_utf8(name.as_ref()).ok()?;
    let value = |name: &str| attribute(tag, name);
    // Not stated, or stated as what it is without it.
    let changed = |name: &str, plain: &str| value(name).is_some_and(|v| v != plain);
    Some(match name {
        "text:list-level-style-image" if content => Part::PictureBullets,
        "field:fieldmark"
        | "field:fieldmark-start"
        | "text:drop-down"
        | "draw:control"
        | "loext:content-control" => Part::FormFields,
        "draw:object"
        | "draw:object-ole"
        | "draw:plugin"
        | "draw:applet"
        | "draw:floating-frame" => Part::EmbeddedFiles,
        "draw:rect"
        | "draw:ellipse"
        | "draw:circle"
        | "draw:line"
        | "draw:custom-shape"
        | "draw:polygon"
        | "draw:polyline"
        | "draw:path"
        | "draw:regular-polygon"
        | "draw:connector"
        | "draw:measure"
        | "draw:caption"
        | "dr3d:scene"
            if content =>
        {
            Part::Shapes
        }
        "office:annotation" if content => Part::Comments,
        "text:note" if content => Part::Notes,
        "loext:style-ref" => Part::Fields,
        "text:section-source" => Part::Sections,
        "text:section"
            if value("text:protected").as_deref() == Some("true")
                || changed("text:display", "true") =>
        {
            Part::Sections
        }
        "style:graphic-properties" => {
            let zero = |v: String| !v.contains(|c: char| ('1'..='9').contains(&c));
            let size = |name: &str| value(name).is_some_and(|v| !zero(v));
            if value("draw:shadow").as_deref() == Some("visible")
                || size("loext:glow-radius")
                || size("loext:softedge-radius")
            {
                Part::Effects
            } else if matches!(value("draw:fill").as_deref(), Some("hatch" | "bitmap")) {
                Part::Patterns
            } else if changed("draw:color-mode", "standard")
                || changed("draw:color-inversion", "false")
                || changed("draw:gamma", "100%")
                || ["luminance", "contrast", "red", "green", "blue"]
                    .iter()
                    .any(|c| changed(&format!("draw:{c}"), "0%"))
            {
                Part::PictureColors
            } else {
                return None;
            }
        }
        _ => {
            let name = name.strip_prefix("text:")?;
            if ODF_INDEXES.contains(&name) {
                Part::Indexes
            } else if ODF_FIELDS.contains(&name)
                || ODF_FIELD_GROUPS.iter().any(|group| name.starts_with(group))
            {
                Part::Fields
            } else {
                return None;
            }
        }
    })
}
