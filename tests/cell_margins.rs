//! Cell margins (#268), and the table tools that depend on the selected cells.
use serde_json::{Value, json};
use wordcraft_doc::{Document, Table};
use wordcraft_engine::{Session, layout::cell_margins};
use wordcraft_gnome::{cell_margins as margins, saving, selection, tables};

fn run(s: &mut Session, cmd: &str, args: Value) {
    s.run(cmd, &args).unwrap_or_else(|e| panic!("{cmd}: {e}"));
}
/// A 3 × 3 table with the caret in its first cell and margins of 1, 2, 3 and 4 points.
fn sample() -> Session {
    let mut s = Session::new(Document::new());
    run(&mut s, "insert.table", json!({"rows":3,"cols":3}));
    let sides = json!({"top":1.0,"left":2.0,"bottom":3.0,"right":4.0});
    run(&mut s, "table.cellMargins", sides);
    s
}
fn table(s: &Session) -> &Table {
    s.doc.body.iter().find_map(|b| b.as_table()).unwrap()
}
fn select(s: &mut Session, from: (u32, u32), to: (u32, u32)) {
    let at = |(r, c): (u32, u32)| {
        let mut p = s.sel.focus.clone();
        let depth = p.path.0.len();
        p.path.0[depth - 3] = r;
        p.path.0[depth - 2] = c;
        p.off = 0;
        p
    };
    let (a, b) = (at(from), at(to));
    selection::select_range(s, &a, &b).unwrap();
}
fn caret(s: &mut Session, r: u32, c: u32) {
    let mut p = s.sel.focus.clone();
    let depth = p.path.0.len();
    p.path.0[depth - 3] = r;
    p.path.0[depth - 2] = c;
    p.off = 0;
    selection::set_caret(s, &p, false).unwrap();
}
fn shown(s: &Session, r: usize, c: usize) -> [f32; 4] {
    cell_margins(&s.doc, table(s), r, c)
}

#[test]
fn the_table_and_its_cells_have_separate_margins() {
    let mut s = sample();
    select(&mut s, (0, 0), (0, 1));
    let depth = s.undo_depth();
    margins::set(&mut s, false, "top", 10.0).unwrap();
    assert_eq!(s.undo_depth(), depth + 1);
    assert_eq!(tables::selected_cells(&s), 2, "the cells stay selected");
    assert_eq!(shown(&s, 0, 0), [10.0, 2.0, 3.0, 4.0]);
    assert_eq!(shown(&s, 0, 1), [10.0, 2.0, 3.0, 4.0]);
    assert_eq!(shown(&s, 0, 2), [1.0, 2.0, 3.0, 4.0]);
    // Sides without their own value follow the table; the others do not.
    margins::set(&mut s, true, "top", 6.0).unwrap();
    margins::set(&mut s, true, "left", 7.0).unwrap();
    assert_eq!(shown(&s, 0, 0), [10.0, 7.0, 3.0, 4.0]);
    assert_eq!(shown(&s, 2, 2), [6.0, 7.0, 3.0, 4.0]);
    assert_eq!(margins::state(&s, true).unwrap()["own"], 2);
    // The caret alone means its cell.
    caret(&mut s, 0, 1);
    margins::inherit(&mut s, false).unwrap();
    assert_eq!(shown(&s, 0, 1), [6.0, 7.0, 3.0, 4.0]);
    assert_eq!(shown(&s, 0, 0)[0], 10.0);
    margins::inherit(&mut s, true).unwrap();
    assert_eq!(shown(&s, 0, 0), [6.0, 7.0, 3.0, 4.0]);
    assert_eq!(margins::state(&s, true).unwrap()["own"], 0);
    let after = s.doc.clone();
    while s.undo_depth() > depth {
        run(&mut s, "edit.undo", json!({}));
    }
    assert_eq!(s.doc, {
        let s = sample();
        s.doc
    });
    while s.doc != after {
        run(&mut s, "edit.redo", json!({}));
    }
}

#[test]
fn a_nested_table_is_edited_apart_from_the_one_around_it() {
    let mut s = sample();
    run(&mut s, "insert.table", json!({"rows":2,"cols":2}));
    assert_eq!(s.sel.focus.path.cell().unwrap().0.0.len(), 4);
    margins::set(&mut s, false, "top", 25.0).unwrap();
    assert_eq!(margins::state(&s, true).unwrap()["own"], 1);
    assert_eq!(margins::state(&s, false).unwrap()["top"], 25.0);
    assert_eq!(shown(&s, 0, 0), [1.0, 2.0, 3.0, 4.0]);
}

#[test]
fn differing_margins_are_reported_as_mixed() {
    let mut s = sample();
    margins::set(&mut s, false, "left", 9.0).unwrap();
    select(&mut s, (0, 0), (1, 1));
    let before = (s.doc.clone(), s.undo_depth());
    let v = margins::state(&s, false).unwrap();
    assert_eq!(
        (&v["left"], &v["top"], &v["own"]),
        (&Value::Null, &json!(1.0), &json!(1))
    );
    let v = margins::state(&s, true).unwrap();
    assert_eq!((&v["left"], &v["own"]), (&json!(2.0), &json!(1)));
    assert_eq!((s.doc.clone(), s.undo_depth()), before);
    for value in [-1.0, 145.0, f64::NAN] {
        assert!(margins::set(&mut s, false, "top", value).is_err());
    }
    assert!(margins::set(&mut s, false, "middle", 1.0).is_err());
    assert_eq!((s.doc.clone(), s.undo_depth()), before);
}

#[test]
fn imported_complete_margins_change_one_side_at_a_time() {
    let mut s = sample();
    let path = s.sel.focus.path.cell().unwrap().0;
    let t = s.doc.table_mut(s.sel.focus.story, &path).unwrap();
    t.rows[0].cells[0].props.margins = Some([5.0, 6.0, 7.0, 8.0]);
    margins::set(&mut s, false, "right", 20.0).unwrap();
    assert_eq!(shown(&s, 0, 0), [5.0, 6.0, 7.0, 20.0]);
}

#[test]
fn cell_margins_survive_docx_and_odt() {
    for ext in ["docx", "odt"] {
        let mut s = sample();
        margins::set(&mut s, false, "left", 20.0).unwrap();
        caret(&mut s, 1, 1);
        for (side, value) in margins::SIDES.into_iter().zip([10.0, 11.0, 12.0, 13.0]) {
            margins::set(&mut s, false, side, value).unwrap();
        }
        let path = std::env::temp_dir().join(format!("leaf-margins-{}.{ext}", std::process::id()));
        wordcraft_engine::io::save_path(&path, &s.doc).unwrap();
        let mut reopened = wordcraft_gnome::open_document(&path).unwrap();
        std::fs::remove_file(path).unwrap();
        for (r, c) in [(0, 0), (1, 1), (2, 2)] {
            for (got, want) in shown(&reopened, r, c).into_iter().zip(shown(&s, r, c)) {
                assert!((got - want).abs() < 0.1, "{ext} {r},{c}: {got} {want}");
            }
        }
        if ext == "docx" {
            // Only the edited side was written: the rest still follow the table.
            let first = wordcraft_gnome::navigation::elements(&reopened.doc);
            let first = first.iter().find(|e| e.table.is_some()).unwrap();
            wordcraft_gnome::navigation::activate_element(&mut reopened, first).unwrap();
            margins::set(&mut reopened, true, "top", 30.0).unwrap();
            assert_eq!(shown(&reopened, 0, 0)[0], 30.0);
            assert_eq!(shown(&reopened, 1, 1)[0], 10.0);
        }
    }
}

#[test]
fn a_style_only_document_refuses_and_track_changes_records_it() {
    let mut s = sample();
    run(&mut s, "review.trackChanges", json!({"value":true}));
    run(
        &mut s,
        "review.trackingOptions",
        json!({"trackFormatting":true}),
    );
    margins::set(&mut s, false, "top", 10.0).unwrap();
    assert!(table(&s).rows[0].cells[0].props.fmt_change.is_some());
    run(&mut s, "review.rejectAll", json!({}));
    assert_eq!(shown(&s, 0, 0), [1.0, 2.0, 3.0, 4.0]);
    let mut s = sample();
    s.doc.settings.protection = Some("trackedChanges".into());
    s.doc.settings.protect_formatting = true;
    let before = s.doc.clone();
    assert!(margins::set(&mut s, false, "top", 10.0).is_err());
    assert!(margins::inherit(&mut s, true).is_err());
    assert_eq!(s.doc, before);
}

#[test]
fn merge_needs_a_rectangle_that_cuts_no_merged_cell() {
    let mut s = sample();
    assert!(!tables::can_merge(&s), "one cell");
    select(&mut s, (0, 0), (1, 1));
    assert!(tables::can_merge(&s));
    run(&mut s, "table.merge", json!({}));
    caret(&mut s, 0, 0);
    assert!(!tables::can_merge(&s), "already one cell");
    // The merged cell with the ones beside it, then a block that would cut it.
    select(&mut s, (0, 0), (1, 1));
    assert!(tables::can_merge(&s));
    select(&mut s, (1, 0), (2, 0));
    let covered = wordcraft_engine::cmd::table::selected_cells(&s);
    assert_eq!(tables::can_merge(&s), covered.iter().any(|&(r, _)| r == 0));
}

#[test]
fn a_cell_is_deleted_or_emptied_apart_from_the_table() {
    let mut s = sample();
    run(&mut s, "text.insert", json!({"text":"uno"}));
    caret(&mut s, 0, 1);
    run(&mut s, "text.insert", json!({"text":"dos"}));
    let text = |s: &Session, r: usize, c: usize| {
        let cell = &table(s).rows[r].cells[c];
        cell.blocks[0].as_para().unwrap().text.to_string()
    };
    caret(&mut s, 0, 0);
    let depth = s.undo_depth();
    tables::clear_contents(&mut s).unwrap();
    assert_eq!(s.undo_depth(), depth + 1);
    assert_eq!(
        (text(&s, 0, 0), text(&s, 0, 1)),
        (String::new(), "dos".into())
    );
    assert_eq!(table(&s).rows[0].cells.len(), 3);
    assert!(tables::can_delete_cell(&s));
    run(&mut s, "table.deleteCells", json!({}));
    assert_eq!(
        (table(&s).rows[0].cells.len(), table(&s).rows[1].cells.len()),
        (2, 3)
    );
    assert_eq!(text(&s, 0, 0), "dos", "the rest of the row moves left");
    run(&mut s, "edit.undo", json!({}));
    run(&mut s, "edit.undo", json!({}));
    assert_eq!(
        (text(&s, 0, 0), text(&s, 0, 1)),
        ("uno".into(), "dos".into())
    );
    select(&mut s, (0, 0), (0, 1));
    assert!(
        !tables::can_delete_cell(&s),
        "the engine would delete just one"
    );
    tables::clear_contents(&mut s).unwrap();
    assert_eq!((text(&s, 0, 0), text(&s, 0, 1)), Default::default());
    let mut s = Session::new(Document::new());
    run(&mut s, "insert.table", json!({"rows":2,"cols":1}));
    assert!(!tables::can_delete_cell(&s), "the last cell of a row");
}

#[test]
fn the_description_is_kept_in_docx_and_odt_warns() {
    let mut s = sample();
    let odt = std::path::Path::new("tabla.odt");
    assert_eq!(tables::description(&s).as_deref(), Some(""));
    assert!(saving::format_preservation_error(&s, odt).is_none());
    run(&mut s, "table.altText", json!({"text":"Ventas por región"}));
    assert_eq!(
        tables::description(&s).as_deref(),
        Some("Ventas por región")
    );
    assert!(table(&s).props.caption.is_none(), "apart from the caption");
    assert!(saving::requires_docx(&s));
    assert!(saving::format_preservation_error(&s, odt).is_some());
    let path = std::env::temp_dir().join(format!("leaf-table-{}.docx", std::process::id()));
    wordcraft_engine::io::save_path(&path, &s.doc).unwrap();
    let reopened = wordcraft_gnome::open_document(&path).unwrap();
    std::fs::remove_file(path).unwrap();
    assert_eq!(
        table(&reopened).props.description,
        table(&s).props.description
    );
    run(&mut s, "table.altText", json!({"text":""}));
    assert!(!saving::requires_docx(&s));
}
