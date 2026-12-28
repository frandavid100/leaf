//! PDF is an export: it never becomes the editable document's save destination.
use std::path::Path;
use wordcraft_engine::Session;

/// What the PDF would leave out with the fonts and files at hand.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Missing {
    pub characters: u64,
    pub pictures: u64,
}

pub fn export(s: &mut Session, path: &Path) -> Result<(), String> {
    let path = destination(path)?;
    write(&mut export_copy(s)?, path)
}

/// Export only if the PDF would be complete. Otherwise write nothing and say
/// what would be missing, so the user can decide.
pub fn export_if_complete(s: &mut Session, path: &Path) -> Result<Option<Missing>, String> {
    let path = destination(path)?;
    let mut copy = export_copy(s)?;
    if let Some(missing) = missing(&mut copy)? {
        return Ok(Some(missing));
    }
    write(&mut copy, path)?;
    Ok(None)
}

fn destination(path: &Path) -> Result<&str, String> {
    if !path
        .extension()
        .and_then(|x| x.to_str())
        .is_some_and(|x| x.eq_ignore_ascii_case("pdf"))
    {
        return Err(wordcraft_gnome::t!("Include .pdf in the file name").into());
    }
    path.to_str()
        .ok_or_else(|| wordcraft_gnome::t!("The path is not UTF-8").to_owned())
}

fn export_copy(s: &Session) -> Result<Session, String> {
    let mut copy = Session::new(s.doc.clone());
    copy.sel = s.sel.clone();
    copy.page_hint = s.page_hint;
    copy.path = s.path.clone();
    copy.view = s.view.clone();
    crate::references::refresh_derived(&mut copy)?;
    Ok(copy)
}

fn missing(copy: &mut Session) -> Result<Option<Missing>, String> {
    let report = copy
        .run("file.strictReport", &serde_json::json!({"markup": false}))
        .map_err(|e| e.to_string())?;
    if report["strict"] == "passed" {
        return Ok(None);
    }
    let characters = report["missing_glyphs"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|glyph| glyph["count"].as_u64())
        .sum();
    Ok(Some(Missing {
        characters,
        pictures: report["total_missing_pictures"].as_u64().unwrap_or(0),
    }))
}

fn write(copy: &mut Session, path: &str) -> Result<(), String> {
    copy.run(
        "file.exportPdf",
        &serde_json::json!({"path": path, "markup": false}),
    )
    .map_err(|e| e.to_string())?;
    Ok(())
}
