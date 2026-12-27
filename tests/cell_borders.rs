use serde_json::{Value, json};
use wordcraft_doc::{
    Document, Table,
    props::{BorderStyle, VMerge},
};
use wordcraft_engine::{Session, layout::cell_borders};
use wordcraft_gnome::{
    cell_borders::{change, repeat, state},
    selection, tables,
};

fn run(s: &mut Session, cmd: &str, args: Value) {
    s.run(cmd, &args).unwrap_or_else(|e| panic!("{cmd}: {e}"));
}
/// A 3 × 3 table without lines and the caret in its first cell.
fn bare() -> Session {
    let mut s = Session::new(Document::new());
    run(&mut s, "insert.table", json!({"rows":3,"cols":3}));
    run(&mut s, "table.borders", json!({"kind":"none"}));
    s
}
fn table(s: &Session) -> &Table {
    s.doc.body.iter().find_map(|b| b.as_table()).unwrap()
}
/// Top, left, bottom, right.
fn drawn(s: &Session, r: usize, c: usize) -> [bool; 4] {
    let b = cell_borders(&s.doc, table(s), r, c);
    [b.top, b.left, b.bottom, b.right].map(|b| b.is_some_and(|b| b.is_visible()))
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
fn place(s: &mut Session, whole: bool, kind: &str) {
    let line = json!({"style":"single","width":0.5});
    change(s, whole, Some(kind), None, &line).unwrap();
}

#[test]
fn placing_a_side_twice_keeps_it_and_leaves_the_rest_alone() {
    let mut s = bare();
    run(&mut s, "table.shading", json!({"color":"DDEEFF"}));
    select(&mut s, (0, 0), (1, 1));
    let depth = s.undo_depth();
    let before = s.doc.clone();
    for _ in 0..3 {
        place(&mut s, false, "bottom");
        assert!(drawn(&s, 1, 0)[2] && drawn(&s, 1, 1)[2]);
        assert_eq!(drawn(&s, 0, 0), [false; 4]);
        assert!(!drawn(&s, 1, 2)[2], "outside the selection");
    }
    assert!(table(&s).rows[0].cells[0].props.shading.is_some());
    assert_eq!(tables::selected_cells(&s), 4, "the cells stay selected");
    while s.undo_depth() > depth {
        run(&mut s, "edit.undo", json!({}));
    }
    assert_eq!(s.doc, before);
}

#[test]
fn inside_lines_between_rows_and_between_columns_are_separate() {
    for (kind, other, sides) in [
        ("insideH", "insideV", [0, 2]),
        ("insideV", "insideH", [1, 3]),
    ] {
        let mut s = bare();
        select(&mut s, (0, 0), (1, 1));
        let (depth, before) = (s.undo_depth(), s.doc.clone());
        for _ in 0..2 {
            place(&mut s, false, kind);
            let v = state(&s, false).unwrap();
            assert_eq!(v["edges"][kind], true, "{kind}");
            for edge in [other, "top", "bottom", "left", "right"] {
                assert_eq!(v["edges"][edge], false, "{kind}: {edge}");
            }
        }
        let first = drawn(&s, 0, 0);
        let last = drawn(&s, 1, 1);
        assert!(first[sides[1]] && last[sides[0]], "both faces of the line");
        assert_eq!(first.iter().chain(&last).filter(|on| **on).count(), 2);
        assert_eq!(drawn(&s, 2, 2), [false; 4]);
        while s.undo_depth() > depth {
            run(&mut s, "edit.undo", json!({}));
        }
        assert_eq!(s.doc, before, "{kind}");
        // The rest of an existing design stays as it was.
        place(&mut s, false, "outside");
        change(
            &mut s,
            false,
            Some(kind),
            None,
            &json!({"style":"dotted","width":2.0}),
        )
        .unwrap();
        let v = state(&s, false).unwrap();
        assert_eq!(
            (&v["edges"]["top"], &v["style"]),
            (&json!(true), &Value::Null)
        );
        assert_eq!(v["edges"][other], false);
        // One cell has nothing inside.
        select(&mut s, (2, 2), (2, 2));
        let before = s.doc.clone();
        place(&mut s, false, kind);
        assert_eq!(s.doc, before);
    }
}

#[test]
fn inside_lines_go_around_merged_cells() {
    let mut s = bare();
    select(&mut s, (0, 0), (1, 0));
    run(&mut s, "table.merge", json!({}));
    place(&mut s, true, "insideH");
    assert!(
        !drawn(&s, 0, 0)[2] && !drawn(&s, 1, 0)[0],
        "within the cell"
    );
    assert!(drawn(&s, 1, 0)[2] && drawn(&s, 2, 0)[0]);
    assert!(drawn(&s, 0, 1)[2] && !drawn(&s, 0, 1)[1]);
    let v = state(&s, true).unwrap();
    assert_eq!(
        (&v["edges"]["insideH"], &v["edges"]["insideV"]),
        (&json!(true), &json!(false))
    );
}

#[test]
fn one_placement_is_one_undo_step() {
    let mut s = bare();
    select(&mut s, (0, 0), (1, 1));
    for kind in ["top", "all", "none", "outside", "inside"] {
        let (depth, before) = (s.undo_depth(), s.doc.clone());
        place(&mut s, false, kind);
        assert_eq!(s.undo_depth(), depth + 1, "{kind}");
        run(&mut s, "edit.undo", json!({}));
        assert_eq!(s.doc, before, "{kind}");
        run(&mut s, "edit.redo", json!({}));
        select(&mut s, (0, 0), (1, 1));
    }
    let (depth, rev) = (s.undo_depth(), s.rev());
    place(&mut s, false, "inside");
    assert_eq!((s.undo_depth(), s.rev()), (depth, rev), "nothing to change");
}

#[test]
fn a_protected_document_refuses_both_kinds_of_edit() {
    for styles_only in [false, true] {
        let mut s = bare();
        place(&mut s, true, "all");
        s.doc.settings.protection = Some("readOnly".into());
        if styles_only {
            s.doc.settings.protection = Some("trackedChanges".into());
            s.doc.settings.protect_formatting = true;
        }
        let before = s.doc.clone();
        let line = json!({"style":"single","width":2.0});
        assert!(change(&mut s, true, Some("none"), None, &line).is_err());
        assert!(change(&mut s, false, None, Some(("width", json!(2.0))), &line).is_err());
        assert_eq!(s.doc, before);
    }
}

#[test]
fn the_caret_targets_its_cell_and_the_whole_table_keeps_the_selection() {
    let mut s = bare();
    select(&mut s, (1, 1), (1, 1));
    let caret = s.sel.clone();
    place(&mut s, false, "all");
    assert_eq!(s.sel, caret);
    assert_eq!(drawn(&s, 1, 1), [true; 4]);
    assert_eq!(drawn(&s, 0, 0), [false; 4]);
    place(&mut s, true, "outside");
    assert_eq!(s.sel, caret);
    assert_eq!(drawn(&s, 0, 0), [true, true, false, false]);
    assert_eq!(drawn(&s, 1, 1), [true; 4], "Outside keeps the inner lines");
    select(&mut s, (0, 0), (2, 0));
    assert_eq!(tables::selected_cells(&s), 3);
    place(&mut s, true, "none");
    assert_eq!(tables::selected_cells(&s), 3, "the column stays selected");
    assert!((0..3).all(|r| (0..3).all(|c| drawn(&s, r, c) == [false; 4])));
}

#[test]
fn a_property_changes_only_the_lines_already_there() {
    let mut s = bare();
    select(&mut s, (1, 0), (1, 2));
    let line = json!({"style":"double","width":3.0,"color":"FF0000"});
    change(&mut s, false, Some("top"), None, &line).unwrap();
    let line = json!({"style":"single","width":1.0,"color":"0000FF"});
    change(&mut s, false, Some("bottom"), None, &line).unwrap();
    let depth = s.undo_depth();
    change(
        &mut s,
        false,
        None,
        Some(("color", json!("00AA00"))),
        &json!({}),
    )
    .unwrap();
    assert_eq!(s.undo_depth(), depth + 1);
    let b = cell_borders(&s.doc, table(&s), 1, 1);
    let (top, bottom) = (b.top.unwrap(), b.bottom.unwrap());
    assert_eq!((top.style, top.width), (BorderStyle::Double, 3.0));
    assert_eq!((bottom.style, bottom.width), (BorderStyle::Single, 1.0));
    assert_eq!(top.color.unwrap().hex(), "00AA00");
    assert_eq!(bottom.color.unwrap().hex(), "00AA00");
    assert_eq!(drawn(&s, 1, 1), [true, false, true, false]);
    // Both cells sharing the line agree, so the old colour cannot show through.
    let above = cell_borders(&s.doc, table(&s), 0, 1).bottom.unwrap();
    assert_eq!(above, top);
    let depth = s.undo_depth();
    select(&mut s, (0, 0), (0, 0));
    run(&mut s, "table.borders", json!({"kind":"none"}));
    let before = s.doc.clone();
    change(&mut s, false, None, Some(("width", json!(4.0))), &json!({})).unwrap();
    assert_eq!(s.doc, before, "no lines, nothing to change");
    assert_eq!(s.undo_depth(), depth + 1);
    for (key, bad) in [
        ("width", json!(40.0)),
        ("style", json!("nil")),
        ("color", json!("red")),
        ("space", json!(1)),
    ] {
        assert!(change(&mut s, false, None, Some((key, bad)), &json!({})).is_err());
    }
}

#[test]
fn state_tells_present_absent_and_mixed_sides_apart() {
    let mut s = bare();
    select(&mut s, (0, 0), (1, 1));
    let empty = state(&s, false).unwrap();
    assert_eq!(empty["any"], false);
    assert_eq!(empty["edges"]["insideH"], false);
    place(&mut s, false, "outside");
    let rev = s.rev();
    let v = state(&s, false).unwrap();
    assert_eq!(s.rev(), rev);
    for side in ["top", "left", "bottom", "right"] {
        assert_eq!(v["edges"][side], true, "{side}");
    }
    assert_eq!(v["edges"]["insideV"], false);
    assert_eq!((&v["style"], &v["width"]), (&json!("single"), &json!(0.5)));
    assert_eq!(v["color"], "auto");
    let all = state(&s, true).unwrap();
    assert_eq!(all["edges"]["top"], Value::Null, "only part of the edge");
    assert_eq!(all["edges"]["right"], false);
    let line = json!({"style":"dashed","width":2.0,"color":"FF0000"});
    change(&mut s, false, Some("top"), None, &line).unwrap();
    let v = state(&s, false).unwrap();
    assert!(v["style"].is_null() && v["width"].is_null() && v["color"].is_null());
    select(&mut s, (2, 2), (2, 2));
    let one = state(&s, false).unwrap();
    assert!(one["edges"].get("insideH").is_none());
}

#[test]
fn a_vertically_merged_cell_is_one_cell() {
    let mut s = bare();
    let path = s.sel.focus.path.cell().unwrap().0;
    let t = s.doc.table_mut(s.sel.focus.story, &path).unwrap();
    t.rows[0].cells[0].props.vmerge = VMerge::Restart;
    t.rows[1].cells[0].props.vmerge = VMerge::Continue;
    select(&mut s, (0, 0), (0, 0));
    place(&mut s, false, "outside");
    let v = state(&s, false).unwrap();
    for side in ["top", "left", "bottom", "right"] {
        assert_eq!(v["edges"][side], true, "{side}");
    }
    assert!(drawn(&s, 1, 0)[2]);
    change(&mut s, false, None, Some(("width", json!(2.0))), &json!({})).unwrap();
    let bottom = cell_borders(&s.doc, table(&s), 1, 0).bottom.unwrap();
    assert_eq!(bottom.width, 2.0);
}

#[test]
fn cell_borders_and_table_margins_survive_docx_and_odt() {
    for ext in ["docx", "odt"] {
        let mut s = bare();
        run(&mut s, "text.insert", json!({"text":"Celda á ñ"}));
        select(&mut s, (0, 0), (0, 1));
        let line = json!({"style":"dashed","width":2.0,"color":"225588"});
        change(&mut s, false, Some("outside"), None, &line).unwrap();
        run(
            &mut s,
            "table.cellMargins",
            json!({"top":10.0,"left":20.0,"bottom":6.0,"right":14.0}),
        );
        assert_eq!(tables::default_margins(&s), Some([10.0, 20.0, 6.0, 14.0]));
        let path = std::env::temp_dir().join(format!("leaf-cells-{}.{ext}", std::process::id()));
        wordcraft_engine::io::save_path(&path, &s.doc).unwrap();
        let reopened = wordcraft_gnome::open_document(&path).unwrap();
        std::fs::remove_file(path).unwrap();
        assert_eq!(drawn(&reopened, 0, 0), [true, true, true, false], "{ext}");
        assert_eq!(drawn(&reopened, 0, 1), [true, false, true, true], "{ext}");
        assert_eq!(drawn(&reopened, 2, 2), [false; 4], "{ext}");
        let top = cell_borders(&reopened.doc, table(&reopened), 0, 0)
            .top
            .unwrap();
        assert_eq!(top.style, BorderStyle::Dashed, "{ext}");
        assert!((top.width - 2.0).abs() < 0.1, "{ext}: {}", top.width);
        assert_eq!(top.color.unwrap().hex(), "225588", "{ext}");
        let margins = wordcraft_engine::layout::cell_margins(&reopened.doc, table(&reopened), 1, 1);
        for (got, want) in margins.into_iter().zip([10.0, 20.0, 6.0, 14.0]) {
            assert!((got - want).abs() < 0.1, "{ext}: {margins:?}");
        }
    }
}

#[test]
fn a_remembered_choice_repeats_on_cells_in_one_step() {
    let mut s = bare();
    select(&mut s, (0, 0), (1, 1));
    let depth = s.undo_depth();
    let chosen = json!({"kind":"inside","style":"dotted","width":1.5,"color":"FF0000"});
    repeat(&mut s, &chosen, &Value::Null).unwrap();
    assert_eq!(s.undo_depth(), depth + 1);
    let v = state(&s, false).unwrap();
    assert_eq!(
        (&v["edges"]["insideH"], &v["edges"]["top"]),
        (&json!(true), &json!(false))
    );
    // Only properties were chosen: no side appears.
    let chosen = json!({"width":3.0,"color":"00FF00"});
    let edges = v["edges"].clone();
    repeat(&mut s, &chosen, &Value::Null).unwrap();
    assert_eq!(s.undo_depth(), depth + 2);
    let v = state(&s, false).unwrap();
    assert_eq!((&v["width"], &v["color"]), (&json!(3.0), &json!("00FF00")));
    assert_eq!((&v["edges"], &v["style"]), (&edges, &json!("dotted")));
    // Borders remembered from a paragraph.
    let line = json!({"style":"double","width":2.0,"color":[0, 0, 255],"space":1.0});
    let paragraph = json!({"top":line,"bottom":line});
    repeat(&mut s, &Value::Null, &paragraph).unwrap();
    assert_eq!(s.undo_depth(), depth + 3);
    assert_eq!(drawn(&s, 0, 0)[..2], [true, false]);
    assert!(drawn(&s, 1, 1)[2] && !drawn(&s, 1, 1)[3]);
    repeat(&mut s, &Value::Null, &json!({})).unwrap();
    assert_eq!(state(&s, false).unwrap()["any"], false);
}
