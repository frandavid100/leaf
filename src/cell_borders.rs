//! Table cell borders on the selected cells or on every cell of the table.
//! Placement uses WordCraft's own cell-block command; Leaf only adds an explicit
//! result (never a toggle) and line edits that leave the other sides alone.
use crate::tables;
use serde_json::{Value, json};
use wordcraft_doc::{
    Path, StoryRef, Table,
    props::{Border, BorderStyle, Borders, Rgb, VMerge},
};
use wordcraft_engine::{CmdError, CmdResult, Selection, Session, layout::CellBorders};

const COMMAND: &str = "table.leafCellBorders";
/// Border order used throughout: top, left, bottom, right.
const SIDES: [&str; 4] = ["top", "left", "bottom", "right"];
const PLACEMENTS: [&str; 10] = [
    "top", "left", "bottom", "right", "outside", "inside", "insideH", "insideV", "all", "none",
];

/// Place borders on the target, or change one property of the lines it already has.
/// `whole` targets the table; otherwise the selected cells, or the caret's cell.
pub fn change(
    s: &mut Session,
    whole: bool,
    placement: Option<&str>,
    property: Option<(&str, Value)>,
    line: &Value,
) -> Result<(), String> {
    let property = property.map(|(key, value)| json!({"key":key,"value":value}));
    let args = json!({"whole":whole,"placement":placement,"property":property,"line":line});
    tables::run_own(s, COMMAND, "Cell Borders", edit, &args)
}

/// Repeat a remembered border choice on the selected cells as one Undo step.
/// `chosen` holds the last placement (`kind`) and line properties; without them,
/// `paragraph` borders are placed side by side.
pub fn repeat(s: &mut Session, chosen: &Value, paragraph: &Value) -> Result<(), String> {
    let mark = s.undo_mark();
    let snapshot = s.edit_snapshot();
    let result = (|| {
        if let Some(kind) = chosen["kind"].as_str() {
            return change(s, false, Some(kind), None, chosen);
        }
        if chosen.is_object() {
            for key in ["style", "width", "color"] {
                if !chosen[key].is_null() {
                    let property = Some((key, chosen[key].clone()));
                    change(s, false, None, property, &Value::Null)?;
                }
            }
            return Ok(());
        }
        let borders: Borders =
            serde_json::from_value(paragraph.clone()).map_err(|e| e.to_string())?;
        if !borders.any_visible() {
            return change(s, false, Some("none"), None, &Value::Null);
        }
        for (i, kind) in SIDES.iter().enumerate() {
            if let Some(b) = side(&borders, i).filter(Border::is_visible) {
                let line = json!({"style":b.style.ooxml(),"width":b.width,"color":b.color.map(|c| c.hex())});
                change(s, false, Some(kind), None, &line)?;
            }
        }
        Ok(())
    })();
    match result {
        Ok(()) => s.merge_undo_since(mark),
        Err(_) => s.restore(snapshot),
    }
    result
}

fn edit(s: &mut Session, args: &Value) -> CmdResult {
    let whole = args["whole"] == true;
    if let Some(kind) = args["placement"].as_str() {
        if !PLACEMENTS.contains(&kind) {
            return Err(CmdError::Params("Unknown border placement".into()));
        }
        // This command already has its undo step; the engine's own go into it.
        let mark = s.undo_mark().saturating_sub(1);
        if matches!(kind, "insideH" | "insideV") {
            place_inside(s, whole, kind, &args["line"])?;
            return Ok(json!({}));
        }
        place(s, whole, kind, &args["line"])?;
        s.merge_undo_since(mark);
    }
    if args["property"].is_object() {
        restyle(s, whole, &args["property"])?;
    }
    Ok(json!({}))
}

fn place(s: &mut Session, whole: bool, kind: &str, line: &Value) -> Result<(), CmdError> {
    let (selection, ends) = (s.sel.clone(), s.sel_ends().clone());
    let had_cells = s.cell_range().is_some();
    if whole {
        s.run("table.selectTable", &json!({}))?;
    } else if !had_cells {
        s.run("table.selectCell", &json!({}))?;
    }
    if s.cell_range().is_none() {
        return Err(CmdError::Failed("The cells could not be selected".into()));
    }
    let mut params = json!({"kind":kind});
    for key in ["style", "width", "color"] {
        if !line[key].is_null() {
            params[key] = line[key].clone();
        }
    }
    s.run("para.borders", &params)?;
    // One side is a toggle in the engine: a line already there was just removed.
    if SIDES.contains(&kind) && state(s, false).is_some_and(|v| v["edges"][kind] == false) {
        s.run("para.borders", &params)?;
    }
    if whole || !had_cells {
        restore(s, had_cells, selection, &ends);
    }
    Ok(())
}

/// Put back the selection the user made, including a block of cells.
fn restore(s: &mut Session, had_cells: bool, selection: Selection, ends: &Selection) {
    if had_cells
        && crate::selection::select_range(s, &ends.anchor, &ends.focus).is_ok()
        && s.cell_range().is_some()
    {
        return;
    }
    s.sel = selection;
}

fn restyle(s: &mut Session, whole: bool, property: &Value) -> Result<(), CmdError> {
    let value = &property["value"];
    let invalid = || CmdError::Params("Invalid border property".into());
    let apply: Box<dyn Fn(&mut Border)> = match property["key"].as_str() {
        Some("width") => {
            let width = value
                .as_f64()
                .filter(|v| (0.25..=6.).contains(v))
                .ok_or_else(invalid)? as f32;
            Box::new(move |b| b.width = width)
        }
        Some("style") => {
            let style = BorderStyle::from_ooxml(value.as_str().ok_or_else(invalid)?);
            if style == BorderStyle::None {
                return Err(invalid());
            }
            Box::new(move |b| b.style = style)
        }
        Some("color") => {
            let color = value.as_str().and_then(Rgb::parse).ok_or_else(invalid)?;
            Box::new(move |b| b.color = Some(color))
        }
        _ => return Err(invalid()),
    };
    tables::check_formatting(s)?;
    let target = target(s, whole).ok_or_else(|| CmdError::Disabled("not in a table".into()))?;
    let mut writes = Vec::new();
    {
        let t = s
            .doc
            .table(target.story, &target.path)
            .ok_or_else(|| CmdError::Failed("no table".into()))?;
        let drawn = CellBorders::new(&s.doc, t);
        for &(r, c) in &target.cells {
            for i in 0..4 {
                // The facing side of the next cell draws the same line.
                for (r, c, i) in std::iter::once((r, c, i)).chain(facing(t, r, c, i)) {
                    if let Some(mut line) = side(&drawn.of(r, c), i).filter(Border::is_visible) {
                        apply(&mut line);
                        writes.push((r, c, i, line));
                    }
                }
            }
        }
    }
    write(s, &target, writes)
}

/// Lines between the target's rows (`insideH`) or columns (`insideV`) only: the
/// engine places both at once.
fn place_inside(s: &mut Session, whole: bool, kind: &str, line: &Value) -> Result<(), CmdError> {
    tables::check_formatting(s)?;
    let line = Border {
        style: BorderStyle::from_ooxml(line["style"].as_str().unwrap_or("single")),
        width: line["width"].as_f64().unwrap_or(0.5).clamp(0.25, 6.) as f32,
        color: line["color"].as_str().and_then(Rgb::parse),
        ..Default::default()
    };
    let target = target(s, whole).ok_or_else(|| CmdError::Disabled("not in a table".into()))?;
    let mut writes = Vec::new();
    {
        let t = s
            .doc
            .table(target.story, &target.path)
            .ok_or_else(|| CmdError::Failed("no table".into()))?;
        let sides = if kind == "insideH" { [0, 2] } else { [1, 3] };
        for &(r, c) in &target.cells {
            for i in sides {
                if joined(t, r, c, i) {
                    continue;
                }
                for (r2, c2, opposite) in facing(t, r, c, i) {
                    if target.cells.contains(&(r2, c2)) {
                        writes.extend([(r, c, i, line), (r2, c2, opposite, line)]);
                    }
                }
            }
        }
    }
    write(s, &target, writes)
}

/// Give cells their own lines: row, cell, side and line of each.
fn write(
    s: &mut Session,
    target: &Target,
    writes: Vec<(usize, usize, usize, Border)>,
) -> Result<(), CmdError> {
    if writes.is_empty() {
        return Ok(());
    }
    let t = s.doc.table_mut(target.story, &target.path)?;
    for (r, c, i, line) in writes {
        let own = t.rows[r].cells[c].props.borders.get_or_insert_default();
        match i {
            0 => own.top = Some(line),
            1 => own.left = Some(line),
            2 => own.bottom = Some(line),
            _ => own.right = Some(line),
        }
    }
    tables::touch(s, target.story, &target.path)
}

pub(crate) struct Target {
    pub(crate) story: StoryRef,
    pub(crate) path: Path,
    /// Row and cell index, with every row of a vertically merged cell.
    pub(crate) cells: Vec<(usize, usize)>,
}

pub(crate) fn target(s: &Session, whole: bool) -> Option<Target> {
    let story = s.sel.focus.story;
    let (path, row, col) = s.sel.focus.path.cell()?;
    let t = s.doc.table(story, &path)?;
    let mut cells: Vec<(usize, usize)> = if whole {
        t.rows
            .iter()
            .enumerate()
            .flat_map(|(r, row)| (0..row.cells.len()).map(move |c| (r, c)))
            .collect()
    } else if let Some(range) = s.cell_range().filter(|range| range.table == path) {
        range.cells(t)
    } else {
        vec![(row, col)]
    };
    let mut i = 0;
    while let Some(&(r, c)) = cells.get(i) {
        i += 1;
        for next in [merged(t, r, c, false), merged(t, r, c, true)]
            .into_iter()
            .flatten()
        {
            if !cells.contains(&next) {
                cells.push(next);
            }
        }
    }
    Some(Target { story, path, cells })
}

/// The next row's part (`down`) or the previous row's part of a vertically merged cell.
fn merged(t: &Table, r: usize, c: usize, down: bool) -> Option<(usize, usize)> {
    let continues = |r: usize, c: usize| t.rows[r].cells[c].props.vmerge == VMerge::Continue;
    let column = t.grid_col(r, c);
    let row = if down { r + 1 } else { r.checked_sub(1)? };
    if row >= t.rows.len() {
        return None;
    }
    let cell = t
        .cell_at_grid(row, column)
        .filter(|&cell| t.grid_col(row, cell) == column)?;
    (if down {
        continues(row, cell)
    } else {
        continues(r, c)
    })
    .then_some((row, cell))
}

/// Whether side `i` lies within a vertically merged cell, where nothing is drawn.
fn joined(t: &Table, r: usize, c: usize, i: usize) -> bool {
    matches!(i, 0 | 2) && merged(t, r, c, i == 2).is_some()
}

/// Cells sharing side `i` of a cell, each with the index of its facing side.
fn facing(t: &Table, r: usize, c: usize, i: usize) -> Vec<(usize, usize, usize)> {
    let opposite = (i + 2) % 4;
    match i {
        1 => c
            .checked_sub(1)
            .map(|c| (r, c, opposite))
            .into_iter()
            .collect(),
        3 => (c + 1 < t.rows[r].cells.len())
            .then_some((r, c + 1, opposite))
            .into_iter()
            .collect(),
        _ => {
            let row = if i == 0 {
                r.checked_sub(1)
            } else {
                Some(r + 1)
            };
            let Some(row) = row.filter(|row| *row < t.rows.len()) else {
                return Vec::new();
            };
            let span = |r: usize, c: usize| {
                let first = t.grid_col(r, c);
                (first, first + t.rows[r].cells[c].span())
            };
            let (start, end) = span(r, c);
            (0..t.rows[row].cells.len())
                .filter(|&c| {
                    let (a, b) = span(row, c);
                    a < end && b > start
                })
                .map(|c| (row, c, opposite))
                .collect()
        }
    }
}

fn side(b: &Borders, i: usize) -> Option<Border> {
    [b.top, b.left, b.bottom, b.right][i]
}

/// What the target shows, without changing it. Each of `edges` is true, false or null
/// (mixed); inside edges are absent when the target has none. `style`, `width` and
/// `color` are null unless every visible line agrees; `any` says whether there are lines.
pub fn state(s: &Session, whole: bool) -> Option<Value> {
    let target = target(s, whole)?;
    let t = s.doc.table(target.story, &target.path)?;
    let drawn = CellBorders::new(&s.doc, t);
    let line = |r, c, i| side(&drawn.of(r, c), i).filter(Border::is_visible);
    let chosen: std::collections::HashSet<_> = target.cells.iter().copied().collect();
    let mut edges = serde_json::Map::new();
    let mut lines: Vec<Border> = Vec::new();
    for &(r, c) in &target.cells {
        for i in 0..4 {
            if joined(t, r, c, i) {
                continue;
            }
            let across = facing(t, r, c, i);
            let inside = across.iter().any(|&(r, c, _)| chosen.contains(&(r, c)));
            let name = match (inside, i) {
                (false, _) => SIDES[i],
                (true, 0 | 2) => "insideH",
                (true, _) => "insideV",
            };
            let shown = line(r, c, i).or_else(|| {
                let facing: Option<Vec<_>> =
                    across.iter().map(|&(r, c, i)| line(r, c, i)).collect();
                facing.and_then(|lines| lines.first().copied())
            });
            lines.extend(shown);
            let shown = json!(shown.is_some());
            edges
                .entry(name)
                .and_modify(|old| {
                    if *old != shown {
                        *old = Value::Null;
                    }
                })
                .or_insert(shown);
        }
    }
    let common = |f: fn(&Border) -> Value| {
        let first = lines.first().map(f)?;
        lines.iter().all(|b| f(b) == first).then_some(first)
    };
    Some(json!({
        "edges": edges,
        "any": !lines.is_empty(),
        "cells": target.cells.len(),
        "style": common(|b| json!(b.style.ooxml())),
        "width": common(|b| json!(b.width)),
        "color": common(|b| match b.color {
            Some(c) => json!(c.hex()),
            None => json!("auto"),
        }),
    }))
}
