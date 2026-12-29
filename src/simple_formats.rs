//! Markdown and RTF files are saved in place, and keep less than a document can have. What
//! saving would leave out is found by writing the document and reading it back, so nothing here
//! lists what each format supports.
use crate::losses::{self, Part};
use std::collections::BTreeMap;
use std::path::Path;
use wordcraft_doc::{
    Document, InlineObject, StoryRef,
    para::Paragraph,
    props::{Align, CharProps, ParaProps},
};
use wordcraft_engine::Session;

/// The format of a file that Leaf saves in place although it keeps less than a document has.
pub fn format(path: &Path) -> Option<&'static str> {
    let extension = path.extension()?.to_str()?.to_ascii_lowercase();
    match extension.as_str() {
        "md" | "markdown" => Some("md"),
        "rtf" => Some("rtf"),
        _ => None,
    }
}

/// The parts of `doc` that the format of `path` would leave out.
pub fn lost(doc: &Document, path: &Path) -> Result<Vec<Part>, String> {
    let Some(format) = format(path) else {
        return Ok(Vec::new());
    };
    let name = format!("copy.{format}");
    let bytes = wordcraft_engine::io::save_bytes(&name, doc)?;
    let written = contents(&wordcraft_engine::io::open_bytes(&name, &bytes)?);
    let mut parts: Vec<Part> = contents(doc)
        .into_iter()
        .filter(|(what, n)| written.get(what).unwrap_or(&0) < n)
        .map(|((part, _), _)| part)
        .collect();
    parts.sort();
    parts.dedup();
    Ok(parts)
}

/// Everything that saving the document in the file `path` would leave out: what the format has
/// no form for, and what its own file has and Leaf did not read.
pub fn dropped(session: &Session, path: &Path) -> Result<Vec<Part>, String> {
    if format(path).is_none() {
        return Ok(Vec::new());
    }
    let mut parts = lost(&session.doc, path)?;
    if session.password.is_some() {
        parts.push(Part::Password);
    }
    // The engine writes a Markdown file's own text while the document is as it was read.
    let own = session
        .path
        .as_deref()
        .is_some_and(|own| Path::new(own) == path);
    if own && session.dirty {
        parts.extend(unread(path));
    }
    parts.sort();
    parts.dedup();
    Ok(parts)
}

/// What the file has and Leaf reads past: comments and the language of the code in a Markdown
/// file; embedded files, fields and unusual pictures in an RTF one.
fn unread(path: &Path) -> Vec<Part> {
    let (Some(format), Ok(bytes)) = (format(path), std::fs::read(path)) else {
        return Vec::new();
    };
    let name = format!("copy.{format}");
    let Ok(doc) = wordcraft_engine::io::open_bytes(&name, &bytes) else {
        return Vec::new();
    };
    let source = String::from_utf8_lossy(&bytes);
    if format == "md" {
        let Ok(written) = wordcraft_engine::io::save_bytes(&name, &doc) else {
            return Vec::new();
        };
        let mut kept = words(&String::from_utf8_lossy(&written));
        let hidden = words(&source)
            .into_iter()
            .any(|(word, n)| kept.remove(&word).unwrap_or(0) < n);
        return hidden.then_some(Part::HiddenText).into_iter().collect();
    }
    let count = |word: &str| source.matches(word).count();
    let found = contents(&doc);
    let read = |parts: &[Part]| -> usize {
        found
            .iter()
            .filter(|((part, _), _)| parts.contains(part))
            .map(|(_, n)| n)
            .sum()
    };
    let mut parts = Vec::new();
    if count("\\objdata") > 0 {
        parts.push(Part::EmbeddedFiles);
    }
    // A picture for older applications repeats the one before it.
    if count("{\\pict") > count("{\\nonshppict") + read(&[Part::Images, Part::Shapes]) {
        parts.push(Part::Images);
    }
    // Fields of other kinds are read as their text.
    let updates = ["TOC", "DATE", "TIME", "MERGEFIELD", "REF", "SEQ"];
    if source.split("\\fldinst").skip(1).any(|field| {
        let name = field
            .split(|c: char| !c.is_ascii_uppercase())
            .find(|w| w.len() > 1);
        name.is_some_and(|name| updates.contains(&name))
    }) {
        parts.push(Part::Fields);
    }
    parts
}

fn words(text: &str) -> BTreeMap<String, usize> {
    let mut found = BTreeMap::new();
    for word in text.split(|c: char| !c.is_alphanumeric()) {
        // The numbers of a list are worked out again.
        if word.chars().any(char::is_alphabetic) {
            *found.entry(word.to_owned()).or_insert(0) += 1;
        }
    }
    found
}

type Contents = BTreeMap<(Part, String), usize>;

/// What the document shows and a text format may have no form for. Formatting counts the
/// characters that have it, and only where it differs from the style of its paragraph.
fn contents(doc: &Document) -> Contents {
    let mut found: Contents = losses::contents(doc);
    let mut add = |part, name: String, n: usize| *found.entry((part, name)).or_insert(0) += n;
    for story in doc.shown_stories() {
        let running = matches!(story, StoryRef::Part(id) if doc.parts.get(&id).is_some_and(|p| {
            matches!(p.kind, wordcraft_doc::PartKind::Header | wordcraft_doc::PartKind::Footer)
        }));
        for path in doc.para_paths(story) {
            let Some(p) = doc.para(story, &path) else {
                continue;
            };
            if running && !p.text.trim().is_empty() {
                add(Part::HeadersFooters, p.text.clone(), 1);
            }
            let breaks = p.text.matches(wordcraft_doc::para::PAGE_BREAK).count()
                + usize::from(p.props.page_break_before == Some(true));
            if breaks > 0 {
                add(Part::PageBreaks, String::new(), breaks);
            }
            paragraph(doc, p, &mut add);
            for o in &p.objects {
                object(o, &mut add);
            }
        }
    }
    for table in doc.body.iter().filter_map(|b| b.as_table()) {
        for cell in table.rows.iter().flat_map(|row| &row.cells) {
            if cell.props.span > 1 {
                add(Part::Tables, "span".into(), 1);
            }
            if let Some(color) = cell.props.shading {
                add(Part::Tables, format!("{color:?}"), 1);
            }
        }
    }
    let sections = doc.sections();
    add(Part::PageSetup, "sections".into(), sections.len());
    for (_, section) in &sections {
        if section.landscape {
            add(Part::PageSetup, "landscape".into(), 1);
        }
        if section.columns.count > 1 {
            add(Part::PageSetup, "columns".into(), 1);
        }
    }
    if !doc.comments.is_empty() {
        add(Part::Comments, String::new(), doc.comments.len());
    }
    if !doc.revisions.is_empty() {
        add(Part::TrackedChanges, String::new(), 1);
    }
    found
}

fn paragraph(doc: &Document, p: &Paragraph, add: &mut impl FnMut(Part, String, usize)) {
    let style = p.props.style.as_deref();
    let plain = doc.styles.resolve_para(&ParaProps {
        style: p.props.style.clone(),
        numbering: p.props.numbering.clone(),
        ..Default::default()
    });
    let shown = doc.styles.resolve_para(&p.props);
    let mut differs = |name: &str, value: String, plain: String| {
        if value != plain {
            add(Part::ParagraphFormat, format!("{name} {value}"), 1);
        }
    };
    let align = |a: Align| format!("{a:?}");
    differs("align", align(shown.align), align(plain.align));
    for (name, value, plain) in [
        ("left", shown.indent_left, plain.indent_left),
        ("right", shown.indent_right, plain.indent_right),
        ("first", shown.indent_first, plain.indent_first),
        ("before", shown.space_before, plain.space_before),
        ("after", shown.space_after, plain.space_after),
    ] {
        differs(name, format!("{value:.0}"), format!("{plain:.0}"));
    }
    let line = |value| format!("{value:?}");
    differs("line", line(shown.line_spacing), line(plain.line_spacing));
    differs(
        "shading",
        format!("{:?}", shown.shading),
        format!("{:?}", plain.shading),
    );
    differs(
        "borders",
        shown.borders.is_some().to_string(),
        plain.borders.is_some().to_string(),
    );
    let plain = doc.styles.resolve_char(style, &CharProps::default());
    for (range, props) in p.run_ranges() {
        let text = &p.text[range];
        // Spaces show few of these, and some writers move them out of the formatted text.
        let n = text.chars().filter(|c| c.is_alphanumeric()).count();
        if n == 0 {
            continue;
        }
        let shown = doc.styles.resolve_char(style, props);
        let link = shown.link.is_some();
        for (name, value, plain) in [
            ("font", shown.font.clone(), plain.font.clone()),
            (
                "size",
                format!("{:.1}", shown.size),
                format!("{:.1}", plain.size),
            ),
            ("bold", shown.bold.to_string(), plain.bold.to_string()),
            ("italic", shown.italic.to_string(), plain.italic.to_string()),
            ("strike", shown.strike.to_string(), plain.strike.to_string()),
            (
                "highlight",
                format!("{:?}", shown.highlight),
                format!("{:?}", plain.highlight),
            ),
            (
                "shading",
                format!("{:?}", shown.shading),
                format!("{:?}", plain.shading),
            ),
            (
                "place",
                format!("{:?}", shown.vert_align),
                format!("{:?}", plain.vert_align),
            ),
            (
                "caps",
                format!("{} {}", shown.caps, shown.small_caps),
                format!("{} {}", plain.caps, plain.small_caps),
            ),
            // A link has its own.
            (
                "underline",
                format!("{:?}", shown.underline),
                format!(
                    "{:?}",
                    if link {
                        shown.underline
                    } else {
                        plain.underline
                    }
                ),
            ),
            (
                "color",
                format!("{:?}", shown.color),
                format!("{:?}", if link { shown.color } else { plain.color }),
            ),
        ] {
            if value != plain {
                add(Part::TextFormat, format!("{name} {value}"), n);
            }
        }
        if let Some(link) = shown.link {
            add(Part::Links, link, n);
        }
    }
}

fn object(object: &InlineObject, add: &mut impl FnMut(Part, String, usize)) {
    match object {
        InlineObject::Image { .. } => add(Part::Images, String::new(), 1),
        InlineObject::Graphic { .. } | InlineObject::Shape { .. } | InlineObject::Group { .. } => {
            add(Part::Shapes, String::new(), 1);
        }
        InlineObject::Equation { .. } => add(Part::Equations, String::new(), 1),
        InlineObject::NoteRef { .. } => add(Part::Notes, String::new(), 1),
        InlineObject::BookmarkStart { .. } => add(Part::Bookmarks, String::new(), 1),
        _ => {}
    }
}
