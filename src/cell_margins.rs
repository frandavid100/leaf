//! Interior margins of the selected cells or, as a default, of the whole table.
//! WordCraft's own command sets the table's margins; a cell's own ones, which win over
//! them side by side, have no command there and are edited here in the public model.
use crate::{cell_borders::target, tables};
use serde_json::{Value, json};
use wordcraft_doc::props::CellProps;
use wordcraft_engine::{CmdError, CmdResult, Session};

/// Order of the model: top, left, bottom, right.
pub const SIDES: [&str; 4] = ["top", "left", "bottom", "right"];
/// Largest margin WordCraft accepts, in points.
pub const MAX: f64 = 144.;

/// Set one side, in points, and leave the others alone. `whole` changes the table's
/// margins, which cells with their own keep ignoring; otherwise the selected cells'.
pub fn set(s: &mut Session, whole: bool, side: &str, value: f64) -> Result<(), String> {
    if whole {
        return s
            .run("table.cellMargins", &json!({side:value}))
            .map(|_| ())
            .map_err(|e| e.to_string());
    }
    run(s, &json!({"side":side,"value":value}))
}

/// Take the table's margins again: the selected cells, or every cell of the table.
pub fn inherit(s: &mut Session, whole: bool) -> Result<(), String> {
    run(s, &json!({"whole":whole}))
}

fn run(s: &mut Session, args: &Value) -> Result<(), String> {
    tables::run_own(s, "table.leafCellMargins", "Cell Margins", edit, args)
}

fn own(cell: &CellProps) -> [Option<f32>; 4] {
    cell.margins
        .map(|sides| sides.map(Some))
        .or(cell.partial_margins)
        .unwrap_or_default()
}

fn edit(s: &mut Session, args: &Value) -> CmdResult {
    let change = match args["side"].as_str() {
        None => None,
        Some(side) => {
            let side = SIDES.iter().position(|name| *name == side);
            let value = args["value"].as_f64().filter(|v| (0. ..=MAX).contains(v));
            let (Some(side), Some(value)) = (side, value) else {
                return Err(CmdError::Params("Invalid cell margin".into()));
            };
            Some((side, value as f32))
        }
    };
    tables::check_formatting(s)?;
    let target = target(s, args["whole"] == true)
        .ok_or_else(|| CmdError::Disabled("not in a table".into()))?;
    let t = s.doc.table_mut(target.story, &target.path)?;
    for (r, c) in target.cells {
        let cell = &mut t.rows[r].cells[c].props;
        let mut sides = change.map_or_else(Default::default, |_| own(cell));
        if let Some((side, value)) = change {
            sides[side] = Some(value);
        }
        // Files state either every side or just some; reading one back gives the same.
        let all = sides.iter().all(Option::is_some);
        cell.margins = all.then(|| sides.map(Option::unwrap_or_default));
        cell.partial_margins = (!all && sides.iter().any(Option::is_some)).then_some(sides);
    }
    tables::touch(s, target.story, &target.path)?;
    Ok(json!({}))
}

/// Margins of the target in points, null where its cells differ, and how many of its
/// cells have their own. The whole table reports its defaults, not its cells'.
pub fn state(s: &Session, whole: bool) -> Option<Value> {
    let defaults = tables::default_margins(s)?;
    let target = target(s, whole)?;
    let t = s.doc.table(target.story, &target.path)?;
    let cells: Vec<_> = target
        .cells
        .iter()
        .map(|&(r, c)| &t.rows[r].cells[c].props)
        .collect();
    let mut out = json!({
        "own": cells.iter().filter(|cell| own(cell).iter().any(Option::is_some)).count(),
    });
    for (i, side) in SIDES.into_iter().enumerate() {
        let mut values = cells.iter().map(|cell| cell.resolved_margins(defaults)[i]);
        out[side] = if whole {
            json!(defaults[i])
        } else {
            let first = values.next()?;
            json!(values.all(|v| (v - first).abs() < 0.001).then_some(first))
        };
    }
    Some(out)
}
