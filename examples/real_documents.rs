//! Optional audit worker for real documents; not a test or release gate.
//! `real_documents INPUT OUT_DIR [png] [pdf]` prints one JSON line about the file.
use serde_json::{Map, Value, json};
use std::{collections::BTreeMap, path::Path, time::Instant};
use wordcraft_doc::{Block, Blocks, Document, Pos, StoryRef};
use wordcraft_engine::Session;

#[derive(Default)]
struct Shape {
    text: Vec<String>,
    para: Vec<Value>,
    runs: Vec<Vec<(String, Value)>>,
    tables: Vec<Value>,
    objects: BTreeMap<String, usize>,
}

fn walk(doc: &Document, blocks: &Blocks, out: &mut Shape) {
    for block in blocks.iter() {
        match &**block {
            Block::Para(p) => {
                out.text.push(p.text.to_string());
                out.para.push(json!(doc.styles.resolve_para(&p.props)));
                let mut offset = 0;
                let mut runs: Vec<(String, Value)> = Vec::new();
                for r in p.runs.iter() {
                    let end = (offset + r.len).min(p.text.len());
                    let text = p.text.get(offset..end).unwrap_or("").to_string();
                    offset = end;
                    let look = json!(doc.styles.resolve_char(p.props.style.as_deref(), &r.props));
                    match runs.last_mut() {
                        Some(last) if last.1 == look => last.0.push_str(&text),
                        _ => runs.push((text, look)),
                    }
                }
                out.runs.push(runs);
                for object in json!(p.objects).as_array().into_iter().flatten() {
                    let object = object
                        .as_array()
                        .and_then(|pair| pair.last())
                        .unwrap_or(object);
                    let name = object
                        .get("kind")
                        .or(object.get("type"))
                        .and_then(Value::as_str)
                        .map(str::to_owned)
                        .or_else(|| object.as_object()?.keys().next().cloned())
                        .unwrap_or_else(|| object.to_string().chars().take(30).collect());
                    *out.objects.entry(name).or_default() += 1;
                }
            }
            Block::Table(t) => {
                out.tables.push(json!({"grid": t.grid, "props": t.props,
                    "rows": t.rows.iter().map(|r| json!([r.props,
                        r.cells.iter().map(|c| json!(c.props)).collect::<Vec<_>>()])).collect::<Vec<_>>()}));
                for row in &t.rows {
                    for cell in &row.cells {
                        walk(doc, &cell.blocks, out);
                    }
                }
            }
        }
    }
}

fn shape(doc: &Document) -> (Shape, Shape) {
    let (mut body, mut parts) = (Shape::default(), Shape::default());
    walk(doc, &doc.body, &mut body);
    // Saving may number the parts again: put them in an order that only their content decides.
    let mut kept: Vec<_> = doc.parts.values().collect();
    kept.sort_by_cached_key(|part| {
        let mut one = Shape::default();
        walk(doc, &part.blocks, &mut one);
        json!([part.kind, one.text, one.para, one.objects]).to_string()
    });
    for part in kept {
        walk(doc, &part.blocks, &mut parts);
    }
    (body, parts)
}

/// Where two JSON values differ, by property name.
fn keys(a: &Value, b: &Value, path: &str, out: &mut BTreeMap<String, usize>) {
    match (a, b) {
        (Value::Object(x), Value::Object(y)) => {
            for key in x
                .keys()
                .chain(y.keys())
                .collect::<std::collections::BTreeSet<_>>()
            {
                let null = Value::Null;
                keys(
                    x.get(key).unwrap_or(&null),
                    y.get(key).unwrap_or(&null),
                    &format!("{path}.{key}"),
                    out,
                );
            }
        }
        (Value::Array(x), Value::Array(y)) if x.len() == y.len() => {
            for (i, j) in x.iter().zip(y) {
                keys(i, j, path, out);
            }
        }
        (Value::Number(x), Value::Number(y))
            if (x.as_f64().unwrap_or(0.) - y.as_f64().unwrap_or(0.)).abs() < 0.06 => {}
        _ if a == b => {}
        _ => *out.entry(path.into()).or_default() += 1,
    }
}

fn compare(a: &Shape, b: &Shape) -> Value {
    let mut out = Map::new();
    if a.text != b.text {
        let first = a
            .text
            .iter()
            .zip(&b.text)
            .position(|(x, y)| x != y)
            .unwrap_or(a.text.len().min(b.text.len()));
        let cut = |s: &Shape| {
            s.text
                .get(first)
                .map(|t| t.chars().take(80).collect::<String>())
        };
        out.insert(
            "text".into(),
            json!({"paras": [a.text.len(), b.text.len()], "first": first, "was": cut(a), "is": cut(b),
                "chars": [a.text.iter().map(|t| t.chars().count()).sum::<usize>(), b.text.iter().map(|t| t.chars().count()).sum::<usize>()]}),
        );
    }
    let mut diff = BTreeMap::new();
    if a.text.len() == b.text.len() {
        for (x, y) in a.para.iter().zip(&b.para) {
            keys(x, y, "p", &mut diff);
        }
        for (x, y) in a.runs.iter().zip(&b.runs) {
            if x == y {
                continue;
            }
            if x.len() != y.len() {
                *diff.entry("r#count".into()).or_default() += 1;
            }
            for (i, j) in x.iter().zip(y) {
                if i.0 == j.0 {
                    keys(&i.1, &j.1, "r", &mut diff);
                }
            }
        }
    }
    if a.tables.len() != b.tables.len() {
        diff.insert("t#count".into(), a.tables.len().abs_diff(b.tables.len()));
    } else {
        for (x, y) in a.tables.iter().zip(&b.tables) {
            keys(x, y, "t", &mut diff);
        }
    }
    if !diff.is_empty() {
        out.insert("format".into(), json!(diff));
    }
    if a.objects != b.objects {
        out.insert("objects".into(), json!([a.objects, b.objects]));
    }
    Value::Object(out)
}

fn both(a: &(Shape, Shape), b: &(Shape, Shape)) -> Value {
    json!({"body": compare(&a.0, &b.0), "parts": compare(&a.1, &b.1)})
}

fn open(path: &Path) -> Result<Session, String> {
    if wordcraft_gnome::can_open(path) {
        return wordcraft_gnome::open_document(path);
    }
    // Leaf does not offer this format: ask its engine.
    let mut session = Session::new(Document::new());
    session
        .run("file.open", &json!({"path": path.to_str()}))
        .map_err(|e| e.to_string())?;
    session.path = None;
    Ok(session)
}

fn run(input: &Path, out: &Path, extras: &[String], report: &mut Map<String, Value>) {
    let stem = input.file_stem().unwrap().to_str().unwrap();
    let start = Instant::now();
    let mut session = match open(input) {
        Ok(s) => s,
        Err(e) => {
            report.insert("open_error".into(), json!(e));
            return;
        }
    };
    report.insert("open_ms".into(), json!(start.elapsed().as_millis() as u64));
    let start = Instant::now();
    let pages = session.layout().pages.len();
    report.insert(
        "layout_ms".into(),
        json!(start.elapsed().as_millis() as u64),
    );
    report.insert("pages".into(), json!(pages));
    let before = shape(&session.doc);
    report.insert("objects".into(), json!(before.0.objects));
    report.insert("part_objects".into(), json!(before.1.objects));
    // How much text asks for each font, body and other parts together.
    let mut fonts: BTreeMap<String, usize> = BTreeMap::new();
    for (text, look) in [&before.0, &before.1]
        .iter()
        .flat_map(|s| s.runs.iter().flatten())
    {
        if let Some(font) = look.get("font").and_then(Value::as_str) {
            let letters = text.chars().filter(|c| c.is_alphanumeric()).count();
            *fonts.entry(font.into()).or_default() += letters;
        }
    }
    report.insert("fonts".into(), json!(fonts));
    report.insert(
        "text".into(),
        json!(
            session
                .doc
                .plain_text(StoryRef::Body)
                .chars()
                .filter(|c| !c.is_whitespace())
                .count()
        ),
    );
    report.insert("protection".into(), json!(session.doc.settings.protection));
    // The page of each body paragraph, to set against the breaks Word recorded.
    let starts: Vec<Value> = session
        .doc
        .para_paths(StoryRef::Body)
        .into_iter()
        .map(|path| {
            let pos = Pos {
                story: StoryRef::Body,
                path,
                off: 0,
            };
            json!(session.layout().caret(&pos).map(|c| c.page + 1))
        })
        .collect();
    report.insert("para_pages".into(), json!(starts));
    if extras.iter().any(|x| x == "png") {
        for page in 1..=pages.min(3) {
            let path = out.join(format!("{stem}-leaf-{page}.png"));
            if let Err(e) = session.run(
                "file.exportPng",
                &json!({"path": path.to_str(), "page": page, "scale": 1.0}),
            ) {
                report.insert("png_error".into(), json!(e.to_string()));
            }
        }
    }
    if extras.iter().any(|x| x == "pdf")
        && let Err(e) =
            wordcraft_gnome::pdf_export::export(&mut session, &out.join(format!("{stem}.pdf")))
    {
        report.insert("pdf_error".into(), json!(e));
    }
    // A real edit, so that the save writes the document again.
    let edit = wordcraft_gnome::selection::set_caret(&mut session, &Pos::body(0, 0), false)
        .map_err(|e| e.to_string())
        .and_then(|_| {
            session
                .run("text.insert", &json!({"text": "Z"}))
                .map_err(|e| e.to_string())?;
            session
                .run("edit.undo", &json!({}))
                .map_err(|e| e.to_string())
        });
    if let Err(e) = edit {
        report.insert("edit_error".into(), json!(e));
    }
    let edited = shape(&session.doc);
    let change = both(&before, &edited);
    if change != json!({"body": {}, "parts": {}}) {
        report.insert("undo_changes".into(), change);
    }
    let mut kept = before;
    for kind in ["docx", "odt"] {
        let path = out.join(format!("{stem}.{kind}"));
        if let Err(e) = wordcraft_gnome::saving::save(&mut session, &path) {
            report.insert(format!("{kind}_error"), json!(e));
            if kind == "docx" {
                continue;
            }
            // Leaf refuses: measure what the exporter alone would do.
            let Ok(bytes) = wordcraft_engine::io::save_bytes(path.to_str().unwrap(), &session.doc)
            else {
                continue;
            };
            if std::fs::write(&path, bytes).is_err() {
                continue;
            }
        }
        if kind == "docx" {
            // Saving first updates indexes and fields: keep that apart from what is lost.
            let refreshed = shape(&session.doc);
            report.insert("refresh_changes".into(), both(&kept, &refreshed));
            kept = refreshed;
        }
        match open(&path) {
            Ok(mut again) => {
                report.insert(format!("{kind}_pages"), json!(again.layout().pages.len()));
                report.insert(format!("{kind}_changes"), both(&kept, &shape(&again.doc)));
            }
            Err(e) => {
                report.insert(format!("{kind}_reopen_error"), json!(e));
            }
        }
        if kind == "odt" {
            let _ = std::fs::remove_file(&path);
        }
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut report = Map::new();
    report.insert(
        "f".into(),
        json!(Path::new(&args[0]).file_name().unwrap().to_str()),
    );
    run(
        Path::new(&args[0]),
        Path::new(&args[1]),
        &args[2..],
        &mut report,
    );
    println!("{}", Value::Object(report));
}
