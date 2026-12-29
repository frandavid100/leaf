//! Move list items one level down or up, also when a style gives the list.
//!
//! WordCraft changes the level number of lists applied to the paragraph itself. Many Word
//! documents number with styles instead ("List Bullet", "List Bullet 2"…), often with lists
//! of a single level, where the next number has no bullet and no indent at all.
use serde_json::{Value, json};
use std::sync::Arc;
use wordcraft_doc::{Paragraph, Pos, Style, numbering::Level, props::NumRef};
use wordcraft_engine::{CmdError, CmdResult, CommandSpec, Registry, Session};

const COMMAND: &str = "leaf.listStep";
const DEEPEST: u8 = 8;

/// What a step changes in one list item.
#[derive(Debug, PartialEq)]
enum Step {
    Style(String),
    Level(NumRef),
    /// Move the whole item, bullet included, because its list has no other level.
    Indent(f32),
    /// Back to the indent its list gives.
    ListIndent,
}

/// Whether the caret is where Tab moves a list item, or every selected paragraph is one.
pub fn tab_moves(s: &mut Session) -> bool {
    if !all_items(s) {
        return false;
    }
    let focus = s.sel.focus.clone();
    if !s.sel.is_collapsed() {
        let (start, end) = s.sel.ordered();
        let whole = start.off == 0 && s.doc.para_at(&start).is_some_and(|p| end.off == p.len());
        return start.path != end.path || whole;
    }
    if focus.off == 0 {
        return true;
    }
    let corrections = &s.prefs.autocorrect;
    if !corrections.enabled || !corrections.tab_indent {
        return false;
    }
    let page = s.page_hint;
    s.layout()
        .line_bounds(&focus, page)
        .is_some_and(|(start, _)| start == focus)
}

/// Whether every selected paragraph is a list item.
pub fn all_items(s: &Session) -> bool {
    let positions = crate::text_properties::paragraph_positions(s);
    !positions.is_empty()
        && positions.iter().all(|pos| {
            s.doc
                .para_at(pos)
                .is_some_and(|p| numbering(s, p).is_some())
        })
}

/// Move the selected list items one level down, or up.
pub fn step(s: &mut Session, deeper: bool) -> Result<(), String> {
    if s.registry.get(COMMAND).is_none() {
        let mut specs = s.registry.all().to_vec();
        specs.push(CommandSpec::new(
            COMMAND,
            "Change List Level",
            "Paragraph",
            command,
        ));
        s.registry = Arc::new(Registry::new(specs));
    }
    if !crate::text_properties::paragraph_positions(s)
        .iter()
        .any(|pos| next(s, pos, deeper).is_some())
    {
        return Ok(());
    }
    s.run(COMMAND, &json!({"deeper": deeper}))
        .map(|_| ())
        .map_err(|e| e.to_string())
}

fn command(s: &mut Session, args: &Value) -> CmdResult {
    let deeper = args["deeper"]
        .as_bool()
        .ok_or_else(|| CmdError::Params("Invalid list step".into()))?;
    for pos in crate::text_properties::paragraph_positions(s) {
        let Some(step) = next(s, &pos, deeper) else {
            continue;
        };
        let paragraph = s.doc.para_mut(pos.story, &pos.path)?;
        let props = &mut paragraph.props;
        props.indent_left_chars = None;
        if !matches!(step, Step::Indent(_)) {
            props.indent_left = None;
            props.indent_first = None;
            props.indent_first_chars = None;
        }
        match step {
            Step::Style(id) => {
                props.style = Some(id);
                props.numbering = None;
            }
            Step::Level(numbering) => props.numbering = Some(numbering),
            Step::Indent(left) => props.indent_left = Some(left),
            Step::ListIndent => {}
        }
        paragraph.touch();
    }
    Ok(json!({}))
}

fn numbering(s: &Session, p: &Paragraph) -> Option<NumRef> {
    s.doc
        .styles
        .resolve_para(&p.props)
        .numbering
        .filter(|n| n.num != 0)
}

fn next(s: &Session, pos: &Pos, deeper: bool) -> Option<Step> {
    let paragraph = s.doc.para_at(pos)?;
    let current = numbering(s, paragraph)?;
    let from_style = paragraph.props.numbering.is_none();
    let another = other_level(s, pos, paragraph, current, deeper);
    let list_left = list_indent(s, paragraph, current, from_style)?;
    let left = paragraph.props.indent_left.unwrap_or(list_left);
    let step = s.doc.settings.default_tab.max(1.0);
    if deeper {
        return another.or_else(|| (current.level < DEEPEST).then_some(Step::Indent(left + step)));
    }
    // An item moved as a whole goes back the same way.
    if left > list_left && other_level(s, pos, paragraph, current, true).is_none() {
        return Some(if left - step > list_left {
            Step::Indent(left - step)
        } else {
            Step::ListIndent
        });
    }
    another
}

/// The level below or above in the same list, or the style that stands for it.
fn other_level(
    s: &Session,
    pos: &Pos,
    p: &Paragraph,
    current: NumRef,
    deeper: bool,
) -> Option<Step> {
    let level = if deeper {
        Some(current.level + 1).filter(|level| *level <= DEEPEST)
    } else {
        current.level.checked_sub(1)
    };
    let definition = level.and_then(|level| s.doc.numbering.level(current.num, level));
    if let Some(style) = standing_for(s, p, current) {
        let linked = definition
            .and_then(|level| level.style.as_deref())
            .and_then(|id| s.doc.styles.get(id));
        if let Some(style) = linked {
            return Some(Step::Style(style.id.clone()));
        }
        if let Some(target) = related_style(s, style, deeper) {
            let numbering = target.para.numbering?;
            return Some(if keeps_style(s, pos, p, target) {
                Step::Level(numbering)
            } else {
                Step::Style(target.id.clone())
            });
        }
    }
    definition.filter(|level| visible(level))?;
    Some(Step::Level(NumRef {
        num: current.num,
        level: level?,
    }))
}

/// The style that gives an item its level: its own, or the one of the family whose list was
/// applied to it by `keeps_style`.
fn standing_for<'a>(s: &'a Session, p: &Paragraph, current: NumRef) -> Option<&'a Style> {
    let own = s.doc.styles.get(p.props.style.as_deref()?)?;
    if p.props.numbering.is_none() {
        return Some(own);
    }
    std::iter::successors(Some(own), |style| related_style(s, style, true))
        .chain(std::iter::successors(Some(own), |style| {
            related_style(s, style, false)
        }))
        .find(|style| style.para.numbering == Some(current))
}

/// Whether a new level must leave the style alone. Word's list styles drop the space between
/// paragraphs of the same style, so changing only one of them would push the items apart. The
/// item then takes the list of the other style, unless an item beside it already has that style.
fn keeps_style(s: &Session, pos: &Pos, p: &Paragraph, target: &Style) -> bool {
    if p.props.style.as_deref() == Some(target.id.as_str())
        || !s.doc.styles.resolve_para(&p.props).contextual_spacing
    {
        return false;
    }
    let last = pos.path.last();
    let beside = |last: Option<usize>| {
        let path = pos.path.with_last(last?);
        s.doc.para(pos.story, &path)?.props.style.as_deref()
    };
    let beside = [beside(last.checked_sub(1)), beside(last.checked_add(1))];
    beside.contains(&p.props.style.as_deref()) && !beside.contains(&Some(target.id.as_str()))
}

/// Word's list styles come in families, one per level: "List Bullet", "List Bullet 2"…
fn related_style<'a>(s: &'a Session, style: &Style, deeper: bool) -> Option<&'a Style> {
    let name = style.name.to_lowercase();
    let family = ["list bullet", "list number"]
        .into_iter()
        .find(|family| name.starts_with(family))?;
    let rest = name[family.len()..].trim();
    let number: u8 = if rest.is_empty() {
        1
    } else {
        rest.parse().ok().filter(|n| (2..=5).contains(n))?
    };
    let other = match (number, deeper) {
        (5, true) | (1, false) => return None,
        (n, true) => format!("{family} {}", n + 1),
        (2, false) => family.to_owned(),
        (n, false) => format!("{family} {}", n - 1),
    };
    let found = s.doc.styles.find(&other)?;
    found.para.numbering.filter(|n| n.num != 0)?;
    Some(found)
}

/// A list of one level is read with its other levels empty: no bullet and no indent.
fn visible(level: &Level) -> bool {
    !level.text.is_empty() || level.indent > 0.0
}

/// Where the list itself puts the text of an item.
fn list_indent(s: &Session, p: &Paragraph, current: NumRef, from_style: bool) -> Option<f32> {
    let styles = &s.doc.styles;
    let style = p.props.style.as_deref().unwrap_or("Normal");
    if from_style && styles.indents_over_list(style).0 {
        let mut props = p.props.clone();
        props.indent_left = None;
        props.indent_left_chars = None;
        return Some(styles.resolve_para(&props).indent_left);
    }
    let level = s.doc.numbering.level(current.num, current.level)?;
    Some(level.indent)
}
