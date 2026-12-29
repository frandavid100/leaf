//! Native formatting commands routed to the WordCraft engine.
use serde_json::json;
use wordcraft_doc::Pos;
use wordcraft_engine::{Selection, Session};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Format {
    Bold,
    Italic,
    Underline,
    Strikethrough,
    Subscript,
    Superscript,
    /// Lowercase, UPPERCASE and Capitalize Each Word, in turn.
    NextCase,
    Normal,
    NoSpacing,
    Heading1,
    Heading2,
    Heading3,
    Heading4,
    Heading5,
    Heading6,
    AlignLeft,
    AlignCenter,
    AlignRight,
    Justify,
    FontSize(u8),
    Bullets,
    Numbering,
    Indent,
    Outdent,
    SingleSpacing,
    OneAndHalfSpacing,
    DoubleSpacing,
}

pub fn apply(session: &mut Session, action: Format) -> Result<(), String> {
    let (name, params) = match action {
        Format::Bullets => ("para.bullets", json!({})),
        Format::Numbering => ("para.numbering", json!({})),
        Format::Indent => ("para.indent", json!({})),
        Format::Outdent => ("para.outdent", json!({})),
        Format::Bold => ("format.bold", json!({})),
        Format::Italic => ("format.italic", json!({})),
        Format::Underline => ("format.underline", json!({})),
        Format::Strikethrough => ("format.strikethrough", json!({})),
        Format::Subscript => ("format.subscript", json!({})),
        Format::Superscript => ("format.superscript", json!({})),
        Format::NextCase => ("format.changeCase", json!({})),
        Format::SingleSpacing => ("para.lineSpacing", json!({"value": 1.0})),
        Format::OneAndHalfSpacing => ("para.lineSpacing", json!({"value": 1.5})),
        Format::DoubleSpacing => ("para.lineSpacing", json!({"value": 2.0})),
        Format::NoSpacing => ("para.style", json!({"style":"NoSpacing"})),
        Format::Normal => ("para.normal", json!({})),
        Format::Heading1 => ("para.heading1", json!({})),
        Format::Heading2 => ("para.heading2", json!({})),
        Format::Heading3 => ("para.heading3", json!({})),
        Format::Heading4 => ("para.style", json!({"style": "Heading4"})),
        Format::Heading5 => ("para.style", json!({"style": "Heading5"})),
        Format::Heading6 => ("para.style", json!({"style": "Heading6"})),
        Format::AlignLeft => ("para.alignLeft", json!({})),
        Format::AlignCenter => ("para.alignCenter", json!({})),
        Format::AlignRight => ("para.alignRight", json!({})),
        Format::Justify => ("para.justify", json!({})),
        Format::FontSize(size) if (6..=96).contains(&size) => {
            ("format.size", json!({"size": size}))
        }
        Format::FontSize(_) => {
            return Err(wordcraft_gnome::t!("Font size must be between 6 and 96 points").into());
        }
    };
    let align = match name {
        "para.alignLeft" => Some("left"),
        "para.alignCenter" => Some("center"),
        "para.alignRight" => Some("right"),
        _ => None,
    };
    if let Some(result) =
        align.and_then(|align| wordcraft_gnome::pictures::align_floating(session, align))
    {
        return result;
    }
    let touched = (name == "format.changeCase")
        .then(|| touching_word(session))
        .flatten();
    if let Some((start, end)) = &touched {
        // The engine only takes the word when the caret is inside it, and leaves the caret
        // at the start.
        let caret = session.sel.focus.clone();
        session.sel = Selection {
            anchor: start.clone(),
            focus: end.clone(),
        };
        let result = session.run(name, &params);
        // "ß" becomes "SS": keep the caret at the end, or within the changed word.
        let last = session.sel.ordered().1;
        let within = caret != *end
            && caret.off < last.off
            && session
                .doc
                .para_at(&caret)
                .is_some_and(|p| p.text.is_char_boundary(caret.off));
        session.sel = Selection::caret(if within { caret } else { last });
        return result.map(|_| ()).map_err(|error| error.to_string());
    }
    session.run(name, &params).map_err(|err| err.to_string())?;
    Ok(())
}

/// The word around the caret, also when the caret is at its start or end.
fn touching_word(session: &Session) -> Option<(Pos, Pos)> {
    if !session.sel.is_collapsed() {
        return None;
    }
    let caret = &session.sel.focus;
    let text = &session.doc.para_at(caret)?.text;
    let (before, after) = (text.get(..caret.off)?, text.get(caret.off..)?);
    let word = |c: char| c.is_alphanumeric() || matches!(c, '\'' | '’' | '_');
    let start = before.trim_end_matches(word).len();
    let end = caret.off + (after.len() - after.trim_start_matches(word).len());
    let at = |off| Pos {
        off,
        ..caret.clone()
    };
    (start < end).then(|| (at(start), at(end)))
}

/// A point size may include decimals; reject non-finite input before dispatch.
pub fn size(session: &mut Session, points: f64) -> Result<(), String> {
    if !points.is_finite() || !(1.0..=1638.0).contains(&points) {
        return Err(wordcraft_gnome::t!("Size must be between 1 and 1638 points").into());
    }
    session
        .run("format.size", &json!({"size":points}))
        .map_err(|e| e.to_string())?;
    Ok(())
}

pub fn font(session: &mut Session, name: &str) -> Result<(), String> {
    let name = name.trim();
    if name.is_empty() {
        return Err(wordcraft_gnome::t!("Choose a font family").into());
    }
    session
        .run("format.font", &json!({"name":name}))
        .map_err(|e| e.to_string())?;
    Ok(())
}
