//! Optional audit worker for real documents; not a test or release gate.
//! `real_documents INPUT OUT_DIR [png] [pdf]` prints one JSON line about the file.
use serde_json::{Map, Value, json};
use std::{collections::BTreeMap, path::Path, time::Instant};
use wordcraft_doc::{Document, Pos, StoryRef};
use wordcraft_engine::Session;

#[path = "shared/shape.rs"]
mod shape;
use shape::{both, shape};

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
