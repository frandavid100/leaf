//! Bridge between WordCraft's selection and its GTK representation.
//! This module does not depend on GTK.
use serde_json::json;
use wordcraft_doc::{Pos, StoryRef};
use wordcraft_engine::Session;

#[derive(Clone, Debug, PartialEq)]
pub struct Rect {
    pub page: usize,
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct SelectionGeometry {
    pub highlights: Vec<Rect>,
    pub caret: Option<Rect>,
}

pub fn hit(session: &mut Session, page: usize, x: f32, y: f32) -> Option<Pos> {
    if !x.is_finite() || !y.is_finite() {
        return None;
    }
    session.layout().hit(page, x, y, StoryRef::Body)
}

/// Use WordCraft's caret command rather than modifying selection state from GTK.
pub fn set_caret(session: &mut Session, pos: &Pos, extend: bool) -> Result<(), String> {
    session
        .run("caret.set", &json!({"pos": pos, "extend": extend}))
        .map_err(|e| e.to_string())?;
    Ok(())
}

pub fn select_range(session: &mut Session, anchor: &Pos, focus: &Pos) -> Result<(), String> {
    if anchor.story == focus.story
        && anchor.path.cell().is_some()
        && anchor.path.cell() != focus.path.cell()
    {
        set_caret(session, anchor, false)?;
        return set_caret(session, focus, true);
    }
    session
        .run("select.range", &json!({"anchor": anchor, "focus": focus}))
        .map_err(|e| e.to_string())?;
    Ok(())
}

/// Keep the engine's script-aware word boundaries, excluding its optional
/// trailing spaces. The selection itself, rather than copied output, is changed.
pub fn word_range(session: &Session, pos: &Pos) -> Option<(Pos, Pos)> {
    let p = session.doc.para_at(pos)?;
    let (a, b) = p.word_at(pos.off);
    let end = a + p.text[a..b].trim_end_matches(char::is_whitespace).len();
    let mut start = pos.clone();
    start.off = a;
    let mut finish = pos.clone();
    finish.off = if end > a { end } else { b };
    Some((start, finish))
}

pub fn word_drag_range(session: &Session, start: &(Pos, Pos), target: &Pos) -> Option<(Pos, Pos)> {
    if target.story != start.0.story {
        return None;
    }
    let (a, b) = word_range(session, target)?;
    Some(if target < &start.0 {
        (start.1.clone(), a)
    } else {
        (start.0.clone(), b.max(start.1.clone()))
    })
}

pub fn paragraph_drag_range(
    session: &mut Session,
    start: &(Pos, Pos),
    target: &Pos,
) -> Option<(Pos, Pos)> {
    if target.story != start.0.story || session.doc.para_at(target).is_none() {
        return None;
    }
    let (a, b) = wordcraft_engine::cmd::caret::unit_range(
        session,
        target,
        wordcraft_engine::cmd::caret::Unit::Paragraph,
    );
    Some(if target < &start.0 {
        (start.1.clone(), a)
    } else {
        (start.0.clone(), b.max(start.1.clone()))
    })
}

pub fn move_caret(session: &mut Session, action: &str, extend: bool) -> Result<(), String> {
    let id = match action {
        "left" => "caret.left",
        "right" => "caret.right",
        "up" => "caret.up",
        "down" => "caret.down",
        "home" => "caret.home",
        "end" => "caret.end",
        "docStart" => "caret.docStart",
        "docEnd" => "caret.docEnd",
        "wordLeft" => "caret.wordLeft",
        "wordRight" => "caret.wordRight",
        "paragraphUp" => "caret.paraUp",
        "paragraphDown" => "caret.paraDown",
        _ => {
            return Err(wordcraft_gnome::i18n::interpolate(
                wordcraft_gnome::t!("Unknown Navigation Action: {action}"),
                &[("action", format!("{}", action))],
            ));
        }
    };
    session
        .run(id, &json!({"extend": extend}))
        .map_err(|e| e.to_string())?;
    Ok(())
}

/// Move the caret one view up or down, `step` points of page, keeping its column. The engine's
/// own command jumps a whole page, however little of it the window shows.
pub fn move_view(session: &mut Session, down: bool, step: f32, extend: bool) -> Result<(), String> {
    let from = session.sel.focus.clone();
    let layout = session.layout();
    let caret = layout
        .caret_on(&from, session.page_hint)
        .filter(|_| from.story == StoryRef::Body && step.is_finite() && step > 0.0);
    let Some(caret) = caret else {
        let id = if down {
            "caret.pageDown"
        } else {
            "caret.pageUp"
        };
        session
            .run(id, &json!({"extend": extend}))
            .map_err(|e| e.to_string())?;
        return Ok(());
    };
    let mut page = caret.page;
    let mut y = caret.top + if down { step } else { -step };
    let edge = if down { "docEnd" } else { "docStart" };
    loop {
        let height = layout.pages.get(page).map_or(0.0, |p| p.h);
        if y >= height {
            if page + 1 >= layout.pages.len() {
                return move_caret(session, edge, extend);
            }
            y -= height;
            page += 1;
        } else if y < 0.0 {
            if page == 0 {
                return move_caret(session, edge, extend);
            }
            page -= 1;
            y += layout.pages.get(page).map_or(0.0, |p| p.h);
        } else {
            break;
        }
    }
    let target = layout.hit(page, caret.x, y + 1.0, from.story);
    match target {
        Some(pos) if (down && pos > from) || (!down && pos < from) => {
            set_caret(session, &pos, extend)
        }
        // Only a margin or the text's edge was left on that side.
        _ if down && page + 1 >= layout.pages.len() => move_caret(session, edge, extend),
        _ if !down && page == 0 => move_caret(session, edge, extend),
        _ => move_caret(session, if down { "down" } else { "up" }, extend),
    }
}

pub fn select_all(session: &mut Session) -> Result<(), String> {
    session
        .run("select.all", &json!({"whole": true}))
        .map_err(|e| e.to_string())?;
    Ok(())
}

/// In addition to plain text, WordCraft also provides HTML and MathML.
pub fn copy_text(session: &mut Session) -> Result<String, String> {
    let copied = match session.run("edit.copy", &json!({})) {
        Ok(copied) => copied,
        // The command is unavailable without a selection, which has no text.
        Err(wordcraft_engine::CmdError::Disabled(_)) => return Ok(String::new()),
        Err(error) => return Err(error.to_string()),
    };
    Ok(copied
        .get("text")
        .and_then(|v| v.as_str())
        .unwrap_or_default()
        .to_owned())
}

pub fn geometry(session: &mut Session) -> SelectionGeometry {
    let lay = session.layout();
    let selection = session.sel.clone();
    let mut out = SelectionGeometry::default();
    use wordcraft_doc::para::InlineObject;
    if let Some((pos, InlineObject::Image { .. } | InlineObject::Shape { .. })) =
        wordcraft_engine::cmd::objects::object_selection(session)
    {
        if let Some(hit) = lay.object(&pos, session.page_hint) {
            let r = hit.bounds();
            out.highlights.push(Rect {
                page: hit.page,
                x: r.x as f64,
                y: r.y as f64,
                width: r.w as f64,
                height: r.h as f64,
            });
            return out;
        }
    }
    if let Some(range) = session.cell_range() {
        let cells = session
            .doc
            .table(range.story, &range.table)
            .map(|t| range.cells(t))
            .unwrap_or_default();
        for (page, p) in lay.pages.iter().enumerate() {
            for item in p.items.iter().chain(&p.header).chain(&p.footer) {
                if let wordcraft_engine::layout::Placed::Cell {
                    rect,
                    table,
                    row,
                    cell,
                    story,
                    covered,
                    ..
                } = item
                {
                    if !covered
                        && *story == range.story
                        && *table == range.table
                        && cells.contains(&(*row, *cell))
                    {
                        out.highlights.push(Rect {
                            page,
                            x: rect.x as f64,
                            y: rect.y as f64,
                            width: rect.w as f64,
                            height: rect.h as f64,
                        });
                    }
                }
            }
        }
        return out;
    }
    if !selection.is_collapsed() {
        for (page, rect) in lay.selection_rects(
            &session.doc,
            &selection.anchor,
            &selection.focus,
            session.page_hint,
        ) {
            out.highlights.push(Rect {
                page,
                x: rect.x as f64,
                y: rect.y as f64,
                width: rect.w as f64,
                height: rect.h as f64,
            });
        }
    } else if let Some(c) = lay.caret_on(&selection.focus, session.page_hint) {
        out.caret = Some(Rect {
            page: c.page,
            x: c.x as f64,
            y: c.top as f64,
            width: c.width.max(1.15) as f64,
            height: c.height.max(1.0) as f64,
        });
    }
    out
}
