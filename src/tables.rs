//! Table integration through WordCraft's public commands and selection model.
use serde_json::{Value, json};
use std::sync::Arc;
use wordcraft_doc::{Path, Pos, StoryRef, props::VMerge};
use wordcraft_engine::{CmdError, CmdResult, CommandSpec, Registry, Session};

pub fn in_table(session: &Session) -> bool {
    session.sel.focus.path.cell().is_some()
}

/// Why the table at the caret can't take in the one after it, or `None` when it can.
/// The engine decides; its reasons are grouped into what the user can act on.
pub fn join_unavailable(session: &Session) -> Option<&'static str> {
    let reason = wordcraft_engine::cmd::table::join_next_unavailable(session)?;
    let has = |words: &[&str]| words.iter().any(|w| reason.contains(w));
    Some(if has(&["protected"]) {
        wordcraft_gnome::t!("The document is protected.")
    } else if has(&["tracked"]) {
        wordcraft_gnome::t!("Accept or reject the tracked changes first.")
    } else if has(&["cursor", "caret", "selection must", "equation"]) {
        wordcraft_gnome::t!("Place the cursor in the first table, without selecting cells.")
    } else if has(&["following table", "consecutive table", "separator"]) {
        wordcraft_gnome::t!("There is no table right after this one.")
    } else if has(&["different column grids"]) {
        wordcraft_gnome::t!("The columns of the two tables are different.")
    } else if has(&["different table settings"]) {
        wordcraft_gnome::t!("The two tables have different styles or properties.")
    } else if has(&["repeated header"]) {
        wordcraft_gnome::t!("The next table has header rows that repeat on each page.")
    } else if has(&["caption"]) {
        wordcraft_gnome::t!("Tables with captions can’t be joined.")
    } else {
        wordcraft_gnome::t!("Joining these tables would change their contents or layout.")
    })
}

/// Add the rows of the next table to the one at the caret, as a single undo step.
pub fn join_next(session: &mut Session) -> Result<(), String> {
    if let Some(reason) = join_unavailable(session) {
        return Err(reason.into());
    }
    session
        .run("table.joinNext", &json!({}))
        .map(|_| ())
        .map_err(|e| e.to_string())
}

/// Return whether navigation changed content (Tab in the last cell adds a row).
/// In this engine revision text.tab is a mutating command even when it only
/// moves the selection. Pure caret commands avoid dirtying the document and
/// adding navigation-only undo steps; structural changes still use text.tab.
pub fn navigate(session: &mut Session, backwards: bool, literal: bool) -> Result<bool, String> {
    if !literal && let Some((tp, r, c)) = session.sel.focus.path.cell() {
        let t = session
            .doc
            .table(session.sel.focus.story, &tp)
            .ok_or(wordcraft_gnome::t!("There is no table at this position"))?;
        let row = t
            .rows
            .get(r)
            .ok_or(wordcraft_gnome::t!("The row does not exist"))?;
        let target = if backwards {
            if c > 0 {
                Some((r, c - 1))
            } else if r > 0 {
                Some((r - 1, t.rows[r - 1].cells.len().saturating_sub(1)))
            } else {
                return Ok(false);
            }
        } else if c + 1 < row.cells.len() {
            Some((r, c + 1))
        } else if r + 1 < t.rows.len() {
            Some((r + 1, 0))
        } else {
            None
        };
        if let Some((nr, nc)) = target {
            let mut prefix = tp.0.clone();
            prefix.extend([nr as u32, nc as u32]);
            let paths: Vec<_> = session
                .doc
                .para_paths(session.sel.focus.story)
                .into_iter()
                .filter(|p| p.0.starts_with(&prefix))
                .collect();
            let first = paths
                .first()
                .ok_or(wordcraft_gnome::t!("The cell does not contain a paragraph"))?;
            let last = if backwards {
                first
            } else {
                paths.last().unwrap()
            };
            let anchor = Pos {
                story: session.sel.focus.story,
                path: first.clone(),
                off: 0,
            };
            let focus = Pos {
                story: anchor.story,
                path: last.clone(),
                off: if backwards {
                    0
                } else {
                    session.doc.para(anchor.story, last).map_or(0, |p| p.len())
                },
            };
            session
                .run("caret.set", &json!({"pos":anchor,"extend":false}))
                .map_err(|e| e.to_string())?;
            session
                .run("select.range", &json!({"anchor":anchor,"focus":focus}))
                .map_err(|e| e.to_string())?;
            return Ok(false);
        }
    }
    let rev = session.rev();
    let command = if literal {
        "text.insertTab"
    } else if backwards {
        "text.backTab"
    } else {
        "text.tab"
    };
    session
        .run(command, &json!({}))
        .map_err(|e| e.to_string())?;
    Ok(session.rev() != rev)
}

pub fn selected_cells(session: &Session) -> usize {
    if !in_table(session) {
        return 0;
    }
    wordcraft_engine::cmd::table::selected_cells(session).len()
}

/// Interior margins the table gives its cells: top, left, bottom, right, in points.
pub fn default_margins(session: &Session) -> Option<[f32; 4]> {
    let (path, _, _) = session.sel.focus.path.cell()?;
    let table = session.doc.table(session.sel.focus.story, &path)?;
    let style = table
        .props
        .style
        .as_deref()
        .and_then(|id| session.doc.styles.table_style(id));
    Some(
        table
            .props
            .cell_margins
            .or(style.and_then(|style| style.parts.cell_margins))
            .unwrap_or([0.0, 5.4, 0.0, 5.4]),
    )
}

/// Run one of Leaf's own table edits as a single engine command and Undo step.
/// The `table.` family is the one the engine runs once for a whole block of cells.
pub(crate) fn run_own(
    s: &mut Session,
    id: &'static str,
    title: &'static str,
    edit: fn(&mut Session, &Value) -> CmdResult,
    args: &Value,
) -> Result<(), String> {
    if s.registry.get(id).is_none() {
        let mut specs = s.registry.all().to_vec();
        specs.push(
            CommandSpec::new(id, title, "Table", edit)
                .when(|s| (!in_table(s)).then_some("Place the caret in a table")),
        );
        s.registry = Arc::new(Registry::new(specs));
    }
    s.run(id, args).map(|_| ()).map_err(|e| e.to_string())
}

/// The engine only knows its own command names when a document allows styles only.
pub(crate) fn check_formatting(s: &Session) -> Result<(), CmdError> {
    if s.doc.settings.protect_formatting && wordcraft_engine::cmd::protect::enforced(&s.doc) {
        return Err(CmdError::Disabled(
            "formatting is limited to the document's styles".into(),
        ));
    }
    Ok(())
}

/// Have the paragraphs of a table laid out again after its properties change.
pub(crate) fn touch(s: &mut Session, story: StoryRef, table: &Path) -> Result<(), CmdError> {
    let inside: Vec<_> = s
        .doc
        .para_paths(story)
        .into_iter()
        .filter(|p| p.0.len() > table.0.len() && p.0.starts_with(&table.0))
        .collect();
    for path in inside {
        s.doc.para_mut(story, &path)?.touch();
    }
    Ok(())
}

/// Whether the selected cells form one rectangle that Merge Cells can join: every row
/// covers the same columns and no vertically merged cell is cut.
pub fn can_merge(session: &Session) -> bool {
    let focus = &session.sel.focus;
    let Some(table) = focus
        .path
        .cell()
        .and_then(|(path, _, _)| session.doc.table(focus.story, &path))
    else {
        return false;
    };
    let mut rows = std::collections::BTreeMap::<usize, (usize, usize)>::new();
    let mut separate = 0;
    for (r, c) in wordcraft_engine::cmd::table::selected_cells(session) {
        let Some(cell) = table.rows.get(r).and_then(|row| row.cells.get(c)) else {
            return false;
        };
        let start = table.grid_col(r, c);
        let end = start + cell.span();
        let covered = rows.entry(r).or_insert((start, end));
        *covered = (covered.0.min(start), covered.1.max(end));
        separate += usize::from(cell.props.vmerge != VMerge::Continue);
    }
    let (Some((&top, &columns)), Some((&bottom, _))) =
        (rows.first_key_value(), rows.last_key_value())
    else {
        return false;
    };
    let continues = |r: usize| {
        table.rows.get(r).is_some_and(|row| {
            row.cells.iter().enumerate().any(|(c, cell)| {
                let start = table.grid_col(r, c);
                cell.props.vmerge == VMerge::Continue
                    && start < columns.1
                    && start + cell.span() > columns.0
            })
        })
    };
    separate > 1
        && rows.len() == bottom - top + 1
        && rows.values().all(|covered| *covered == columns)
        && !continues(top)
        && !continues(bottom + 1)
}

/// Whether Delete Cell applies: a single cell, not merged down the rows, that is not
/// the last one of its row. The engine would leave the others as they are, silently.
pub fn can_delete_cell(session: &Session) -> bool {
    let focus = &session.sel.focus;
    let Some((path, row, column)) = focus.path.cell() else {
        return false;
    };
    selected_cells(session) == 1
        && session
            .doc
            .table(focus.story, &path)
            .and_then(|table| table.rows.get(row))
            .is_some_and(|row| {
                row.cells.len() > 1
                    && row
                        .cells
                        .get(column)
                        .is_some_and(|cell| cell.props.vmerge == VMerge::None)
            })
}

/// Empty the selected cells, or the caret's cell, and keep the table as it is.
pub fn clear_contents(session: &mut Session) -> Result<(), String> {
    if session.cell_range().is_none() {
        session
            .run("table.selectCell", &json!({}))
            .map_err(|e| e.to_string())?;
    }
    if session.cell_range().is_none() {
        return Err(wordcraft_gnome::t!("Place the cursor in a table.").into());
    }
    session
        .run("text.delete", &json!({}))
        .map(|_| ())
        .map_err(|e| e.to_string())
}

/// The table's accessible description, apart from its visible caption.
pub fn description(session: &Session) -> Option<String> {
    let focus = &session.sel.focus;
    let (path, _, _) = focus.path.cell()?;
    let table = session.doc.table(focus.story, &path)?;
    Some(table.props.description.clone().unwrap_or_default())
}

/// Whether a table has a description, which only DOCX files keep.
pub fn has_descriptions(doc: &wordcraft_doc::Document) -> bool {
    fn any(blocks: &[Arc<wordcraft_doc::Block>]) -> bool {
        blocks.iter().filter_map(|b| b.as_table()).any(|table| {
            table.props.description.is_some()
                || table
                    .rows
                    .iter()
                    .flat_map(|row| &row.cells)
                    .any(|cell| any(&cell.blocks))
        })
    }
    any(&doc.body) || doc.parts.values().any(|part| any(&part.blocks))
}
