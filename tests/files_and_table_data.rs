//! Renaming a file, inserting another document, sorting, calculating and converting tables.
use serde_json::json;
use std::path::PathBuf;
use wordcraft_doc::{Document, StoryRef};
use wordcraft_engine::Session;
use wordcraft_gnome::{
    save_name,
    table_data::{self, Calculation},
    tables,
};

fn folder(name: &str) -> PathBuf {
    let folder = std::env::temp_dir().join(format!("leaf-files-{name}-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    folder
}
fn body(s: &Session) -> String {
    s.doc.plain_text(StoryRef::Body)
}
fn table(lines: &str) -> Session {
    let mut s = Session::new(Document::from_text(lines));
    s.run("select.all", &json!({})).unwrap();
    table_data::from_text(&mut s).unwrap();
    assert!(tables::in_table(&s));
    s
}
fn cells(s: &Session) -> Vec<Vec<String>> {
    let (path, _, _) = s.sel.focus.path.cell().unwrap();
    let table = s.doc.table(StoryRef::Body, &path).unwrap();
    let text = |cell: &wordcraft_doc::table::Cell| {
        let paragraphs = cell.blocks.iter().filter_map(|b| b.as_para());
        paragraphs.map(|p| p.plain_text()).collect::<String>()
    };
    let rows = table.rows.iter();
    rows.map(|row| row.cells.iter().map(text).collect())
        .collect()
}

#[test]
fn renaming_keeps_the_extension_and_never_replaces_a_file() {
    let folder = folder("rename");
    let path = folder.join("first.docx");
    std::fs::write(&path, "one").unwrap();
    std::fs::write(folder.join("taken.docx"), "two").unwrap();
    for name in ["", "  ", ".hidden", "a/b", "taken", "taken.docx"] {
        assert!(save_name::rename(&path, name).is_err(), "{name}");
    }
    assert_eq!(std::fs::read(&path).unwrap(), b"one");
    assert_eq!(save_name::rename(&path, "first"), Ok(path.clone()));
    let renamed = save_name::rename(&path, " Año 1.5 ").unwrap();
    assert_eq!(renamed, folder.join("Año 1.5.docx"));
    assert_eq!(std::fs::read(&renamed).unwrap(), b"one");
    assert!(!path.exists());
    let again = save_name::rename(&renamed, "last.DOCX").unwrap();
    assert_eq!(again, folder.join("last.docx"));
    // The document portal exposes a single file, which a rename could lose.
    for path in [
        "/run/user/1000/doc/ab12/a.docx",
        "/run/flatpak/doc/ab12/a.docx",
    ] {
        let error = save_name::rename(path.as_ref(), "b").unwrap_err();
        assert!(error.contains("Save As"), "{error}");
    }
    std::fs::remove_dir_all(folder).unwrap();
}

#[test]
fn another_document_is_inserted_with_its_tables_in_one_undo_step() {
    let folder = folder("insert");
    let path = folder.join("other.docx");
    let mut other = table("a\tb\nc\td");
    wordcraft_gnome::saving::save(&mut other, &path).unwrap();
    let mut s = Session::new(Document::from_text("start"));
    s.run("insert.textFromFile", &json!({"path": path}))
        .unwrap();
    assert!(body(&s).contains("start") && body(&s).contains('d'));
    let blocks = s.doc.body.clone();
    assert!(blocks.iter().any(|b| b.as_table().is_some()));
    s.run("edit.undo", &json!({})).unwrap();
    assert_eq!(body(&s), "start");
    std::fs::remove_dir_all(folder).unwrap();
}

#[test]
fn text_becomes_a_table_with_the_columns_it_has() {
    assert_eq!(cells(&table("a\tb\nc\td")), [["a", "b"], ["c", "d"]]);
    assert_eq!(cells(&table("a;1,5\nb;2,5")), [["a", "1,5"], ["b", "2,5"]]);
    assert_eq!(cells(&table("a,1\nb,2")), [["a", "1"], ["b", "2"]]);
    // Commas in prose do not make columns.
    assert_eq!(
        cells(&table("Yes, we can, too.\nNo, never.")),
        [["Yes, we can, too."], ["No, never."]]
    );
    let mut s = Session::new(Document::from_text("a\tb"));
    assert!(table_data::from_text(&mut s).is_err());
}

#[test]
fn a_table_becomes_text_and_undo_brings_it_back() {
    let mut s = table("a\tb\nc\td");
    table_data::to_text(&mut s).unwrap();
    assert!(!tables::in_table(&s));
    assert!(body(&s).contains("a\tb\nc\td"), "{:?}", body(&s));
    s.run("edit.undo", &json!({})).unwrap();
    let blocks = s.doc.body.clone();
    assert!(blocks.iter().any(|b| b.as_table().is_some()));
}

#[test]
fn rows_are_sorted_by_a_column_below_the_header() {
    let mut s = table("Name\tAge\nZoe\t9\nÁlvaro\t10\nBea\t2");
    let target = table_data::sort_target(&s).unwrap();
    assert_eq!(target.columns, ["Name", "Age"]);
    assert!(target.header);
    assert!(
        !table_data::sort_target(&table("b\tc\na\td"))
            .unwrap()
            .header
    );
    let first = |s: &Session| -> Vec<String> { cells(s).iter().map(|r| r[0].clone()).collect() };
    table_data::sort(&mut s, 1, false, true).unwrap();
    assert_eq!(first(&s), ["Name", "Bea", "Zoe", "Álvaro"]);
    table_data::sort(&mut s, 1, true, true).unwrap();
    assert_eq!(first(&s), ["Name", "Álvaro", "Zoe", "Bea"]);
    table_data::sort(&mut s, 0, false, true).unwrap();
    assert_eq!(first(&s), ["Name", "Álvaro", "Bea", "Zoe"]);
}

#[test]
fn cells_calculate_and_can_be_recalculated() {
    let mut s = table("a\t2\nb\t4\nc\t9\nTotal\t");
    for _ in 0..7 {
        tables::navigate(&mut s, false, false).unwrap();
    }
    let last = |s: &Session| cells(s)[3][1].clone();
    for (calculation, expected) in [
        (Calculation::Sum, "15"),
        (Calculation::Average, "5"),
        (Calculation::Count, "3"),
        (Calculation::Maximum, "9"),
        (Calculation::Minimum, "2"),
    ] {
        table_data::calculate(&mut s, calculation).unwrap();
        // A second calculation replaces the first one.
        assert_eq!(last(&s), expected, "{calculation:?}");
    }
    s.run("edit.undo", &json!({})).unwrap();
    assert_eq!(last(&s), "9");
    let total = s.sel.clone();
    for _ in 0..2 {
        tables::navigate(&mut s, true, false).unwrap();
    }
    assert!(tables::in_table(&s));
    s.run("table.selectCell", &json!({})).unwrap();
    s.run("text.insert", &json!({"text": "20"})).unwrap();
    s.sel = total;
    wordcraft_gnome::references::update(&mut s).unwrap();
    assert_eq!(last(&s), "20");
    let mut empty = table("a\tb\nc\td");
    assert!(table_data::calculate(&mut empty, Calculation::Sum).is_ok());
}
