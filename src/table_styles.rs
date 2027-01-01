//! Table styles: a gallery of Word's own designs in the colors of the document, the styles
//! the document brings, and the rows and columns that stand out.
//!
//! A design keeps the name and the definition Word gives it, so Word shows it as one of its
//! own. It joins the document when a table first takes it; a definition that the document
//! already has wins, as in Word.
use crate::tables;
use serde_json::{Value, json};
use std::sync::Arc;
use wordcraft_doc::{
    Block, Cell, Document, THEME_COLORS, Table,
    props::{
        Border, BorderStyle, Borders, CharProps, LineSpacing, ParaProps, Rgb, TableLook, TextColor,
    },
    styles::{
        PartFormat, PartSet, Style, StyleKind, TablePart, TableStyleParts, TableStyleProps,
        part_borders,
    },
};
use wordcraft_engine::{CmdError, CmdResult, Session};

/// One of Word's designs. Those with a color exist in gray and in the six accents.
#[derive(Debug, PartialEq, Eq)]
pub struct Design {
    /// Word's name of it, without the accent.
    pub word: &'static str,
    title: fn() -> &'static str,
    pub colored: bool,
    priority: u32,
}

impl Design {
    pub fn title(&self) -> &'static str {
        (self.title)()
    }
    /// Word's name of this design in a color: 0 is gray, 1 to 6 are the accents.
    pub fn name(&self, color: usize) -> String {
        if self.colored && color > 0 {
            format!("{} Accent {color}", self.word)
        } else {
            self.word.to_string()
        }
    }
    fn id(&self, color: usize) -> String {
        let id = self.word.replace(' ', "");
        if self.colored && color > 0 {
            format!("{id}-Accent{color}")
        } else {
            id
        }
    }
}

/// The gallery, from the lightest to the strongest. The first one is a table with no lines.
pub static DESIGNS: [Design; 12] = [
    Design {
        word: "Normal Table",
        title: || wordcraft_gnome::t!("No Lines"),
        colored: false,
        priority: 99,
    },
    Design {
        word: "Table Grid",
        title: || wordcraft_gnome::t!("Plain Grid"),
        colored: false,
        priority: 39,
    },
    Design {
        word: "Grid Table 1 Light",
        title: || wordcraft_gnome::t!("Light Grid"),
        colored: true,
        priority: 46,
    },
    Design {
        word: "List Table 1 Light",
        title: || wordcraft_gnome::t!("Light Bands"),
        colored: true,
        priority: 46,
    },
    Design {
        word: "List Table 2",
        title: || wordcraft_gnome::t!("Lines Between Rows"),
        colored: true,
        priority: 47,
    },
    Design {
        word: "Grid Table 2",
        title: || wordcraft_gnome::t!("Open Grid"),
        colored: true,
        priority: 47,
    },
    Design {
        word: "Grid Table 4",
        title: || wordcraft_gnome::t!("Grid with Filled Header"),
        colored: true,
        priority: 49,
    },
    Design {
        word: "List Table 4",
        title: || wordcraft_gnome::t!("Rows with Filled Header"),
        colored: true,
        priority: 49,
    },
    Design {
        word: "List Table 3",
        title: || wordcraft_gnome::t!("Outline with Filled Header"),
        colored: true,
        priority: 48,
    },
    Design {
        word: "Grid Table 5 Dark",
        title: || wordcraft_gnome::t!("Filled Table"),
        colored: true,
        priority: 50,
    },
    Design {
        word: "Grid Table 6 Colorful",
        title: || wordcraft_gnome::t!("Grid with Colored Text"),
        colored: true,
        priority: 51,
    },
    Design {
        word: "List Table 6 Colorful",
        title: || wordcraft_gnome::t!("Rows with Colored Text"),
        colored: true,
        priority: 51,
    },
];

/// Gray and the six accents.
pub const COLORS: usize = 7;

/// The color of the document's theme behind a choice of the gallery.
pub fn color(doc: &Document, color: usize) -> Rgb {
    // dk1, lt1, dk2, lt2 and then the accents.
    let slot = if color == 0 { 0 } else { color.min(6) + 3 };
    let colors = &doc.settings.theme_colors;
    colors.get(slot).copied().unwrap_or(THEME_COLORS[slot])
}

/// What a table can take.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Choice {
    /// A design of the gallery and its color.
    Design(usize, usize),
    /// A table style of the document, by its id.
    Style(String),
}

fn bold(color: Option<Rgb>) -> CharProps {
    CharProps {
        bold: Some(true),
        bold_cs: Some(true),
        color: color.map(TextColor::Rgb),
        ..CharProps::default()
    }
}

/// Word's definition of a design in a color.
fn definition(doc: &Document, design: &Design, n: usize) -> Style {
    let base = color(doc, n);
    let tint = |amount: f64| base.with_lum(|l| l * amount + 1. - amount);
    let (strong, medium, soft) = (tint(0.6), tint(0.4), tint(0.2));
    let white = Rgb::WHITE;
    let line = |width: f32, color: Rgb| {
        Some(Border {
            style: BorderStyle::Single,
            width,
            color: Some(color),
            space: 0.,
        })
    };
    let double = |width: f32, color: Rgb| {
        line(width, color).map(|b| Border {
            style: BorderStyle::Double,
            ..b
        })
    };
    let none = Some(Border {
        style: BorderStyle::None,
        width: 0.,
        color: None,
        space: 0.,
    });
    let all = |b: Option<Border>| Borders::all(b.unwrap_or_default());
    let part = |chr: CharProps, fill: Option<Rgb>, borders: Borders| PartFormat {
        chr,
        fill,
        borders: (borders != Borders::default()).then_some(borders),
        ..PartFormat::default()
    };
    let open = Borders::default();
    let mut parts = Vec::new();
    let mut text = CharProps::default();
    let (mut table, mut fill) = (Borders::default(), None);
    // The first and last columns are bold in every design with parts.
    let mut columns = |header: PartFormat, total: PartFormat, bands: Option<Rgb>| {
        parts.push((TablePart::FirstRow, header));
        parts.push((TablePart::LastRow, total));
        for column in [TablePart::FirstCol, TablePart::LastCol] {
            parts.push((column, part(bold(None), None, open)));
        }
        if bands.is_some() {
            for band in [TablePart::Band1Vert, TablePart::Band1Horz] {
                parts.push((band, part(CharProps::default(), bands, open)));
            }
        }
    };
    let colored = base.with_lum(|l| l * 0.75);
    match design.word {
        "Table Grid" => {
            table = Borders::all(Border {
                style: BorderStyle::Single,
                width: 0.5,
                color: None,
                space: 0.,
            })
        }
        "Grid Table 1 Light" => {
            table = all(line(0.5, medium));
            let header = Borders {
                bottom: line(1.5, strong),
                ..open
            };
            let total = Borders {
                top: double(0.25, strong),
                ..open
            };
            columns(
                part(bold(None), None, header),
                part(bold(None), None, total),
                None,
            );
        }
        "Grid Table 2" => {
            let edge = line(0.25, strong);
            table = Borders {
                top: edge,
                bottom: edge,
                between: edge,
                inside_v: edge,
                ..open
            };
            let header = Borders {
                top: none,
                bottom: line(1.5, strong),
                between: none,
                inside_v: none,
                ..open
            };
            let total = Borders {
                top: double(0.25, strong),
                bottom: none,
                between: none,
                inside_v: none,
                ..open
            };
            columns(
                part(bold(None), Some(white), header),
                part(bold(None), Some(white), total),
                Some(soft),
            );
        }
        "Grid Table 4" => {
            table = all(line(0.5, strong));
            let edge = line(0.5, base);
            let header = Borders {
                top: edge,
                left: edge,
                bottom: edge,
                right: edge,
                between: none,
                inside_v: none,
            };
            let total = Borders {
                top: double(0.5, base),
                ..open
            };
            columns(
                part(bold(Some(white)), Some(base), header),
                part(bold(None), None, total),
                Some(soft),
            );
        }
        "Grid Table 5 Dark" => {
            let edge = line(0.5, white);
            table = all(edge);
            fill = Some(soft);
            let sides = Borders {
                left: edge,
                right: edge,
                between: none,
                inside_v: none,
                ..open
            };
            let header = Borders { top: edge, ..sides };
            let total = Borders {
                bottom: edge,
                ..sides
            };
            let strong_cell = |borders| part(bold(Some(white)), Some(base), borders);
            columns(strong_cell(header), strong_cell(total), Some(medium));
            let side = Borders {
                top: edge,
                bottom: edge,
                inside_v: none,
                ..open
            };
            parts.push((
                TablePart::FirstCol,
                strong_cell(Borders { left: edge, ..side }),
            ));
            parts.push((
                TablePart::LastCol,
                strong_cell(Borders {
                    right: edge,
                    ..side
                }),
            ));
        }
        "Grid Table 6 Colorful" => {
            text.color = Some(TextColor::Rgb(colored));
            table = all(line(0.5, strong));
            let header = Borders {
                bottom: line(1.5, strong),
                ..open
            };
            let total = Borders {
                top: double(0.5, strong),
                ..open
            };
            columns(
                part(bold(None), None, header),
                part(bold(None), None, total),
                Some(soft),
            );
        }
        "List Table 1 Light" => {
            let edge = line(0.5, strong);
            let (header, total) = (
                Borders {
                    bottom: edge,
                    ..open
                },
                Borders { top: edge, ..open },
            );
            columns(
                part(bold(None), None, header),
                part(bold(None), None, total),
                Some(soft),
            );
        }
        "List Table 2" => {
            let edge = line(0.5, strong);
            table = Borders {
                top: edge,
                bottom: edge,
                between: edge,
                ..open
            };
            columns(
                part(bold(None), None, open),
                part(bold(None), None, open),
                Some(soft),
            );
        }
        "List Table 3" => {
            let edge = line(0.5, base);
            table = Borders {
                top: edge,
                left: edge,
                bottom: edge,
                right: edge,
                ..open
            };
            let total = Borders {
                top: double(0.5, base),
                ..open
            };
            columns(
                part(bold(Some(white)), Some(base), open),
                part(bold(None), Some(white), total),
                None,
            );
            let (rows, cols) = (
                Borders {
                    top: edge,
                    bottom: edge,
                    ..open
                },
                Borders {
                    left: edge,
                    right: edge,
                    ..open
                },
            );
            parts.push((TablePart::Band1Horz, part(CharProps::default(), None, rows)));
            parts.push((TablePart::Band1Vert, part(CharProps::default(), None, cols)));
        }
        "List Table 4" => {
            let (edge, dark) = (line(0.5, strong), line(0.5, base));
            table = Borders {
                inside_v: None,
                ..all(edge)
            };
            let header = Borders {
                inside_v: None,
                ..all(dark)
            };
            let total = Borders {
                top: double(0.5, strong),
                ..open
            };
            columns(
                part(bold(Some(white)), Some(base), header),
                part(bold(None), None, total),
                Some(soft),
            );
        }
        "List Table 6 Colorful" => {
            text.color = Some(TextColor::Rgb(colored));
            let edge = line(0.5, base);
            table = Borders {
                top: edge,
                bottom: edge,
                ..open
            };
            let header = Borders {
                bottom: edge,
                ..open
            };
            let total = Borders {
                top: double(0.5, base),
                ..open
            };
            columns(
                part(bold(None), None, header),
                part(bold(None), None, total),
                Some(soft),
            );
        }
        _ => {}
    }
    let banded = !parts.is_empty();
    let mut style = Style {
        id: design.id(n),
        name: design.name(n),
        kind: StyleKind::Table,
        builtin: true,
        hidden: design.word == "Normal Table",
        priority: Some(design.priority),
        chr: text,
        table: Some(TableStyleParts {
            borders: (table != Borders::default()).then_some(table),
            fill,
            band_size: banded.then_some(1),
            col_band_size: banded.then_some(1),
            ..TableStyleParts::default()
        }),
        ..Style::default()
    };
    if design.word != "Normal Table" {
        // The cells' text is set close, whatever the spacing of the document.
        style.para = ParaProps {
            space_after: Some(0.),
            line_spacing: Some(LineSpacing::Multiple(1.)),
            ..ParaProps::default()
        };
    }
    for (place, format) in parts {
        style.set_table_part(place, format);
    }
    style
}

fn find<'a>(doc: &'a Document, name: &str) -> Option<&'a Style> {
    doc.styles
        .styles
        .iter()
        .find(|s| s.kind == StyleKind::Table && s.name.eq_ignore_ascii_case(name))
}

/// The gallery's design and color of a style, if it is one of them.
pub fn design_of(style: &Style) -> Option<(usize, usize)> {
    DESIGNS.iter().enumerate().find_map(|(i, design)| {
        let colors = if design.colored { COLORS } else { 1 };
        (0..colors)
            .find(|&n| style.name.eq_ignore_ascii_case(&design.name(n)))
            .map(|n| (i, n))
    })
}

/// The document's own definition of a design. The engine puts a few samples in every new
/// document: one that no table uses gives way to Word's definition.
fn own_definition<'a>(doc: &'a Document, design: &Design, n: usize) -> Option<&'a Style> {
    let style = find(doc, &design.name(n))?;
    let sample = design.colored
        && wordcraft_doc::styles::StyleSheet::default().get(&style.id) == Some(style)
        && !used(doc).contains(&style.id);
    (!sample).then_some(style)
}

/// The ids of the styles that the tables of the document have.
fn used(doc: &Document) -> std::collections::BTreeSet<String> {
    fn walk(blocks: &[Arc<Block>], out: &mut std::collections::BTreeSet<String>) {
        for table in blocks.iter().filter_map(|b| b.as_table()) {
            out.extend(table.props.style.clone());
            for cell in table.rows.iter().flat_map(|row| &row.cells) {
                walk(&cell.blocks, out);
            }
        }
    }
    let mut out = std::collections::BTreeSet::new();
    walk(&doc.body, &mut out);
    for part in doc.parts.values() {
        walk(&part.blocks, &mut out);
    }
    out
}

/// The other table styles of the document: its author's, and Word's that it already uses.
pub fn of_document(doc: &Document) -> Vec<(String, String)> {
    let used = used(doc);
    let mut out: Vec<_> = doc
        .styles
        .styles
        .iter()
        .filter(|s| {
            s.kind == StyleKind::Table
                && !s.is_normal_table()
                && design_of(s).is_none()
                && (used.contains(&s.id) || !s.builtin && !s.hidden)
        })
        .map(|s| (s.id.clone(), s.name.clone()))
        .collect();
    out.sort_by_key(|(_, name)| name.to_lowercase());
    out
}

fn table(s: &Session) -> Option<&Table> {
    let focus = &s.sel.focus;
    let (path, _, _) = focus.path.cell()?;
    s.doc.table(focus.story, &path)
}

/// The style of the table at the caret. A table without one has no lines of its own.
pub fn current(s: &Session) -> Option<Choice> {
    let table = table(s)?;
    let style = table
        .props
        .style
        .as_deref()
        .and_then(|id| s.doc.styles.get(id))
        .filter(|style| style.kind == StyleKind::Table);
    Some(match style {
        None => Choice::Design(0, 0),
        Some(style) => match design_of(style) {
            Some((design, color)) => Choice::Design(design, color),
            None => Choice::Style(style.id.clone()),
        },
    })
}

/// Whether the table states lines or backgrounds of its own, which cover its style.
pub fn covered(s: &Session) -> bool {
    table(s).is_some_and(|table| {
        let own = |cell: &Cell| {
            let cell = &cell.props;
            cell.borders.is_some() || cell.shading.is_some() || cell.no_shading.is_some()
        };
        table.props.borders.is_some()
            || table.props.shading.is_some()
            || table.rows.iter().flat_map(|row| &row.cells).any(own)
    })
}

/// The rows and columns that stand out, in the order of the engine's own names.
pub const PARTS: [&str; 6] = [
    "headerRow",
    "totalRow",
    "bandedRows",
    "firstColumn",
    "lastColumn",
    "bandedColumns",
];

fn flags(look: &TableLook) -> [bool; 6] {
    [
        look.header_row,
        look.total_row,
        look.banded_rows,
        look.first_column,
        look.last_column,
        look.banded_columns,
    ]
}

/// Which parts stand out in the table at the caret, in the order of `PARTS`.
pub fn parts(s: &Session) -> Option<[bool; 6]> {
    Some(flags(&look_of(&s.doc, table(s)?)))
}

pub fn set_part(s: &mut Session, part: &str, on: bool) -> Result<(), String> {
    if !PARTS.contains(&part) {
        return Err("Unknown part of a table".into());
    }
    tables::run_own(
        s,
        "table.leafLook",
        "Table Style Options",
        edit_look,
        &json!({"part":part,"on":on}),
    )
}

fn edit_look(s: &mut Session, args: &Value) -> CmdResult {
    tables::check_formatting(s)?;
    let on = args["on"] == true;
    let (story, path) = target(s)?;
    let table = s.doc.table(story, &path).ok_or_else(no_table)?;
    let mut look = look_of(&s.doc, table);
    match args["part"].as_str().unwrap_or_default() {
        "headerRow" => look.header_row = on,
        "totalRow" => look.total_row = on,
        "bandedRows" => look.banded_rows = on,
        "firstColumn" => look.first_column = on,
        "lastColumn" => look.last_column = on,
        "bandedColumns" => look.banded_columns = on,
        _ => return Err(CmdError::Params("unknown part".into())),
    }
    s.doc.table_mut(story, &path)?.props.look = look;
    tables::touch(s, story, &path)?;
    Ok(json!({}))
}

fn no_table() -> CmdError {
    CmdError::Disabled("not in a table".into())
}

fn target(s: &Session) -> Result<(wordcraft_doc::StoryRef, wordcraft_doc::Path), CmdError> {
    let focus = &s.sel.focus;
    let (path, _, _) = focus.path.cell().ok_or_else(no_table)?;
    Ok((focus.story, path))
}

/// The parts a table marks. Old files mark none in tables whose style has no parts: there
/// nobody chose it, and every design would come out bare, so the usual ones count.
fn look_of(doc: &Document, table: &Table) -> TableLook {
    let look = table.props.look;
    if flags(&look).contains(&true) {
        return look;
    }
    let style = resolved(doc, table);
    let bare = style.is_none_or(|style| {
        TablePart::ALL
            .into_iter()
            .skip(1)
            .all(|part| style.part(part).is_empty())
    });
    if bare { TableLook::default() } else { look }
}

fn resolved(doc: &Document, table: &Table) -> Option<TableStyleProps> {
    doc.styles.table_style(table.props.style.as_deref()?)
}

/// Give the table at the caret a style, as one Undo step. Its own lines and backgrounds,
/// which would cover the style, go; its text keeps its formatting.
pub fn apply(s: &mut Session, choice: &Choice) -> Result<(), String> {
    let args = match choice {
        Choice::Design(design, color) => json!({"design":design,"color":color}),
        Choice::Style(id) => json!({"style":id}),
    };
    tables::run_own(s, "table.leafStyle", "Table Style", edit, &args)
}

fn edit(s: &mut Session, args: &Value) -> CmdResult {
    tables::check_formatting(s)?;
    let (story, path) = target(s)?;
    let id = match args["style"].as_str() {
        Some(id) => {
            let style = s.doc.styles.get(id).filter(|s| s.kind == StyleKind::Table);
            Some(
                style
                    .ok_or_else(|| CmdError::Params("no such table style".into()))?
                    .id
                    .clone(),
            )
        }
        None => {
            let index = |key: &str| args[key].as_u64().map(|n| n as usize);
            let design = index("design").and_then(|i| DESIGNS.get(i));
            let color = index("color").filter(|n| *n < COLORS);
            let (Some(design), Some(color)) = (design, color) else {
                return Err(CmdError::Params("no such design".into()));
            };
            add(&mut s.doc, design, color)
        }
    };
    let table = s.doc.table(story, &path).ok_or_else(no_table)?;
    let look = look_of(&s.doc, table);
    let before = fills(table, &look, resolved(&s.doc, table).as_ref());
    let style = id.as_deref().and_then(|id| s.doc.styles.table_style(id));
    let after = fills(&bare(table), &look, style.as_ref());

    let table = s.doc.table_mut(story, &path)?;
    clear(table);
    table.props.style = id;
    table.props.look = look;
    for ((cell, before), after) in table
        .rows
        .iter_mut()
        .flat_map(|row| &mut row.cells)
        .zip(before)
        .zip(after)
    {
        keep_legible(cell, before, after);
    }
    tables::touch(s, story, &path)?;
    Ok(json!({}))
}

/// The id of a design in the document, where it joins the styles if it has to. A document
/// without Normal Table leaves a table with no lines without a style, which is the same.
fn add(doc: &mut Document, design: &Design, n: usize) -> Option<String> {
    if let Some(style) = own_definition(doc, design, n) {
        return Some(style.id.clone());
    }
    if design.word == "Normal Table" {
        return None;
    }
    let mut style = definition(doc, design, n);
    style.based_on = find(doc, "Normal Table").map(|s| s.id.clone());
    match find(doc, &style.name) {
        Some(old) => style.id = old.id.clone(),
        None if doc.styles.get(&style.id).is_some() => {
            style.id = doc.styles.new_id(&style.name);
        }
        None => {}
    }
    let id = style.id.clone();
    Arc::make_mut(&mut doc.styles).upsert(style);
    Some(id)
}

/// Take off what the table states itself and a style would give.
fn clear(table: &mut Table) {
    (table.props.borders, table.props.shading) = (None, None);
    for row in &mut table.rows {
        if let Some(own) = &mut row.props.exceptions {
            (own.borders, own.shading) = (None, None);
        }
        for cell in &mut row.cells {
            let cell = &mut cell.props;
            (cell.borders, cell.shading, cell.no_shading) = (None, None, None);
        }
    }
}

fn bare(table: &Table) -> Table {
    let mut table = table.clone();
    clear(&mut table);
    table
}

/// The background of every cell, row by row.
fn fills(table: &Table, look: &TableLook, style: Option<&TableStyleProps>) -> Vec<Rgb> {
    let (rows, columns) = (table.rows.len(), table.cols());
    let bands = style.map_or((0, 0), bands);
    let mut out = Vec::new();
    for (r, row) in table.rows.iter().enumerate() {
        for (c, cell) in row.cells.iter().enumerate() {
            let place = (table.grid_col(r, c), cell.span(), columns);
            let own = cell.props.shading.or(table.props.shading);
            let fill = own.or_else(|| {
                let style = style.filter(|_| cell.props.no_shading != Some(true))?;
                PartSet::of_cell(look, bands, (r, rows), place)
                    .iter()
                    .filter_map(|part| style.part(part).fill)
                    .last()
            });
            out.push(fill.unwrap_or(Rgb::WHITE));
        }
    }
    out
}

fn bands(style: &TableStyleProps) -> (u32, u32) {
    (
        style.parts.band_size.unwrap_or(0),
        style.parts.col_band_size.unwrap_or(0),
    )
}

fn contrast(a: Rgb, b: Rgb) -> f64 {
    let light = |c: Rgb| {
        let channel = |v: u8| {
            let v = f64::from(v) / 255.;
            if v <= 0.04045 {
                v / 12.92
            } else {
                ((v + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * channel(c.0) + 0.7152 * channel(c.1) + 0.0722 * channel(c.2) + 0.05
    };
    let (a, b) = (light(a), light(b));
    a.max(b) / a.min(b)
}

/// White text on a dark cell can't stay white when the style takes the background away, nor
/// black text on a header that turns dark. Such text takes the style's color.
fn keep_legible(cell: &mut Cell, before: Rgb, after: Rgb) {
    let lost = |color: Option<TextColor>| {
        matches!(color, Some(TextColor::Rgb(color))
            if contrast(color, after) < 3. && contrast(color, before) > contrast(color, after))
    };
    for block in &mut cell.blocks {
        let hidden = block.as_para().is_some_and(|p| {
            p.props.shading.is_none() && p.runs.iter().any(|run| lost(run.props.color))
        });
        if !hidden {
            continue;
        }
        if let Block::Para(p) = Arc::make_mut(block) {
            for run in &mut p.runs {
                if lost(run.props.color) && run.props.shading.is_none() {
                    run.props.color = None;
                }
            }
            p.touch();
        }
    }
}

/// How one cell of the picture of a style looks.
#[derive(Clone, Debug, PartialEq)]
pub struct Sample {
    pub fill: Option<Rgb>,
    /// Top, left, bottom and right lines that are drawn.
    pub lines: [Option<Border>; 4],
    pub text: Rgb,
    pub bold: bool,
}

/// Rows and columns of the picture of a style.
pub const SAMPLE: (usize, usize) = (5, 5);

/// The picture of a choice for the table at the caret, row by row.
pub fn sample(s: &Session, choice: &Choice) -> Vec<Sample> {
    let look = table(s).map_or_else(TableLook::default, |t| look_of(&s.doc, t));
    let style = match choice {
        Choice::Style(id) => s.doc.styles.table_style(id),
        Choice::Design(design, color) => {
            let design = &DESIGNS[*design];
            match own_definition(&s.doc, design, *color) {
                Some(style) => s.doc.styles.table_style(&style.id),
                None => {
                    let style = definition(&s.doc, design, *color);
                    let id = style.id.clone();
                    let mut sheet = wordcraft_doc::styles::StyleSheet {
                        styles: Vec::new(),
                        ..Default::default()
                    };
                    sheet.upsert(style);
                    sheet.table_style(&id)
                }
            }
        }
    }
    .unwrap_or_default();
    draw(&style, &look)
}

fn draw(style: &TableStyleProps, look: &TableLook) -> Vec<Sample> {
    let (rows, columns) = SAMPLE;
    let table = style.parts.borders.unwrap_or_default();
    let mut out = Vec::with_capacity(rows * columns);
    for r in 0..rows {
        for c in 0..columns {
            let set = PartSet::of_cell(look, bands(style), (r, rows), (c, 1, columns));
            let (mut fill, mut chr, mut borders) = (None, CharProps::default(), Vec::new());
            for part in set.iter() {
                let format = style.part(part);
                fill = format.fill.or(fill);
                chr.overlay(&format.chr);
                if let Some(b) = format.borders.filter(|_| part != TablePart::WholeTable) {
                    borders.push((part, b));
                }
            }
            let (first, last) = (c == 0, c + 1 == columns);
            let own = part_borders(&borders, (r, rows), (first, last));
            let inner = |edge: bool, outside, inside| if edge { outside } else { inside };
            let lines = [
                own.top.or(inner(r == 0, table.top, table.between)),
                own.left.or(inner(first, table.left, table.inside_v)),
                own.bottom
                    .or(inner(r + 1 == rows, table.bottom, table.between)),
                own.right.or(inner(last, table.right, table.inside_v)),
            ]
            .map(|line| line.filter(Border::is_visible));
            out.push(Sample {
                fill,
                lines,
                text: match chr.color {
                    Some(TextColor::Rgb(color)) => color,
                    _ if fill.is_some_and(|f| f.luma() < 100.) => Rgb::WHITE,
                    _ => Rgb::BLACK,
                },
                bold: chr.bold == Some(true),
            });
        }
    }
    out
}
