//! The engine changes Leaf carries on its WordCraft branch (docs/DECISIONS.md), through the
//! application's own document paths. An engine upgrade must keep these passing.
use serde_json::json;
use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};
use wordcraft_doc::{
    Block, Document, InlineObject, Paragraph, PartKind, Path, Pos, StoryRef, Table,
    para::{Anchor, Float, ShapeKind, Wrap},
    para_block,
    props::{CellSpacing, CellSpacingKind, HeightRule, TableFloat},
};
use wordcraft_engine::{Session, cmd::page, layout::Placed};
use wordcraft_gnome::{
    document_properties::{self, ColumnKind, ColumnScope, ColumnSetup, PageSetup},
    header_footer::{self, Region},
    references, saving, tables,
};

fn caret(s: &mut Session, path: &[u32]) {
    let pos = Pos::new(StoryRef::Body, Path(path.to_vec()), 0);
    s.run("caret.set", &json!({"pos": pos, "extend": false}))
        .unwrap();
}

/// How many of the body's blocks are tables, and the rows of the first one.
fn body_tables(s: &Session) -> (usize, usize) {
    let mut found = s.doc.body.iter().filter_map(|b| b.as_table()).peekable();
    let rows = found.peek().map_or(0, |t| t.rows.len());
    (found.count(), rows)
}

fn split_table() -> Session {
    let mut s = Session::new(Document::new());
    s.run("insert.table", &json!({"rows":4,"cols":3})).unwrap();
    for row in 0..4 {
        caret(&mut s, &[0, row, 0, 0]);
        s.run("text.insert", &json!({"text": format!("Fila {row}")}))
            .unwrap();
    }
    caret(&mut s, &[0, 2, 0, 0]);
    s.run("table.splitTable", &json!({})).unwrap();
    caret(&mut s, &[0, 1, 0, 0]);
    s
}

#[test]
fn a_split_table_joins_again_as_one_undo_step() {
    let mut s = split_table();
    assert_eq!(body_tables(&s), (2, 2));
    let split = s.doc.clone();
    assert_eq!(tables::join_unavailable(&s), None);
    assert_eq!(s.doc, split, "asking changes nothing");
    tables::join_next(&mut s).unwrap();
    assert_eq!(body_tables(&s), (1, 4));
    assert_eq!(
        s.sel.focus.path.cell().map(|(_, r, c)| (r, c)),
        Some((2, 0))
    );
    let joined = s.doc.clone();
    s.run("edit.undo", &json!({})).unwrap();
    assert_eq!(s.doc, split);
    s.run("edit.redo", &json!({})).unwrap();
    assert_eq!(s.doc, joined);
}

#[test]
fn joining_works_on_reopened_documents_and_survives_saving() {
    let root = std::env::temp_dir().join(format!("leaf-join-{}", std::process::id()));
    std::fs::create_dir_all(&root).unwrap();
    for ext in ["docx", "odt"] {
        let path = root.join(format!("split.{ext}"));
        saving::save(&mut split_table(), &path).unwrap();
        let mut s = wordcraft_gnome::open_document(&path).unwrap();
        assert_eq!(body_tables(&s), (2, 2), "{ext}");
        caret(&mut s, &[0, 0, 0, 0]);
        assert_eq!(tables::join_unavailable(&s), None, "{ext}");
        tables::join_next(&mut s).unwrap();
        let text = s.doc.plain_text(StoryRef::Body);
        saving::save(&mut s, &path).unwrap();
        let reopened = wordcraft_gnome::open_document(&path).unwrap();
        assert_eq!(body_tables(&reopened), (1, 4), "{ext}");
        assert_eq!(reopened.doc.plain_text(StoryRef::Body), text, "{ext}");
    }
    std::fs::remove_dir_all(root).unwrap();
}

/// #277: word processors round cells and columns to twips separately, so a saved table can have
/// a 4535 twip cell in a 4536 twip column. That is no reason to refuse.
#[test]
fn reopened_tables_join_when_cells_are_a_twip_off_their_column() {
    const TWIP: f32 = 1.0 / 20.0;
    let root = std::env::temp_dir().join(format!("leaf-join-twip-{}", std::process::id()));
    std::fs::create_dir_all(&root).unwrap();
    for fixed in [true, false] {
        let mut s = split_table();
        let tables: Vec<_> = (0..s.doc.body.len())
            .filter(|i| s.doc.body[*i].as_table().is_some())
            .collect();
        for i in tables {
            let table = s.doc.table_mut(StoryRef::Body, &Path::top(i)).unwrap();
            table.props.fixed = fixed;
            for row in &mut table.rows {
                row.cells[0].props.width = Some(table.grid[0] - TWIP);
            }
        }
        let path = root.join("twip.docx");
        saving::save(&mut s, &path).unwrap();
        let mut s = wordcraft_gnome::open_document(&path).unwrap();
        let table = s.doc.table(StoryRef::Body, &Path::top(0)).unwrap();
        let off = table.grid[0] - table.rows[0].cells[0].props.width.unwrap();
        assert!(
            (0.04..0.06).contains(&off),
            "the file keeps the twip: {off}"
        );
        caret(&mut s, &[0, 0, 0, 0]);
        assert_eq!(tables::join_unavailable(&s), None, "fixed: {fixed}");
        tables::join_next(&mut s).unwrap();
        assert_eq!(body_tables(&s), (1, 4));
    }
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn a_refused_join_explains_why_and_changes_nothing() {
    let refused = |s: &mut Session, reason: &str| {
        let before = s.doc.clone();
        assert_eq!(tables::join_unavailable(s), Some(reason));
        assert_eq!(tables::join_next(s), Err(reason.to_string()));
        assert_eq!(s.doc, before);
    };
    let mut s = split_table();
    caret(&mut s, &[1]);
    refused(
        &mut s,
        "Place the cursor in the first table, without selecting cells.",
    );
    s.run("text.insert", &json!({"text":"In between"})).unwrap();
    caret(&mut s, &[0, 0, 0, 0]);
    refused(&mut s, "There is no table right after this one.");
    let mut s = split_table();
    s.run("table.insertColumnRight", &json!({})).unwrap();
    refused(&mut s, "The columns of the two tables are different.");
    let mut s = split_table();
    s.run("table.properties", &json!({"align":"center"}))
        .unwrap();
    refused(
        &mut s,
        "The two tables have different styles or properties.",
    );
    let mut s = split_table();
    s.doc.settings.track_changes = true;
    refused(&mut s, "Accept or reject the tracked changes first.");
    let mut s = split_table();
    s.doc.settings.protection = Some("readOnly".into());
    refused(&mut s, "The document is protected.");
}

/// #1: text running on into a column of another width takes the lines that column needs.
#[test]
fn a_paragraph_fills_each_column_to_its_own_width() {
    let mut s = Session::new(Document::from_text(
        &"Texto corrido para llenar dos columnas distintas. ".repeat(90),
    ));
    let width = page::sect(&s).text_width();
    let (narrow, wide) = ((width - 18.0) * 0.3, (width - 18.0) * 0.7);
    let setup = ColumnSetup {
        count: 2,
        space: 18.0,
        separator: false,
        kind: ColumnKind::Custom,
        widths: vec![(narrow, 18.0), (wide, 0.0)],
    };
    document_properties::apply_columns(&mut s, &setup, ColumnScope::Document).unwrap();
    let layout = s.layout();
    let widest = |from: f32, to: f32| {
        layout.pages[0]
            .items
            .iter()
            .filter_map(|item| match item {
                Placed::Lines {
                    x, para, l0, l1, ..
                } if *x >= from && *x < to => (*l0..*l1)
                    .filter_map(|l| para.lines.get(l)?.xs.last().copied())
                    .reduce(f32::max),
                _ => None,
            })
            .fold(0.0, f32::max)
    };
    let left = page::sect(&s).margin_left;
    let (first, second) = (
        widest(left - 1.0, left + narrow),
        widest(left + narrow, f32::MAX),
    );
    assert!(first <= narrow + 5.0, "{first} in {narrow}");
    assert!(second > wide * 0.8, "{second} in {wide}");
}

/// #99: a footnote cited in a table row stays clear of the footer, whichever row cites it.
#[test]
fn footnotes_cited_in_a_table_stay_above_the_footer() {
    let mut base = Session::new(Document::new());
    let setup = PageSetup {
        width: 595.3,
        height: 841.9,
        top: 28.35,
        bottom: 28.35,
        left: 28.35,
        right: 28.35,
    };
    document_properties::apply(&mut base, setup, true).unwrap();
    base.run("layout.columns", &json!({"count":2,"space":14.15}))
        .unwrap();
    base.run("insert.table", &json!({"rows":24,"cols":2}))
        .unwrap();
    for (row, col) in (0..24).flat_map(|row| [(row, 0), (row, 1)]) {
        caret(&mut base, &[0, row, col, 0]);
        base.run(
            "text.insert",
            &json!({"text":"Contenido corriente de una celda. ".repeat(4)}),
        )
        .unwrap();
    }
    header_footer::enter(&mut base, 0, Region::Footer).unwrap();
    base.run("text.insert", &json!({"text":"Un pie de página"}))
        .unwrap();
    header_footer::close(&mut base).unwrap();
    for row in 0..24 {
        let mut s = Session::new(base.doc.clone());
        caret(&mut s, &[0, row, 0, 0]);
        s.run("references.footnote", &json!({"text":"Una nota breve."}))
            .unwrap();
        let (note, footer) = note_and_footer(&mut s);
        assert!(note <= footer + 0.05, "row {row}: {note} over {footer}");
    }
}

/// Where the only footnote ends and where the footer of its page starts, in points.
fn note_and_footer(s: &mut Session) -> (f32, f32) {
    let doc = s.doc.clone();
    let footnote = |story: &StoryRef| match story {
        StoryRef::Part(id) => doc
            .parts
            .get(id)
            .is_some_and(|p| p.kind == PartKind::Footnote),
        _ => false,
    };
    let layout = s.layout();
    let found: Vec<_> = layout
        .pages
        .iter()
        .filter_map(|p| {
            let note = p.items.iter().find_map(|item| match item {
                Placed::Lines {
                    story,
                    y,
                    para,
                    l0,
                    l1,
                    ..
                } if footnote(story) && l1 > l0 => {
                    let last = &para.lines[l1 - 1];
                    Some(y + last.top - para.lines[*l0].top + last.height)
                }
                _ => None,
            })?;
            let footer = p.footer.iter().filter_map(|item| match item {
                Placed::Lines { y, l0, l1, .. } if l1 > l0 => Some(*y),
                _ => None,
            });
            Some((note, footer.fold(p.h, f32::min)))
        })
        .collect();
    assert_eq!(found.len(), 1, "the note is on one page");
    found[0]
}

/// `lines` short paragraphs with floating tables after them, saved as DOCX and opened again. Each
/// table has its rows, 40 points high, and its distance below the paragraph that follows it.
fn floating_tables(lines: usize, tables: &[(usize, f32)]) -> Session {
    let text = |words: String| para_block(Paragraph::with_text(&words, Default::default()));
    let mut doc = Document::new();
    doc.body = (0..lines).map(|i| text(format!("Línea {i}"))).collect();
    for (rows, y) in tables {
        let mut table = Table::new(*rows, 1, 468.0);
        for row in &mut table.rows {
            row.props.height = Some(40.0);
            row.props.height_rule = HeightRule::Exact;
        }
        table.props.float = Some(TableFloat {
            h_rel: Anchor::Margin,
            v_rel: Anchor::Paragraph,
            y: *y,
            overlap: true,
            ..Default::default()
        });
        doc.body.push(Arc::new(Block::Table(table)));
        doc.body.push(text("Después de la tabla".into()));
    }
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let id = (std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed));
    let path = std::env::temp_dir().join(format!("leaf-floating-{}-{}.docx", id.0, id.1));
    saving::save(&mut Session::new(doc), &path).unwrap();
    let session = wordcraft_gnome::open_document(&path).unwrap();
    std::fs::remove_file(path).unwrap();
    session
}

/// The page, top and bottom of each row of the table at `block`.
fn table_rows(s: &mut Session, block: u32) -> Vec<(usize, f32, f32)> {
    let mut rows = Vec::new();
    for (page, laid) in s.layout().pages.iter().enumerate() {
        rows.extend(laid.items.iter().filter_map(|item| match item {
            Placed::Cell { table, rect, .. } if table.0 == [block] => {
                Some((page, rect.y, rect.bottom()))
            }
            _ => None,
        }));
    }
    rows
}

#[test]
fn a_long_floating_table_runs_on_unless_it_is_placed_above_its_paragraph() {
    let mut pages = |y: f32| -> Vec<usize> {
        let mut s = floating_tables(20, &[(10, y)]);
        table_rows(&mut s, 20).iter().map(|row| row.0).collect()
    };
    let below = pages(0.0);
    assert!(below.contains(&0) && below.contains(&1), "{below:?}");
    let above = pages(-5.0);
    assert!(
        above.len() == 10 && above.iter().all(|p| *p == 1),
        "{above:?}"
    );
}

#[test]
fn floating_tables_one_after_another_do_not_cover_each_other() {
    let mut s = floating_tables(2, &[(3, 0.0), (3, 0.0)]);
    let (first, second) = (table_rows(&mut s, 2), table_rows(&mut s, 4));
    assert_eq!((first.len(), second.len()), (3, 3));
    assert!(second[0].1 >= first[2].2 - 0.1, "{first:?} {second:?}");
}

/// A rectangle standing for a logo.
fn logo(w: f32, h: f32, float: Float) -> InlineObject {
    InlineObject::Shape {
        kind: ShapeKind::Rectangle,
        w,
        h,
        fill: None,
        stroke: None,
        stroke_width: 1.0,
        float,
        story: None,
        freeform: None,
        effects: Default::default(),
        extra: Default::default(),
    }
}

/// The document as a DOCX file brings it back.
fn reopened(doc: Document, name: &str) -> Session {
    let path = std::env::temp_dir().join(format!("leaf-{name}-{}.docx", std::process::id()));
    saving::save(&mut Session::new(doc), &path).unwrap();
    let s = wordcraft_gnome::open_document(&path).unwrap();
    std::fs::remove_file(path).unwrap();
    s
}

/// The left edge and top of each paragraph's text in `items`, in order.
fn text_places(items: &[Placed]) -> Vec<(f32, f32)> {
    items
        .iter()
        .filter_map(|item| match item {
            Placed::Lines { para, x, y, .. } => Some((x + para.lines[0].left, *y)),
            _ => None,
        })
        .collect()
}

#[test]
fn a_title_stays_beside_a_logo_in_a_narrow_column() {
    let mut doc = Document::from_text("\nTitle of the leaflet\nWhat it is about\n\nAfter");
    let shape = logo(80.0, 100.0, Float::default());
    doc.insert_object(&Pos::body(0, 0), shape, &Default::default())
        .unwrap();
    let mut top = doc.last_section.clone();
    top.columns.count = 2;
    top.columns.widths = vec![(90.0, 36.0), (340.0, 0.0)];
    doc.para_mut(StoryRef::Body, &Path::top(3)).unwrap().section = Some(Box::new(top));
    doc.last_section.start = wordcraft_doc::section::SectionStart::Continuous;
    let mut s = reopened(doc, "narrow-logo");
    let places = text_places(&s.layout().pages[0].items);
    let (logo, title, after) = (places[0], places[1], places[places.len() - 1]);
    assert!(title.0 > logo.0 + 90.0, "in the wide column: {places:?}");
    assert!(after.1 < logo.1 + 140.0, "no gap below: {places:?}");
}

/// The page break leaves the object's line on a page that the object fills.
#[test]
fn an_object_as_high_as_the_page_leaves_no_empty_pages_behind() {
    let mut doc = Document::from_text("Before\u{c} \nAfter");
    let page = doc.last_section.clone();
    let float = Float {
        wrap: Wrap::Tight,
        h_rel: Anchor::Page,
        v_rel: Anchor::Page,
        x: 10.0,
        y: 10.0,
        ..Default::default()
    };
    let object = logo(page.page_w - 20.0, page.page_h - 20.0, float);
    let end = doc.body[0].as_para().unwrap().text.len();
    doc.insert_object(&Pos::body(0, end), object, &Default::default())
        .unwrap();
    let pages = reopened(doc, "page-high").layout().pages.len();
    assert!(pages <= 4, "{pages} pages");
}

#[test]
fn a_logo_in_a_header_cell_stands_at_its_top_with_the_text_beside_it() {
    let mut doc = Document::from_text("Body");
    let mut second = Paragraph::with_text("Second line", Default::default());
    let float = Float {
        wrap: Wrap::Square,
        h_rel: Anchor::Page,
        v_rel: Anchor::Page,
        ..Default::default()
    };
    second
        .insert_object(0, logo(100.0, 60.0, float), &Default::default())
        .unwrap();
    let first = Paragraph::with_text("First line", Default::default());
    let mut table = Table::new(1, 1, 400.0);
    table.rows[0].cells[0].blocks = vec![para_block(first), para_block(second)];
    let end = para_block(Paragraph::default());
    let id = doc.add_part(PartKind::Header, vec![Arc::new(Block::Table(table)), end]);
    doc.last_section.headers.default = Some(id);
    let mut s = reopened(doc, "cell-logo");
    let header = &s.layout().pages[0].header;
    let places = text_places(header);
    let shape = header.iter().find_map(|item| match item {
        Placed::Shape { rect, .. } => Some(*rect),
        _ => None,
    });
    let shape = shape.expect("the logo is drawn");
    assert!((shape.y - places[0].1).abs() < 1.0, "{shape:?} {places:?}");
    for line in &places[..2] {
        assert!(line.0 >= shape.right(), "{shape:?} {places:?}");
    }
}

/// A report with a contents and a list of figures, as Word saves them, both out of date.
fn report_with_two_indexes() -> Document {
    let mut doc = Document::from_text("Old heading\t9\nOld figure\t9\nBelow\nOne\nFigure : Kiln");
    let styles = ["TOC1", "TableofFigures", "", "Heading1", "Caption"];
    for (i, style) in styles.iter().enumerate().filter(|(_, s)| !s.is_empty()) {
        doc.para_mut(StoryRef::Body, &Path::top(i))
            .unwrap()
            .props
            .style = Some((*style).into());
    }
    let caption = doc.para_mut(StoryRef::Body, &Path::top(4)).unwrap();
    let seq = InlineObject::Field {
        instr: "SEQ Figure \\* ARABIC".into(),
        result: "1".into(),
        locked: false,
        dirty: false,
        code: false,
        form: String::new(),
    };
    caption.insert_object(7, seq, &Default::default()).unwrap();
    for (i, instr) in [r#"TOC \o "1-3" \h"#, r#"TOC \h \c "Figure""#]
        .iter()
        .enumerate()
    {
        let p = doc.para_mut(StoryRef::Body, &Path::top(i)).unwrap();
        let start = InlineObject::FieldStart {
            instr: (*instr).into(),
            locked: false,
            dirty: false,
        };
        p.insert_object(p.len(), InlineObject::FieldEnd, &Default::default())
            .unwrap();
        p.insert_object(0, start, &Default::default()).unwrap();
    }
    doc
}

fn body_lines(s: &Session) -> Vec<String> {
    let paragraphs = s.doc.body.iter().filter_map(|b| b.as_para());
    paragraphs
        .map(|p| p.plain_text())
        .filter(|t| !t.is_empty())
        .collect()
}

#[test]
fn saving_leaves_the_indexes_of_a_file_and_update_rebuilds_them_all() {
    let mut s = reopened(report_with_two_indexes(), "two-indexes");
    let below = ["Below", "One", "Figure 1: Kiln"];
    references::refresh_derived(&mut s).unwrap();
    assert_eq!(body_lines(&s)[..2], ["Old heading\t9", "Old figure\t9"]);
    for (i, index) in [true, true, false].into_iter().enumerate() {
        assert_eq!(references::in_index(&s, &Pos::body(i, 5)), index);
    }
    references::update(&mut s).unwrap();
    // The list of figures is still a field around its entries, in Word's style and with links.
    for s in [&s, &reopened(s.doc.clone(), "two-indexes-updated")] {
        let lines = body_lines(s);
        assert_eq!(lines[..2], ["One\t1", "Figure 1: Kiln\t1"]);
        assert_eq!(lines[2..], below);
        let ranges = s.doc.field_ranges(StoryRef::Body);
        let list = ranges.iter().find(|r| r.instr.contains("Figure"));
        let entry = s.doc.para_at(&list.unwrap().start).unwrap();
        assert_eq!(entry.props.style.as_deref(), Some("TableofFigures"));
        assert!(entry.props_of_char(3).link.is_some(), "{entry:?}");
    }
}

/// How far the last row of the table at `block` starts below the first one.
fn row_step(s: &mut Session, block: u32) -> f32 {
    let rows = table_rows(s, block);
    rows.last().unwrap().1 - rows[0].1
}

fn two_rows() -> Document {
    let mut doc = Document::from_text("Above");
    let mut table = Table::new(2, 2, 300.);
    for row in &mut table.rows {
        for cell in &mut row.cells {
            cell.blocks = vec![para_block(Paragraph::with_text("Cell", Default::default()))];
        }
    }
    doc.body.push(Arc::new(Block::Table(table)));
    doc.body.push(para_block(Paragraph::default()));
    doc
}

#[test]
fn space_between_cells_is_laid_out_and_kept() {
    let table = |doc: &Document| doc.body[1].as_table().unwrap().clone();
    let space = |width| {
        Some(CellSpacing {
            width,
            kind: CellSpacingKind::Dxa,
        })
    };
    let plain = row_step(&mut Session::new(two_rows()), 1);
    let mut doc = two_rows();
    let Some(Block::Table(t)) = doc.body.get_mut(1).map(Arc::make_mut) else {
        unreachable!()
    };
    t.props.cell_spacing = space(60);
    t.rows[1].props.cell_spacing = space(80);
    t.rows[0].cells[0].props.fit_text = Some(true);
    let mut s = reopened(doc, "cell-spacing");
    let kept = table(&s.doc);
    assert_eq!(kept.props.cell_spacing, space(60));
    assert_eq!(kept.rows[0].props.cell_spacing, None);
    assert_eq!(kept.rows[1].props.cell_spacing, space(80));
    assert_eq!(kept.rows[0].cells[0].props.fit_text, Some(true));
    let spaced = row_step(&mut s, 1);
    assert!(spaced > plain + 6., "{spaced} {plain}");
}

/// Word leaves out an empty paragraph with a hidden end-of-cell mark only when no text is above.
#[test]
fn an_empty_line_below_the_text_of_a_cell_stays() {
    let step = |hide: bool, above: &str| {
        let mut doc = two_rows();
        let Some(Block::Table(t)) = doc.body.get_mut(1).map(Arc::make_mut) else {
            unreachable!()
        };
        for cell in &mut t.rows[0].cells {
            cell.props.hide_mark = hide;
            cell.blocks = vec![
                para_block(Paragraph::with_text(above, Default::default())),
                para_block(Paragraph::default()),
            ];
        }
        row_step(&mut reopened(doc, "hidden-mark"), 1)
    };
    assert!((step(true, "Text") - step(false, "Text")).abs() < 0.1);
    assert!(step(true, "") < step(false, "") - 5.);
}

#[test]
fn a_floating_table_taller_than_a_page_starts_at_its_offset() {
    let top = |y| table_rows(&mut floating_tables(3, &[(80, y)]), 3)[0];
    let (at_text, lower) = (top(0.), top(60.));
    assert_eq!((at_text.0, lower.0), (0, 0));
    assert!(
        (lower.1 - at_text.1 - 60.).abs() < 1.,
        "{at_text:?} {lower:?}"
    );
}

/// Word's column widths, whatever a word measures here, until the cell or its column changes.
#[test]
fn columns_word_laid_out_are_kept_after_saving() {
    let mut doc = two_rows();
    let Some(Block::Table(t)) = doc.body.get_mut(1).map(Arc::make_mut) else {
        unreachable!()
    };
    t.grid = vec![250., 30.];
    t.props.width = Some(280.);
    for row in &mut t.rows {
        for (cell, width) in row.cells.iter_mut().zip([250., 30.]) {
            cell.props.width = Some(width);
            cell.props.laid = Some(width);
            cell.blocks = vec![para_block(Paragraph::with_text(
                "Unbreakable",
                Default::default(),
            ))];
        }
    }
    let width = |s: &mut Session| -> f32 {
        let laid = s.layout();
        let cell = laid.pages[0].items.iter().filter_map(|item| match item {
            Placed::Cell { rect, .. } => Some(rect.w),
            _ => None,
        });
        cell.skip(1).step_by(2).next().unwrap()
    };
    let laid = |s: &Session| -> Vec<bool> {
        let rows = &s.doc.body[1].as_table().unwrap().rows;
        let cells = rows.iter().flat_map(|r| &r.cells);
        cells.map(|c| c.props.laid.is_some()).collect()
    };
    let mut s = reopened(doc, "laid-columns");
    assert_eq!(laid(&s), [true; 4]);
    assert!((width(&mut s) - 30.).abs() < 0.1);
    // Typing makes room for the cell's words, also once saved, and undoing takes it back.
    caret(&mut s, &[1, 0, 1, 0]);
    s.run("text.insert", &json!({"text": "Very"})).unwrap();
    let grown = width(&mut s);
    assert!(grown > 40., "{grown}");
    let mut again = reopened(s.doc.clone(), "laid-columns-typed");
    assert_eq!(laid(&again), [true, false, true, true]);
    assert!((width(&mut again) - grown).abs() < 0.1);
    s.run("edit.undo", &json!({})).unwrap();
    assert!((width(&mut s) - 30.).abs() < 0.1);
    // A table made here isn't Word's.
    assert_eq!(laid(&reopened(two_rows(), "own-columns")), [false; 4]);
}

/// A tab goes to a stop set in the margin and keeps its text on the line, in files older than
/// Word 2013: an answer beside each question took a line of its own.
#[test]
fn text_after_a_tab_stop_in_the_margin_stays_on_its_line() {
    use wordcraft_doc::props::{TabAlign, TabLeader, TabStop};
    let height = |mode: u32| {
        let mut doc = Document::from_text("Work at heights\tNO\nEnd");
        doc.settings.compat_mode = Some(mode);
        let stop = doc.last_section.text_width() + 8.0;
        doc.format_paragraphs(&Pos::body(0, 0), &Pos::body(0, 0), &|p| {
            p.tabs = Some(vec![TabStop {
                pos: stop,
                align: TabAlign::Left,
                leader: TabLeader::None,
            }]);
        })
        .unwrap();
        let places =
            text_places(&reopened(doc, &format!("margin-tab-{mode}")).layout().pages[0].items);
        places[1].1 - places[0].1
    };
    assert!(height(11) < height(15) - 5.0, "one line, not two");
}

/// A line break can also move the next line below a picture. The file says so in the break, and
/// saving keeps it.
#[test]
fn a_line_break_that_clears_a_picture_is_kept() {
    use wordcraft_doc::props::BreakClear;
    let step = |clear: Option<BreakClear>, name: &str| {
        let mut doc = Document::new();
        doc.body[0] = para_block(Paragraph::with_text("Before\nAfter", Default::default()));
        let beside = Float {
            wrap: Wrap::Square,
            ..Default::default()
        };
        doc.insert_object(
            &Pos::body(0, 0),
            logo(100.0, 200.0, beside),
            &Default::default(),
        )
        .unwrap();
        let at = doc.para_at(&Pos::body(0, 0)).unwrap().text.find('\n');
        let at = at.unwrap();
        doc.format_range(&Pos::body(0, at), &Pos::body(0, at + 1), &|c| {
            c.break_clear = clear;
        })
        .unwrap();
        let mut s = reopened(doc, name);
        let laid = s.layout();
        let mut lines = laid.pages[0].items.iter().filter_map(|item| match item {
            Placed::Lines { para, .. } => {
                Some(para.lines.iter().map(|l| l.top).collect::<Vec<_>>())
            }
            _ => None,
        });
        let tops = lines.next().unwrap();
        tops[1] - tops[0]
    };
    assert!(step(None, "plain-break") < 50.0);
    assert!(step(Some(BreakClear::All), "clearing-break") >= 200.0);
}

/// The text of a merged cell that is longer than the page goes on on the next one.
#[test]
fn the_text_of_a_merged_cell_goes_on_on_the_next_page() {
    use wordcraft_doc::props::VMerge;
    let mut table = Table::new(2, 2, 400.0);
    table.rows[0].cells[0].props.vmerge = VMerge::Restart;
    table.rows[1].cells[0].props.vmerge = VMerge::Continue;
    table.rows[0].cells[0].blocks = (0..90)
        .map(|i| {
            para_block(Paragraph::with_text(
                &format!("Line {i}"),
                Default::default(),
            ))
        })
        .collect();
    let mut doc = Document::from_text("Before\nAfter");
    doc.body.insert(1, Arc::new(Block::Table(table)));
    let mut s = reopened(doc, "merged-cell-pages");
    let laid = s.layout();
    assert!(laid.pages.len() > 1);
    for page in &laid.pages {
        assert!(text_places(&page.items).iter().all(|(_, y)| *y < page.h));
    }
}
