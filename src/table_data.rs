//! Sort rows, calculate cells, and turn text into a table and back.
use serde_json::json;
use wordcraft_doc::{InlineObject, Path, Table};
use wordcraft_engine::Session;

fn current(s: &Session) -> Option<(Path, usize, usize, &Table)> {
    let focus = &s.sel.focus;
    let (path, row, column) = focus.path.cell()?;
    Some((path.clone(), row, column, s.doc.table(focus.story, &path)?))
}

fn text(table: &Table, row: usize, column: usize) -> String {
    let Some(cell) = table.rows.get(row).and_then(|row| row.cells.get(column)) else {
        return String::new();
    };
    let paragraphs = cell.blocks.iter().filter_map(|block| block.as_para());
    let text: Vec<_> = paragraphs.map(|p| p.plain_text()).collect();
    text.join(" ").trim().to_owned()
}

fn is_number(text: &str) -> bool {
    text.contains(|c: char| c.is_ascii_digit())
        && text
            .chars()
            .all(|c| c.is_ascii_digit() || " .,-+%€$£()\u{a0}\u{202f}−".contains(c))
}

/// What the sort dialog starts from: the text of the first row for each column,
/// the caret's column, and whether the first row looks like a header.
pub struct SortTarget {
    pub columns: Vec<String>,
    pub column: usize,
    pub header: bool,
}

pub fn sort_target(s: &Session) -> Option<SortTarget> {
    let (_, _, column, table) = current(s)?;
    let first = table.rows.first()?;
    let count = table.rows.iter().map(|row| row.cells.len()).max()?;
    let columns: Vec<_> = (0..count).map(|c| text(table, 0, c)).collect();
    // A label over numbers, or a first row marked as a header.
    let over_numbers = (0..count).any(|c| {
        !columns[c].is_empty()
            && !is_number(&columns[c])
            && table.rows.len() > 1
            && is_number(&text(table, 1, c))
    });
    Some(SortTarget {
        header: first.props.header || over_numbers,
        columns,
        column,
    })
}

pub fn sort(s: &mut Session, column: usize, descending: bool, header: bool) -> Result<(), String> {
    let merged = current(s).is_some_and(|(_, _, _, table)| {
        let mut cells = table.rows.iter().flat_map(|row| &row.cells);
        cells.any(|cell| cell.props.vmerge != wordcraft_doc::props::VMerge::None)
    });
    if merged {
        return Err(crate::t!("Split the vertically merged cells before sorting.").into());
    }
    let options = json!({"column": column, "descending": descending, "header": header});
    s.run("table.sort", &options)
        .map(|_| ())
        .map_err(|e| e.to_string())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Calculation {
    Sum,
    Average,
    Count,
    Maximum,
    Minimum,
}

/// Write a calculation in the caret's cell. It covers the numbers above it, or those to
/// its left when there are none above, and replaces an earlier calculation in the cell.
pub fn calculate(s: &mut Session, calculation: Calculation) -> Result<(), String> {
    let (path, row, column, table) = current(s).ok_or(crate::t!("Place the cursor in a table."))?;
    let cell = &table.rows[row].cells[column];
    let earlier = match cell.blocks.as_slice() {
        [block] => block.as_para().is_some_and(|p| {
            matches!(p.objects.as_slice(), [InlineObject::Field { instr, .. }]
                if instr.trim_start().starts_with('='))
                && p.text.trim().chars().count() == 1
        }),
        _ => false,
    };
    let formula = match calculation {
        Calculation::Sum => "=SUM",
        Calculation::Average => "=AVERAGE",
        Calculation::Count => "=COUNT",
        Calculation::Maximum => "=MAX",
        Calculation::Minimum => "=MIN",
    };
    let story = s.sel.focus.story;
    crate::operations::atomic(s, crate::t!("Calculate"), |s| {
        if earlier {
            let mut inside = path.0.clone();
            inside.extend([row as u32, column as u32, 0]);
            let start = wordcraft_doc::Pos {
                story,
                path: Path(inside),
                off: 0,
            };
            let mut end = start.clone();
            end.off = s.doc.para(story, &start.path).map_or(0, |p| p.len());
            crate::selection::select_range(s, &start, &end)?;
            s.run("text.delete", &json!({}))
                .map_err(|e| e.to_string())?;
        }
        s.run("table.formula", &json!({"formula": formula}))
            .map(|_| ())
            .map_err(|_| {
                crate::t!("There are no numbers above this cell or to its left.").to_owned()
            })
    })
}

/// Turn the selected rows, or the whole table, into paragraphs with tabs between cells.
pub fn to_text(s: &mut Session) -> Result<(), String> {
    s.run("table.toText", &json!({"separator": "tab"}))
        .map(|_| ())
        .map_err(|e| e.to_string())
}

/// Turn the selected paragraphs into a table. The columns come from the first of these
/// that the text uses: tabs, semicolons or commas. Otherwise there is one column.
pub fn from_text(s: &mut Session) -> Result<(), String> {
    if s.sel.is_collapsed() {
        return Err(crate::t!("Select the text to turn into a table first.").into());
    }
    let (from, to) = s.sel.ordered();
    let lines: Vec<_> = s
        .doc
        .paths_between(&from, &to)
        .iter()
        .filter_map(|path| s.doc.para(from.story, path))
        .map(|p| p.text.clone())
        .filter(|line| !line.trim().is_empty())
        .collect();
    // Prose has commas too, so every line must have the same number of them.
    let regular = |c: char| {
        let mut counts = lines.iter().map(|line| line.matches(c).count());
        let first = counts.next().unwrap_or(0);
        first > 0 && lines.len() > 1 && counts.all(|n| n == first)
    };
    let options = if lines.iter().any(|line| line.contains('\t')) {
        json!({"separator": "tab"})
    } else if regular(';') {
        json!({"separator": "other", "char": ";"})
    } else if regular(',') {
        json!({"separator": "comma"})
    } else {
        json!({"separator": "paragraph", "columns": 1})
    };
    s.run("table.fromText", &options)
        .map(|_| ())
        .map_err(|e| e.to_string())
}
