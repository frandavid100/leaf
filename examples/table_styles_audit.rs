//! Give a table style to the tables of real documents, save and reopen them, and report
//! anything else that changed. Usage: table_styles_audit FILE... (one JSON line each).
use std::{path::Path, time::Instant};
use wordcraft_doc::{Block, Blocks, Document, Table};
use wordcraft_engine::Session;
use wordcraft_gnome::{
    navigation, open_document, saving,
    table_styles::{self as styles, COLORS, Choice, DESIGNS},
};

/// Leave out what a style is meant to replace.
fn plain(table: &mut Table) {
    (table.props.style, table.props.borders) = (None, None);
    (table.props.shading, table.props.look) = (None, Default::default());
    // With changes tracked, the old formatting is kept beside the new one.
    table.props.fmt_change = None;
    for row in &mut table.rows {
        if let Some(own) = &mut row.props.exceptions {
            (own.borders, own.shading) = (None, None);
        }
        for cell in &mut row.cells {
            let props = &mut cell.props;
            (props.borders, props.shading, props.no_shading) = (None, None, None);
            (props.fmt_change, props.laid) = (None, None);
            for block in &mut cell.blocks {
                match std::sync::Arc::make_mut(block) {
                    Block::Table(table) => plain(table),
                    Block::Para(p) => {
                        for run in &mut p.runs {
                            run.props.color = None;
                        }
                    }
                }
            }
        }
    }
}
/// The block as text, without what a style changes by moving the pages or by being a tracked
/// change: page numbers of an index, and the numbers of the revisions.
fn json(block: &Block) -> String {
    fn clean(value: &mut serde_json::Value) {
        match value {
            serde_json::Value::Object(map) => {
                map.remove("fmtChange");
                map.remove("rev");
                for mark in ["ins", "del"] {
                    if map.get(mark).is_some_and(|v| v.is_number()) {
                        map.insert(mark.into(), true.into());
                    }
                }
                let instr = map
                    .get("instr")
                    .and_then(|v| v.as_str())
                    .unwrap_or_default();
                if instr.contains("PAGE") {
                    map.remove("result");
                }
                if let Some(serde_json::Value::Array(runs)) = map.get_mut("runs") {
                    runs.iter_mut().for_each(clean);
                    runs.dedup_by(|b, a| {
                        let same = a["props"] == b["props"];
                        if same {
                            let len = |v: &serde_json::Value| v["len"].as_u64().unwrap_or(0);
                            a["len"] = (len(a) + len(b)).into();
                        }
                        same
                    });
                }
                map.values_mut().for_each(clean);
            }
            serde_json::Value::Array(list) => list.iter_mut().for_each(clean),
            _ => {}
        }
    }
    let mut value = serde_json::to_value(block).unwrap_or_default();
    clean(&mut value);
    value.to_string()
}
fn reopened(s: &mut Session, path: &Path) -> Result<Document, String> {
    saving::save(s, path)?;
    let doc = open_document(path)?.doc;
    let _ = std::fs::remove_file(path);
    Ok(doc)
}
fn compare(base: &Blocks, got: &Blocks, out: &mut Vec<String>) {
    if base.len() != got.len() {
        out.push(format!("blocks {} {}", base.len(), got.len()));
    }
    for (i, (a, b)) in base.iter().zip(got.iter()).enumerate() {
        let (mut a, mut b) = (Block::clone(a), Block::clone(b));
        if let (Block::Table(a), Block::Table(b)) = (&mut a, &mut b) {
            plain(a);
            plain(b);
        }
        let (a, b) = (json(&a), json(&b));
        if a != b {
            let at = a.bytes().zip(b.bytes()).take_while(|(a, b)| a == b).count();
            let cut = |s: &str| {
                let bytes =
                    &s.as_bytes()[at.saturating_sub(90).min(s.len())..(at + 60).min(s.len())];
                String::from_utf8_lossy(bytes).into_owned()
            };
            out.push(format!("block {i}: {} ## {}", cut(&a), cut(&b)));
        }
    }
}
fn check(file: &Path, n: usize) -> Result<serde_json::Value, String> {
    let mut s = open_document(file)?;
    let tables: Vec<_> = navigation::elements(&s.doc)
        .into_iter()
        .filter(|e| e.table.is_some())
        .collect();
    if tables.is_empty() {
        return Ok(serde_json::json!({"tables":0}));
    }
    let scratch = std::env::temp_dir().join(format!("leaf-audit-{}-{n}.docx", std::process::id()));
    let base = reopened(&mut s, &scratch)?;
    let (original, depth) = (s.doc.clone(), s.undo_depth());
    let (mut faults, mut slowest, mut styled) = (Vec::new(), 0., 0);
    for (i, element) in tables.iter().enumerate() {
        if navigation::activate_element(&mut s, element).is_err()
            || !wordcraft_gnome::tables::in_table(&s)
        {
            continue;
        }
        let design = (n + i) % DESIGNS.len();
        let color = if DESIGNS[design].colored {
            (n / 12 + i) % COLORS
        } else {
            0
        };
        let choice = Choice::Design(design, color);
        let start = Instant::now();
        match styles::apply(&mut s, &choice) {
            Ok(()) => styled += 1,
            Err(e) => {
                faults.push(format!("refused: {e}"));
                break;
            }
        }
        slowest = f64::max(slowest, start.elapsed().as_secs_f64() * 1000.);
        if styles::current(&s) != Some(choice) {
            faults.push(format!("table {i} has another style"));
        }
    }
    let got = reopened(&mut s, &scratch)?;
    compare(&base.body, &got.body, &mut faults);
    for (id, part) in &base.parts {
        match got.parts.get(id) {
            Some(other) => compare(&part.blocks, &other.blocks, &mut faults),
            None => faults.push("a part is gone".into()),
        }
    }
    if base.styles.styles.len() > got.styles.styles.len() {
        faults.push("styles are gone".into());
    }
    while s.undo_depth() > depth {
        s.run("edit.undo", &serde_json::json!({}))
            .map_err(|e| e.to_string())?;
    }
    if s.doc.body != original.body || s.doc.styles != original.styles {
        faults.push("undo does not give the document back".into());
    }
    Ok(serde_json::json!({"tables":tables.len(),"styled":styled,"ms":slowest,"faults":faults}))
}
fn main() {
    for file in std::env::args().skip(1) {
        let path = Path::new(&file);
        let n = path
            .file_stem()
            .map(|s| {
                s.to_string_lossy()
                    .chars()
                    .filter(char::is_ascii_digit)
                    .collect::<String>()
            })
            .and_then(|s| s.parse().ok())
            .unwrap_or(0);
        let result = std::panic::catch_unwind(|| check(path, n));
        let mut out = match result {
            Ok(Ok(v)) => v,
            Ok(Err(e)) => serde_json::json!({"error":e}),
            Err(_) => serde_json::json!({"error":"panic"}),
        };
        out["file"] = serde_json::json!(path.file_name().map(|f| f.to_string_lossy()));
        println!("{out}");
    }
}
