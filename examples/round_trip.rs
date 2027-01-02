//! Optional audit worker, as `real_documents`: `round_trip INPUT OUT_DIR` opens an ODT or RTF file,
//! edits it, saves it in its own format and prints one JSON line with what Leaf warns of.
//! An ODT is also written as if all its text had been edited (`-edited`).
use serde_json::json;
use std::path::Path;
use wordcraft_doc::{Pos, StoryRef};
use wordcraft_gnome::{losses, saving, simple_formats};

fn run(input: &Path, out: &Path) -> Result<serde_json::Value, String> {
    let mut s = wordcraft_gnome::open_document(input)?;
    let pages = s.layout().pages.len();
    let letters = |doc: &wordcraft_doc::Document| {
        let text = doc.plain_text(StoryRef::Body);
        text.chars().filter(|c| !c.is_whitespace()).count()
    };
    let text = letters(&s.doc);
    let in_file = losses::in_file(input);
    let warned = if simple_formats::format(input).is_some() {
        s.dirty = true;
        s.path = Some(input.to_string_lossy().into_owned().into());
        simple_formats::dropped(&s, input)?
    } else {
        losses::lost(&in_file, &s.doc, losses::is_odt(input))
    };
    let missing: Vec<_> = simple_formats::missing(&s.doc, input)?
        .into_iter()
        .map(|((part, name), n)| {
            format!("{part:?} {} {n}", name.chars().take(60).collect::<String>())
        })
        .collect();
    let only: Vec<_> = if losses::is_odt(input) {
        losses::only_for_leaf(&s.doc)
    } else {
        Vec::new()
    };
    wordcraft_gnome::selection::set_caret(&mut s, &Pos::body(0, 0), false)
        .map_err(|e| e.to_string())?;
    let edit = s.run("text.insert", &json!({"text": "Z"})).map(|_| ());
    let path = out.join(input.file_name().unwrap());
    saving::save(&mut s, &path)?;
    if losses::is_odt(input) {
        let mut edited = s.doc.clone();
        edited.kept = Default::default();
        edited.passthrough.remove("leaf-odf-kept");
        let stem = input.file_stem().unwrap().to_string_lossy();
        let bytes = wordcraft_formats::odt::export(&edited)?;
        std::fs::write(out.join(format!("{stem}-edited.odt")), bytes).map_err(|e| e.to_string())?;
    }
    let mut again = wordcraft_gnome::open_document(&path)?;
    let name = |parts: &[losses::Part]| -> Vec<String> {
        parts.iter().map(|p| format!("{p:?}")).collect()
    };
    Ok(json!({
        "pages": pages, "pages_after": again.layout().pages.len(),
        "text": text, "text_after": letters(&again.doc),
        "warned": name(&warned), "only_leaf": name(&only), "missing": missing,
        "edit_error": edit.err().map(|e| e.to_string()),
    }))
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let input = Path::new(&args[0]);
    let mut report = run(input, Path::new(&args[1])).unwrap_or_else(|e| json!({"error": e}));
    report["f"] = json!(input.file_name().unwrap().to_string_lossy());
    println!("{report}");
}
