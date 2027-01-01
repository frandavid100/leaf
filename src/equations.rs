//! Writing equations, and changing the ones a document has without losing what they say.
//!
//! The text is in [`crate::equation_text`]; here it meets the document. An equation of a file can
//! be changed if one of the notations says all of it. What the person doesn't touch stays as it
//! was, down to the size of its letters.
pub use crate::equation_text::Notation;
use crate::{
    PageImage,
    equation_text::{self as text, Problem},
};
use craft_math::math::Arg;
use serde_json::{Value, json};
use wordcraft_doc::{Document, InlineObject, Pos, StoryRef, math as doc_math};
use wordcraft_engine::{CmdError, CmdResult, CommandSpec, Registry, Session};

/// The equation at the caret or selected.
#[derive(Clone, Debug)]
pub struct Equation {
    pub pos: Pos,
    /// On a line of its own.
    pub display: bool,
    /// What it says in each notation. Without either it can't be changed, only kept.
    pub unicode: Option<String>,
    pub latex: Option<String>,
    nodes: Arg,
}

impl Equation {
    pub fn text(&self, notation: Notation) -> Option<&str> {
        match notation {
            Notation::UnicodeMath => self.unicode.as_deref(),
            Notation::Latex => self.latex.as_deref(),
        }
    }

    /// What it looks like, also when it can only be kept.
    pub fn draw(&self, scale: f32) -> Option<PageImage> {
        draw_nodes(to_engine(&self.nodes)?, self.display, scale)
    }

    pub fn editable(&self) -> bool {
        self.unicode.is_some() || self.latex.is_some()
    }
}

/// Where the equation at the caret is. Cheap: it reads nothing of the equation.
pub fn at(s: &Session) -> Option<Pos> {
    let (a, b) = s.sel.ordered();
    let mark = wordcraft_doc::para::OBJ.len_utf8();
    if !s.sel.is_collapsed() && (a.path != b.path || b.off != a.off + mark) {
        return None;
    }
    let focus = &s.sel.focus;
    let before = Pos {
        off: focus.off.saturating_sub(mark),
        ..focus.clone()
    };
    [focus.clone(), before, a]
        .into_iter()
        .find(|pos| equation(&s.doc, pos).is_some())
}

fn equation<'a>(doc: &'a Document, pos: &Pos) -> Option<&'a InlineObject> {
    doc.para_at(pos)?
        .object_at(pos.off)
        .filter(|object| matches!(object, InlineObject::Equation { .. }))
}

pub fn target(s: &Session) -> Option<Equation> {
    let pos = at(s)?;
    let InlineObject::Equation {
        linear,
        math,
        display,
    } = equation(&s.doc, &pos)?
    else {
        return None;
    };
    let nodes: Arg = if math.nodes.is_empty() {
        craft_math::math::parse_linear(linear)
    } else {
        from_engine(&math.nodes)?
    };
    let write = |notation| text::write(&nodes, notation).filter(|_| keeps_all(&math.omml));
    Some(Equation {
        display: *display,
        unicode: write(Notation::UnicodeMath),
        latex: write(Notation::Latex),
        pos,
        nodes,
    })
}

/// The tree of the engine and the one of `craft-math` are the same, field by field.
fn from_engine(nodes: &doc_math::Arg) -> Option<Arg> {
    serde_json::from_value(serde_json::to_value(nodes).ok()?).ok()
}

fn to_engine(nodes: &Arg) -> Option<doc_math::Arg> {
    serde_json::from_value(serde_json::to_value(nodes).ok()?).ok()
}

/// Whether the tree has all that the file says of the equation. The rest stays only while the
/// equation isn't changed, so losing it has to be impossible.
fn keeps_all(omml: &str) -> bool {
    use quick_xml::events::Event;
    if omml.is_empty() {
        return true;
    }
    let mut reader = quick_xml::Reader::from_str(omml);
    // Inside the marks Word leaves on a structure's own sign, which nobody sees.
    let mut control = 0_u32;
    loop {
        let (element, empty) = match reader.read_event() {
            Ok(Event::Start(element)) => (element, false),
            Ok(Event::Empty(element)) => (element, true),
            Ok(Event::End(element)) => {
                if element.name().as_ref() == b"m:ctrlPr" {
                    control = control.saturating_sub(1);
                }
                continue;
            }
            Ok(Event::Eof) => return true,
            Ok(_) => continue,
            Err(_) => return false,
        };
        if element.name().as_ref() == b"m:ctrlPr" {
            control += u32::from(!empty);
            continue;
        }
        if control > 0 {
            continue;
        }
        let value = element
            .attributes()
            .flatten()
            .find(|a| a.key.local_name().as_ref() == b"val")
            .map(|a| a.value.into_owned());
        let value = value.as_deref();
        let off = matches!(value, Some(b"0" | b"off" | b"false" | b"none"));
        let lost = match element.name().as_ref() {
            // Changes that someone has to accept or reject, and what isn't an equation.
            b"w:ins"
            | b"w:del"
            | b"w:moveFrom"
            | b"w:moveTo"
            | b"w:sdt"
            | b"w:hyperlink"
            | b"w:fldSimple"
            | b"w:fldChar"
            | b"w:instrText"
            | b"w:drawing"
            | b"w:pict"
            | b"w:object"
            | b"w:footnoteReference"
            | b"w:endnoteReference"
            | b"w:commentReference"
            | b"w:commentRangeStart"
            | b"w:bookmarkStart"
            | b"w:br"
            | b"mc:AlternateContent" => true,
            b"w:highlight" | b"w:u" | b"w:strike" | b"w:dstrike" | b"w:bdr" | b"w:shd"
            | b"w:vertAlign" | b"w:vanish" | b"w:rPrChange" => {
                !off && value != Some(b"clear") && value != Some(b"baseline")
            }
            b"m:baseJc" => value != Some(b"center"),
            b"m:rSpRule" | b"m:cGpRule" | b"m:rSp" | b"m:cGp" | b"m:cSp" | b"m:argSz" => !off,
            b"m:maxDist" | b"m:objDist" | b"m:transp" | b"m:aln" | b"m:diff" => !off,
            _ => false,
        };
        if lost {
            return false;
        }
    }
}

/// Why a text can't be inserted.
#[derive(Clone, Debug)]
pub struct Fault {
    pub message: String,
    /// Writing more is enough, so there is nothing to correct.
    pub pending: bool,
}

impl From<Fault> for String {
    fn from(fault: Fault) -> String {
        fault.message
    }
}

/// What to tell the person about a text that isn't an equation yet.
fn explain(problem: &Problem) -> Fault {
    let pending = matches!(
        problem,
        Problem::Empty | Problem::Unfinished | Problem::EmptyBox
    );
    let message = match problem {
        Problem::Empty => crate::t!("Write the equation.").into(),
        Problem::TooLong => crate::t!("The equation is too long.").into(),
        Problem::Unfinished => crate::t!("Complete the expression and match its brackets.").into(),
        Problem::EmptyBox => crate::t!("Fill in or delete the empty boxes.").into(),
        Problem::Unknown(name) => crate::i18n::interpolate(
            crate::t!("Equations cannot include {command}."),
            &[("command", name.clone())],
        ),
    };
    Fault { message, pending }
}

/// The equation that a text says, or what it lacks.
fn read(text: &str, notation: Notation) -> Result<Arg, Fault> {
    let nodes = text::read(text, notation).map_err(|problem| explain(&problem))?;
    if depth(&nodes) > MAX_DEPTH {
        return Err(Fault {
            message: crate::t!("The equation has too many structures inside others.").into(),
            pending: false,
        });
    }
    Ok(nodes)
}

pub fn validate(text: &str, notation: Notation) -> Result<(), Fault> {
    read(text, notation)?;
    if text.contains(EMPTY_BOX) {
        return Err(explain(&Problem::EmptyBox));
    }
    Ok(())
}

/// The slot of a structure that nobody has filled in.
pub const EMPTY_BOX: char = '⬚';

/// As deep as the engine lets an equation be.
const MAX_DEPTH: usize = 31;

fn depth(nodes: &Arg) -> usize {
    use craft_math::{MNode, math_tree};
    let inside = |node: &MNode| {
        let cost = match node {
            MNode::Matrix { .. } | MNode::Delim { .. } | MNode::EqArr { .. } => 2,
            _ => 1,
        };
        let deepest = (0..math_tree::child_count(node))
            .filter_map(|i| math_tree::child(node, i).map(depth))
            .max();
        deepest.map_or(0, |deepest| deepest + cost)
    };
    nodes.iter().map(inside).max().unwrap_or(0).max(1)
}

/// The text in the other notation, if it can say the same.
pub fn convert(text: &str, from: Notation, to: Notation) -> Option<String> {
    text::convert(text, from, to)
}

fn is_latex_name(c: char) -> bool {
    c.is_ascii_alphabetic()
}

/// Whether the text can only be LaTeX, wherever it comes from.
pub fn looks_like_latex(text: &str) -> bool {
    let text = text.trim_start();
    if ["$", "\\[", "\\("]
        .iter()
        .any(|start| text.starts_with(start))
    {
        return true;
    }
    text.split('\\').skip(1).any(|part| {
        let end = part.find(|c| !is_latex_name(c));
        let name = &part[..end.unwrap_or(part.len())];
        // Without an end, the name may be half written.
        // Some structures of LaTeX are signs in UnicodeMath, with other uses.
        let structure = part[name.len()..].starts_with('{') || ["left", "right"].contains(&name);
        end.is_some()
            && !name.is_empty()
            && (structure || crate::equation_palette::sign(name).is_none())
    })
}

/// The first sign called by its LaTeX name in a text in UnicodeMath, as Word takes them: where it
/// is, in characters, and what it is. A space after the name only ends it.
pub fn named_sign(text: &str) -> Option<(usize, usize, char)> {
    let chars: Vec<char> = text.chars().collect();
    let start = chars.iter().position(|c| *c == '\\')?;
    let length = chars[start + 1..].iter().position(|c| !is_latex_name(*c))?;
    let end = start + 1 + length;
    let name: String = chars[start + 1..end].iter().collect();
    let sign = crate::equation_palette::sign(&name)?;
    Some((start, end + usize::from(chars[end] == ' '), sign))
}

/// Insert an equation, or change the one at the caret.
pub fn apply(s: &mut Session, new: &str, notation: Notation, display: bool) -> Result<(), String> {
    let existing = target(s);
    let nodes = match &existing {
        Some(old) => {
            let Some(before) = old.text(notation) else {
                return Err(crate::t!("This equation has something that the editor cannot write, so it can only be kept as it is.").into());
            };
            if before == new {
                if old.display == display {
                    return Ok(());
                }
                old.nodes.clone()
            } else {
                // What the file already had may have empty boxes.
                if !before.contains(EMPTY_BOX) {
                    validate(new, notation)?;
                }
                let seen = read(before, notation)?;
                text::weave(&old.nodes, &seen, &read(new, notation)?)
            }
        }
        None => {
            validate(new, notation)?;
            read(new, notation)?
        }
    };
    if s.registry.get(COMMAND).is_none() {
        let mut specs = s.registry.all().to_vec();
        specs.push(CommandSpec::new(
            COMMAND,
            "Set Equation",
            "Equation",
            set_nodes,
        ));
        s.registry = std::sync::Arc::new(Registry::new(specs));
    }
    let unchanged = existing.as_ref().is_some_and(|old| old.nodes == nodes);
    let snapshot = s.edit_snapshot();
    let mark = s.undo_mark();
    let result = (|| -> Result<(), String> {
        let run = |s: &mut Session, name: &str, value: Value| {
            s.run(name, &value).map(drop).map_err(|e| e.to_string())
        };
        if let Some(old) = &existing {
            crate::selection::set_caret(s, &old.pos, false)?;
        } else {
            run(
                s,
                "insert.equation",
                json!({"linear": "x", "display": display, "edit": false}),
            )?;
            s.join_next_undo();
        }
        if !unchanged {
            run(s, COMMAND, json!({ "nodes": nodes }))?;
        }
        if existing.as_ref().is_some_and(|old| old.display != display) {
            if !unchanged {
                s.join_next_undo();
            }
            run(s, "equation.display", json!({"value": display}))?;
        }
        Ok(())
    })();
    if result.is_err() {
        s.restore(snapshot);
    } else {
        s.merge_undo_since(mark);
    }
    result
}

const COMMAND: &str = "leaf.equation";

/// The engine's own command takes a text, and a text can't say the size of the letters.
fn set_nodes(s: &mut Session, value: &Value) -> CmdResult {
    let missing = || CmdError::Failed("no equation at the caret".into());
    let nodes: doc_math::Arg = serde_json::from_value(value["nodes"].clone())
        .map_err(|e| CmdError::Params(e.to_string()))?;
    let at = at(s).ok_or_else(missing)?;
    let paragraph = s.doc.para_mut(at.story, &at.path)?;
    let Some(InlineObject::Equation { linear, math, .. }) = paragraph.object_at_mut(at.off) else {
        return Err(missing());
    };
    *linear = doc_math::to_linear(&nodes);
    math.nodes = nodes;
    math.linear = false;
    // The source in the file says the old equation.
    math.omml.clear();
    paragraph.touch();
    Ok(json!({}))
}

/// What is selected, if it can start an equation: part of a line, as in Word.
pub fn selected_text(s: &Session) -> Option<String> {
    let (a, b) = s.sel.ordered();
    if s.sel.is_collapsed() || a.path != b.path || a.story != b.story {
        return None;
    }
    let text = s.doc.para_at(&a)?.text.get(a.off..b.off)?.trim();
    let short = text.chars().count() <= 200 && !text.contains(wordcraft_doc::para::OBJ);
    (short && !text.is_empty()).then(|| text.to_owned())
}

/// A picture of the equation that a text says, `scale` pixels for each point, without the
/// paper around it. Black on white.
pub fn draw(text: &str, notation: Notation, display: bool, scale: f32) -> Result<PageImage, Fault> {
    // UnicodeMath reads a slot as nothing at all, and here it has to be seen.
    let nodes = match notation {
        Notation::UnicodeMath => {
            let nodes = read(&text.replace(EMPTY_BOX, SLOT), notation)?;
            serde_json::to_string(&nodes)
                .ok()
                .and_then(|json| serde_json::from_str(&json.replace(SLOT, "⬚")).ok())
        }
        Notation::Latex => to_engine(&read(text, notation)?),
    };
    let nodes = nodes.ok_or_else(|| explain(&Problem::Unfinished))?;
    draw_nodes(nodes, display, scale).ok_or_else(|| explain(&Problem::TooLong))
}

/// A private character, which is an operand like any letter.
const SLOT: &str = "\u{E0B0}";

/// Points. Wider than any equation that fits a page, so that lines only break where asked.
const PAPER: (f32, f32) = (1400.0, 700.0);

/// Pixels for each point, only to find how much room the equation takes.
const SKETCH: f32 = 0.5;

fn draw_nodes(nodes: doc_math::Arg, display: bool, scale: f32) -> Option<PageImage> {
    let math = doc_math::Math {
        nodes,
        ..Default::default()
    };
    let equation = InlineObject::Equation {
        linear: String::new(),
        display,
        math,
    };
    // A picture of the whole paper would take tens of megabytes at each key pressed.
    let sketch = crop(&draw_on(PAPER, &equation, SKETCH)?)?;
    let room = |pixels: u32| pixels as f32 / SKETCH + 2.0 * MARGIN + 12.0;
    crop(&draw_on(
        (room(sketch.width), room(sketch.height)),
        &equation,
        scale,
    )?)
}

const MARGIN: f32 = 10.0;

fn draw_on(paper: (f32, f32), equation: &InlineObject, scale: f32) -> Option<PageImage> {
    let mut doc = Document::from_text("");
    let section = &mut doc.last_section;
    (section.page_w, section.page_h) = paper;
    (section.margin_left, section.margin_right) = (MARGIN, MARGIN);
    (section.margin_top, section.margin_bottom) = (MARGIN, MARGIN);
    let start = Pos {
        story: StoryRef::Body,
        path: doc.para_paths(StoryRef::Body).into_iter().next()?,
        off: 0,
    };
    doc.insert_object(&start, equation.clone(), &Default::default())
        .ok()?;
    let mut session = Session::new(doc);
    let page = session.layout().pages.first()?.clone();
    let image = wordcraft_render::render_page(&session.doc, &page, scale, &Default::default());
    Some(PageImage {
        width: image.width,
        height: image.height,
        rgba: image.pixels,
        total_pages: 1,
    })
}

/// Only the part with something drawn.
fn crop(image: &PageImage) -> Option<PageImage> {
    let width = image.width as usize;
    let inked = |pixel: &[u8]| pixel[..3].iter().any(|c| *c < 250);
    let rows: Vec<&[u8]> = image.rgba.chunks_exact(width.max(1) * 4).collect();
    let top = rows.iter().position(|row| row.chunks_exact(4).any(inked))?;
    let bottom = rows
        .iter()
        .rposition(|row| row.chunks_exact(4).any(inked))?;
    let left = rows[top..=bottom]
        .iter()
        .filter_map(|row| row.chunks_exact(4).position(inked))
        .min()?;
    let right = rows[top..=bottom]
        .iter()
        .filter_map(|row| row.chunks_exact(4).rposition(inked))
        .max()?;
    let rgba: Vec<u8> = rows[top..=bottom]
        .iter()
        .flat_map(|row| &row[left * 4..(right + 1) * 4])
        .copied()
        .collect();
    Some(PageImage {
        width: (right + 1 - left) as u32,
        height: (bottom + 1 - top) as u32,
        rgba,
        total_pages: 1,
    })
}
