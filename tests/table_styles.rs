//! Table styles: Word's designs, the document's own styles and the parts that stand out.
use serde_json::{Value, json};
use std::io::Read;
use wordcraft_doc::{
    Document, Table,
    props::{Rgb, TextColor},
    styles::{StyleKind, TablePart},
};
use wordcraft_engine::Session;
use wordcraft_gnome::{
    saving,
    table_styles::{self as styles, COLORS, Choice, DESIGNS, Draft, Lines, PARTS, SAMPLE},
};

fn run(s: &mut Session, cmd: &str, args: Value) {
    s.run(cmd, &args).unwrap_or_else(|e| panic!("{cmd}: {e}"));
}
fn sample() -> Session {
    let mut s = Session::new(Document::new());
    run(&mut s, "insert.table", json!({"rows":4,"cols":3}));
    run(&mut s, "text.insert", json!({"text":"Title"}));
    s
}
fn table(doc: &Document) -> &Table {
    doc.body.iter().find_map(|b| b.as_table()).unwrap()
}
fn design(word: &str) -> usize {
    DESIGNS.iter().position(|d| d.word == word).unwrap()
}
fn reopened(s: &mut Session) -> Document {
    static NEXT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    let n = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let path = std::env::temp_dir().join(format!("leaf-style-{}-{n}.docx", std::process::id()));
    saving::save(s, &path).unwrap();
    let doc = wordcraft_gnome::open_document(&path).unwrap().doc;
    std::fs::remove_file(path).unwrap();
    doc
}

#[test]
fn every_design_is_one_undo_step_and_survives_saving() {
    for (i, d) in DESIGNS.iter().enumerate() {
        for color in 0..if d.colored { COLORS } else { 1 } {
            let mut s = sample();
            // A new table has the plain grid: taking it again changes nothing.
            let first = usize::from(d.word == "Normal Table");
            styles::apply(&mut s, &Choice::Design(first, 0)).unwrap();
            let (before, depth) = (table(&s.doc).clone(), s.undo_depth());
            let choice = Choice::Design(i, color);
            let picture = styles::sample(&s, &choice);
            assert_eq!(picture.len(), SAMPLE.0 * SAMPLE.1);
            styles::apply(&mut s, &choice).unwrap();
            assert_eq!(s.undo_depth(), depth + 1, "{}", d.word);
            assert_eq!(styles::current(&s), Some(choice.clone()), "{}", d.word);
            assert_eq!(styles::sample(&s, &choice), picture, "{}", d.word);
            let doc = reopened(&mut s);
            let id = table(&doc).props.style.clone();
            let (kept, own) = (
                id.as_deref().and_then(|id| doc.styles.get(id)),
                table(&s.doc)
                    .props
                    .style
                    .as_deref()
                    .and_then(|id| s.doc.styles.get(id)),
            );
            if i > 0 {
                let (kept, own) = (kept.unwrap(), own.unwrap());
                assert_eq!(kept.name, d.name(color));
                assert!(kept.builtin, "Word takes it as one of its own");
                for part in TablePart::ALL {
                    assert_eq!(
                        kept.table_part(part),
                        own.table_part(part),
                        "{} {part:?}",
                        d.word
                    );
                }
            }
            run(&mut s, "edit.undo", json!({}));
            assert_eq!(*table(&s.doc), before);
        }
    }
}

#[test]
fn a_style_replaces_the_lines_and_backgrounds_and_nothing_else() {
    let mut s = sample();
    run(&mut s, "table.selectRow", json!({}));
    run(&mut s, "table.shading", json!({"color":"202020"}));
    run(&mut s, "format.color", json!({"color":"FFFFFF"}));
    run(&mut s, "format.italic", json!({}));
    run(
        &mut s,
        "table.borders",
        json!({"kind":"all","width":3.0,"color":"FF0000"}),
    );
    run(&mut s, "table.cellMargins", json!({"top":5.0}));
    let before = table(&s.doc).clone();
    styles::apply(&mut s, &Choice::Design(design("List Table 1 Light"), 0)).unwrap();
    let after = table(&s.doc);
    assert!(after.props.borders.is_none());
    let (was, is) = (&before.rows[0].cells[0], &after.rows[0].cells[0]);
    assert!(was.props.shading.is_some() && is.props.shading.is_none());
    assert_eq!(after.props.cell_margins, before.props.cell_margins);
    assert_eq!(
        (&after.grid, is.props.width),
        (&before.grid, was.props.width)
    );
    // White letters would vanish without the dark background behind them.
    let run_of =
        |cell: &wordcraft_doc::Cell| cell.blocks[0].as_para().unwrap().runs[0].props.clone();
    assert_eq!(run_of(was).color, Some(TextColor::Rgb(Rgb::WHITE)));
    assert_eq!(run_of(is).color, None);
    assert_eq!(run_of(is).italic, Some(true));
    // On a dark header they can stay.
    run(&mut s, "edit.undo", json!({}));
    styles::apply(&mut s, &Choice::Design(design("Grid Table 4"), 0)).unwrap();
    assert_eq!(
        run_of(&table(&s.doc).rows[0].cells[0]).color,
        Some(TextColor::Rgb(Rgb::WHITE))
    );
}

#[test]
fn the_parts_that_stand_out_follow_their_switches() {
    let mut s = sample();
    styles::apply(&mut s, &Choice::Design(design("Grid Table 4"), 1)).unwrap();
    assert_eq!(
        styles::parts(&s),
        Some([true, false, true, true, false, false])
    );
    for (i, part) in PARTS.into_iter().enumerate() {
        let on = !styles::parts(&s).unwrap()[i];
        let depth = s.undo_depth();
        styles::set_part(&mut s, part, on).unwrap();
        assert_eq!(s.undo_depth(), depth + 1);
        assert_eq!(styles::parts(&s).unwrap()[i], on);
    }
    assert_eq!(styles::parts(&reopened_session(&mut s)), styles::parts(&s));
}

fn reopened_session(s: &mut Session) -> Session {
    let mut out = Session::new(reopened(s));
    let table = wordcraft_gnome::navigation::elements(&out.doc);
    let table = table.iter().find(|e| e.table.is_some()).unwrap().clone();
    wordcraft_gnome::navigation::activate_element(&mut out, &table).unwrap();
    out
}

#[test]
fn a_table_that_marks_no_part_still_shows_a_style() {
    let mut s = sample();
    run(
        &mut s,
        "table.look",
        json!({"headerRow":false,"bandedRows":false,"firstColumn":false}),
    );
    let choice = Choice::Design(design("Grid Table 4"), 2);
    styles::apply(&mut s, &choice).unwrap();
    assert!(table(&s.doc).props.look.header_row);
    // With a style that has parts, having none is a choice.
    for part in ["headerRow", "bandedRows", "firstColumn"] {
        styles::set_part(&mut s, part, false).unwrap();
    }
    styles::apply(&mut s, &Choice::Design(design("Grid Table 2"), 2)).unwrap();
    assert_eq!(styles::parts(&s), Some([false; 6]));
}

#[test]
fn the_document_keeps_its_own_styles_and_definitions() {
    let mut s = sample();
    assert!(
        styles::of_document(&s.doc).is_empty(),
        "samples of the engine are not shown"
    );
    run(
        &mut s,
        "table.newStyle",
        json!({"name":"Mine","headerRow":{"fill":"FF00FF"}}),
    );
    let mine = Choice::Style("Mine".into());
    assert_eq!(styles::current(&s), Some(mine.clone()));
    assert_eq!(styles::sample(&s, &mine)[0].fill, Some(Rgb(255, 0, 255)));
    let other = Choice::Design(design("Table Grid"), 0);
    styles::apply(&mut s, &other).unwrap();
    assert_eq!(
        styles::of_document(&s.doc),
        [("Mine".to_string(), "Mine".to_string())]
    );
    styles::apply(&mut s, &mine).unwrap();
    assert_eq!(styles::current(&s), Some(mine));
    // A file's own version of one of Word's designs is the one used.
    let name = DESIGNS[design("Grid Table 2")].name(3);
    run(
        &mut s,
        "table.newStyle",
        json!({"name":name,"headerRow":{"fill":"00FF00"}}),
    );
    let count = s.doc.styles.styles.len();
    let choice = Choice::Design(design("Grid Table 2"), 3);
    assert_eq!(styles::sample(&s, &choice)[0].fill, Some(Rgb(0, 255, 0)));
    styles::apply(&mut s, &choice).unwrap();
    assert_eq!(s.doc.styles.styles.len(), count);
}

#[test]
fn colors_come_from_the_theme_and_protection_is_respected() {
    let mut s = sample();
    s.doc.settings.theme_colors = wordcraft_doc::THEME_COLORS.to_vec();
    s.doc.settings.theme_colors[4] = Rgb(1, 2, 3);
    styles::apply(&mut s, &Choice::Design(design("Grid Table 4"), 1)).unwrap();
    let id = table(&s.doc).props.style.clone().unwrap();
    let style = s.doc.styles.get(&id).unwrap();
    assert_eq!(style.kind, StyleKind::Table);
    assert_eq!(
        style.table_part(TablePart::FirstRow).fill,
        Some(Rgb(1, 2, 3))
    );
    let mut outside = Session::new(Document::new());
    assert!(styles::apply(&mut outside, &Choice::Design(0, 0)).is_err());
    assert_eq!(styles::current(&outside), None);
}

#[test]
fn a_style_of_ones_own_starts_from_a_design_and_changes_every_table_that_has_it() {
    let mut s = sample();
    styles::apply(&mut s, &Choice::Design(design("Grid Table 4"), 2)).unwrap();
    let word = s.doc.styles.styles.len();
    let mut draft = Draft::new(&s).unwrap();
    assert!(!draft.existing);
    for name in [
        "",
        "  ",
        "Table Grid",
        "Grid Table 2 Accent 1",
        "normal table",
    ] {
        assert!(draft.refused(name).is_some(), "{name}");
    }
    draft.set_fill(TablePart::FirstRow, Some(Rgb(9, 8, 7)));
    draft.set_bold(TablePart::FirstCol, false);
    draft.set_italic(TablePart::LastRow, true);
    let (kind, mut line) = draft.lines(TablePart::WholeTable);
    assert_eq!(kind, Lines::All);
    line.width = 2.0;
    for kind in [Lines::None, Lines::All, Lines::Outside, Lines::Rows] {
        draft.set_lines(TablePart::WholeTable, kind, line);
        assert_eq!(draft.lines(TablePart::WholeTable).0, kind);
    }
    let depth = s.undo_depth();
    draft.save(&mut s, " Garden ").unwrap();
    assert_eq!(s.undo_depth(), depth + 1);
    assert_eq!(s.doc.styles.styles.len(), word + 1);
    let id = table(&s.doc).props.style.clone().unwrap();
    assert_eq!(
        styles::of_document(&s.doc),
        [(id.clone(), "Garden".to_string())]
    );
    assert_eq!(
        styles::sample(&s, &Choice::Style(id.clone())),
        draft.sample()
    );

    // What was chosen is what a saved file has.
    let doc = reopened(&mut s);
    let kept = doc.styles.get(&id).unwrap();
    assert!(!kept.builtin);
    assert_eq!(
        kept.table_part(TablePart::FirstRow).fill,
        Some(Rgb(9, 8, 7))
    );
    assert_eq!(kept.table_part(TablePart::FirstCol).chr.bold, Some(false));
    assert_eq!(kept.table_part(TablePart::LastRow).chr.italic, Some(true));

    // Changing it changes its tables, and deleting it leaves them with the plain grid.
    let mut again = Draft::new(&s).unwrap();
    assert!(again.existing && again.refused("Garden").is_none());
    again.set_fill(TablePart::FirstRow, None);
    again.save(&mut s, "Orchard").unwrap();
    assert_eq!(styles::of_document(&s.doc), [(id, "Orchard".to_string())]);
    assert_eq!(s.doc.styles.styles.len(), word + 1);
    again.delete(&mut s).unwrap();
    assert!(styles::of_document(&s.doc).is_empty());
    assert_eq!(
        styles::current(&s),
        Some(Choice::Design(design("Table Grid"), 0))
    );
}

#[test]
fn an_odt_file_keeps_how_the_table_looks() {
    let mut s = sample();
    let choice = Choice::Design(design("Grid Table 4"), 1);
    styles::apply(&mut s, &choice).unwrap();
    let path = std::env::temp_dir().join(format!("leaf-style-{}.odt", std::process::id()));
    saving::save(&mut s, &path).unwrap();
    let doc = wordcraft_gnome::open_document(&path).unwrap().doc;
    let mut content = String::new();
    let mut package = zip::ZipArchive::new(std::fs::File::open(&path).unwrap()).unwrap();
    package
        .by_name("content.xml")
        .unwrap()
        .read_to_string(&mut content)
        .unwrap();
    std::fs::remove_file(path).unwrap();
    // Leaf finds the style again, and other programs the color of each cell.
    assert_eq!(table(&doc).props, table(&s.doc).props);
    let fills: Vec<_> = styles::sample(&s, &choice)
        .iter()
        .filter_map(|cell| cell.fill)
        .collect();
    assert!(fills.len() > 1);
    for Rgb(r, g, b) in fills {
        assert!(content.contains(&format!("fo:background-color=\"#{r:02x}{g:02x}{b:02x}\"")));
    }
}
