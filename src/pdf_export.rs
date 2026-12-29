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
    if let Some(missing) = missing(&mut copy, None)? {
        return Ok(Some(missing));
    }
    write(&mut copy, path)?;
    Ok(None)
}

/// Export some pages, written as `1-3,5`. With `check`, an incomplete PDF is not written.
pub fn export_pages(
    s: &mut Session,
    path: &Path,
    pages: &str,
    check: bool,
) -> Result<Option<Missing>, String> {
    let path = destination(path)?;
    let mut copy = export_copy(s)?;
    let total = copy.layout().pages.len();
    let selected = page_list(pages, total)
        .ok_or_else(|| wordcraft_gnome::t!("Write pages as 1-3,5").to_owned())?;
    if check {
        let mut sum = Missing {
            characters: 0,
            pictures: 0,
        };
        for page in selected {
            if let Some(found) = missing(&mut copy, Some(page))? {
                sum.characters += found.characters;
                sum.pictures += found.pictures;
            }
        }
        if sum.characters + sum.pictures > 0 {
            return Ok(Some(sum));
        }
    }
    copy.run(
        "file.printPdf",
        &serde_json::json!({"path": path, "pages": pages.trim(), "markup": false}),
    )
    .map_err(|e| e.to_string())?;
    Ok(None)
}

/// The pages of a list such as `1-3,5`, or `None` when it is empty, malformed or names a
/// page that does not exist.
pub fn page_list(text: &str, total: usize) -> Option<Vec<usize>> {
    let mut pages = Vec::new();
    for part in text.split(',') {
        let mut ends = part.split('-').map(|number| number.trim().parse::<usize>());
        let first = ends.next()?.ok()?;
        let last = ends.next().unwrap_or(Ok(first)).ok()?;
        if ends.next().is_some() || first < 1 || first > last || last > total {
            return None;
        }
        pages.extend(first..=last);
    }
    pages.sort_unstable();
    pages.dedup();
    Some(pages)
}

fn destination(path: &Path) -> Result<&str, String> {
    if !path
        .extension()
        .and_then(|x| x.to_str())
        .is_some_and(|x| x.eq_ignore_ascii_case("pdf"))
    {
        return Err(wordcraft_gnome::t!("Include .pdf in the file name").into());
    }
    path.to_str().ok_or_else(|| {
        wordcraft_gnome::t!(
            "The file name has characters that Leaf cannot use. Rename the file and try again."
        )
        .to_owned()
    })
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

fn missing(copy: &mut Session, page: Option<usize>) -> Result<Option<Missing>, String> {
    let mut params = serde_json::json!({"markup": false});
    if let Some(page) = page {
        params["page"] = page.into();
    }
    let report = copy
        .run("file.strictReport", &params)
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
