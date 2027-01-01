//! Personal templates are ordinary files, opened by the engine as untitled copies.
use std::path::{Path, PathBuf};
use wordcraft_engine::Session;

/// Start choices may return after deleting content. Formatting and empty
/// paragraphs do not count, but tables, fields, pictures and other objects do.
pub fn is_empty(session: &Session) -> bool {
    let empty = |blocks: &wordcraft_doc::Blocks| {
        blocks.iter().all(|block| match block.as_ref() {
            wordcraft_doc::Block::Para(p) => p.text.is_empty() && p.objects.is_empty(),
            wordcraft_doc::Block::Table(_) => false,
        })
    };
    empty(&session.doc.body) && session.doc.parts.values().all(|part| empty(&part.blocks))
}
pub fn folder() -> Option<PathBuf> {
    if let Some(path) = crate::preferences::template_folder() {
        return Some(path);
    }
    system_folder()
}
#[cfg(windows)]
fn system_folder() -> Option<PathBuf> {
    let path = PathBuf::from(std::env::var_os("APPDATA")?).join("Microsoft/Windows/Templates");
    (path.is_absolute() && path.is_dir()).then_some(path)
}
#[cfg(not(windows))]
fn system_folder() -> Option<PathBuf> {
    // Parse only the single XDG assignment; never evaluate shell configuration.
    let home = PathBuf::from(std::env::var_os("HOME")?);
    let config = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| home.join(".config"));
    let dirs = std::fs::read_to_string(config.join("user-dirs.dirs")).ok();
    xdg_folder(&home, dirs.as_deref())
}
#[cfg(not(windows))]
fn xdg_folder(home: &Path, config: Option<&str>) -> Option<PathBuf> {
    // Missing or disabled XDG entries do not turn $HOME into a template library.
    let value = config?
        .lines()
        .find_map(|line| line.trim_start().strip_prefix("XDG_TEMPLATES_DIR="))?;
    let value = value.trim().strip_prefix('"')?.strip_suffix('"')?;
    let path = if value == "$HOME" || value == "${HOME}" {
        home.to_path_buf()
    } else if let Some(rest) = value
        .strip_prefix("$HOME/")
        .or_else(|| value.strip_prefix("${HOME}/"))
    {
        home.join(rest)
    } else {
        PathBuf::from(value)
    };
    (path.is_absolute() && path != home).then_some(path)
}
#[cfg(all(test, not(windows)))]
mod tests {
    use super::*;
    #[test]
    fn xdg_templates_respects_localized_custom_and_disabled_locations() {
        let home = Path::new("/home/test");
        assert_eq!(
            xdg_folder(
                home,
                Some("XDG_TEMPLATES_DIR=\"$HOME/Plantillas personales\"")
            ),
            Some(home.join("Plantillas personales"))
        );
        assert_eq!(
            xdg_folder(home, Some("XDG_TEMPLATES_DIR=\"/srv/Plantillas\"")),
            Some(PathBuf::from("/srv/Plantillas"))
        );
        for value in [
            None,
            Some(""),
            Some("XDG_TEMPLATES_DIR=\"$HOME\""),
            Some("XDG_TEMPLATES_DIR=\"relative\""),
        ] {
            assert_eq!(xdg_folder(home, value), None);
        }
    }
}

pub fn list(folder: &Path) -> Result<Vec<PathBuf>, String> {
    let mut files = Vec::new();
    for entry in std::fs::read_dir(folder)
        .map_err(|e| e.to_string())?
        .take(4096)
    {
        let path = entry.map_err(|e| e.to_string())?.path();
        if path.is_file()
            && path.extension().and_then(|v| v.to_str()).is_some_and(|v| {
                ["docx", "odt", "dotx", "ott"]
                    .iter()
                    .any(|ext| v.eq_ignore_ascii_case(ext))
            })
        {
            files.push(path)
        }
    }
    files.sort_by(|a, b| {
        let modified = |p: &Path| {
            std::fs::metadata(p)
                .and_then(|m| m.modified())
                .unwrap_or(std::time::UNIX_EPOCH)
        };
        modified(b)
            .cmp(&modified(a))
            .then_with(|| a.file_name().cmp(&b.file_name()))
    });
    Ok(files)
}
pub fn open(path: &Path) -> Result<Session, String> {
    let path = path.to_str().ok_or_else(|| {
        wordcraft_gnome::t!(
            "The file name has characters that Leaf cannot use. Rename the file and try again."
        )
        .to_owned()
    })?;
    let mut session = Session::new(wordcraft_doc::Document::new());
    session
        .run("file.newFromTemplate", &serde_json::json!({"path":path}))
        .map_err(|e| e.to_string())?;
    // WordCraft marks the copy as modified. Leaf shows it as unmodified and closes it
    // without asking, so its recovery copy would be offered as lost work.
    session.dirty = false;
    Ok(session)
}

/// Write a copy of the document as a template. The session keeps its file and its state.
pub fn save(session: &Session, path: &Path) -> Result<(), String> {
    if !path
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("dotx"))
    {
        return Err(wordcraft_gnome::t!("Include .dotx in the file name").into());
    }
    if session.password.is_some() {
        return Err(wordcraft_gnome::t!(
            "Templates cannot have a password. Remove it from the document first."
        )
        .into());
    }
    // The same limits as a DOCX file.
    if let Some(error) = crate::saving::format_preservation_error(session, Path::new("x.docx")) {
        return Err(error.into());
    }
    let path = path.to_str().ok_or_else(|| {
        wordcraft_gnome::t!(
            "The file name has characters that Leaf cannot use. Rename the file and try again."
        )
        .to_owned()
    })?;
    let mut copy = Session::new(session.doc.clone());
    crate::references::refresh_derived(&mut copy)?;
    copy.run("file.saveTemplate", &serde_json::json!({"path": path}))
        .map_err(|e| e.to_string())?;
    Ok(())
}

/// A small process cache lives outside the user's template directory.
/// Keying by size/mtime avoids stale previews after replacing a template file.
pub fn preview(path: &Path) -> Result<std::sync::Arc<crate::PageImage>, String> {
    use std::sync::{Arc, Mutex, OnceLock};
    type Key = (PathBuf, u64, Option<std::time::SystemTime>);
    type Entry = (Key, Arc<crate::PageImage>);
    static CACHE: OnceLock<Mutex<std::collections::VecDeque<Entry>>> = OnceLock::new();
    let metadata = std::fs::metadata(path).map_err(|e| e.to_string())?;
    if metadata.len() > 32 * 1024 * 1024 {
        return Err("Template exceeds the preview size limit".into());
    }
    let key = (path.to_path_buf(), metadata.len(), metadata.modified().ok());
    let cache = CACHE.get_or_init(Default::default);
    if let Some((_, image)) = cache.lock().unwrap().iter().find(|(k, _)| *k == key) {
        return Ok(image.clone());
    }
    let mut session = open(path)?;
    let image = Arc::new(page_preview(&mut session)?);
    let mut cache = cache.lock().unwrap();
    cache.push_back((key, image.clone()));
    while cache.len() > 24 {
        cache.pop_front();
    }
    Ok(image)
}

/// Render the complete first page at twice the gallery's logical card density.
/// Layout stays in the canonical Session; GTK controls the final allocation.
pub fn page_preview(session: &mut Session) -> Result<crate::PageImage, String> {
    let whole = session.doc.clone();
    if keep_beginning(&mut session.doc) {
        session.touch();
        // With a page after it, the first is as full as it gets.
        if session.layout().pages.len() < 2 {
            session.doc = whole;
            session.touch();
        }
    }
    let layout = session.layout();
    let page = layout.pages.first().ok_or("The document is empty")?;
    // A little less, or rounding gives some papers, such as Letter, one pixel more.
    let scale = crate::viewer_layout::thumbnail_scale(page.w) * 1.9999;
    crate::render_page_premultiplied(session, 0, scale)
}

/// Leaves out what is well past the first page, which takes most of the time and memory of laying
/// out a long document. Returns whether it did: not when the page may show something of the rest.
fn keep_beginning(doc: &mut wordcraft_doc::Document) -> bool {
    use std::sync::Arc;
    use wordcraft_doc::{Block, InlineObject, Paragraph, StoryRef};
    // Several pages of ordinary text; an empty line counts too.
    const ENOUGH: usize = 20_000;
    const LINE: usize = 50;
    fn size(blocks: &[Arc<Block>]) -> usize {
        blocks.iter().map(|b| block_size(b)).sum()
    }
    fn block_size(block: &Block) -> usize {
        match block {
            Block::Para(p) => p.text.len() + LINE,
            Block::Table(t) => t.rows.iter().map(row_size).sum(),
        }
    }
    fn row_size(row: &wordcraft_doc::Row) -> usize {
        row.cells.iter().map(|c| size(&c.blocks)).max().unwrap_or(0) + LINE
    }
    // Page totals, and the headings that headers repeat.
    let looks_ahead = |p: &Paragraph| {
        p.objects.iter().any(|o| {
            let (InlineObject::Field { instr, .. } | InlineObject::FieldStart { instr, .. }) = o
            else {
                return false;
            };
            let instr = instr.to_ascii_uppercase();
            ["NUMPAGES", "SECTIONPAGES", "STYLEREF"]
                .iter()
                .any(|name| instr.contains(name))
        })
    };
    let stories =
        std::iter::once(StoryRef::Body).chain(doc.parts.keys().copied().map(StoryRef::Part));
    for story in stories {
        let paths = doc.para_paths(story);
        if paths
            .iter()
            .any(|path| doc.para(story, path).is_some_and(looks_ahead))
        {
            return false;
        }
    }
    let mut seen = 0;
    for i in 0..doc.body.len() {
        let before = seen;
        seen += block_size(&doc.body[i]);
        if seen < ENOUGH {
            continue;
        }
        let mut cut = i + 1 < doc.body.len();
        let section = doc
            .sections()
            .into_iter()
            .find(|(end, _)| *end >= i)
            .map(|(_, s)| s.clone());
        doc.body.truncate(i + 1);
        if let Some(section) = section {
            doc.last_section = section;
        }
        match doc.body.last_mut().map(Arc::make_mut) {
            Some(Block::Table(t)) => {
                let mut seen = before;
                let rows = t.rows.iter().take_while(|row| {
                    let more = seen < ENOUGH;
                    seen += row_size(row);
                    more
                });
                let rows = rows.count();
                cut |= rows < t.rows.len();
                t.rows.truncate(rows);
            }
            // Its section is the document's last one now.
            Some(Block::Para(p)) => p.section = None,
            None => {}
        }
        return cut;
    }
    false
}

#[cfg(test)]
#[test]
fn a_long_document_s_preview_is_its_first_page_without_laying_out_the_rest() {
    use std::sync::Arc;
    use wordcraft_doc::{Block, Cell, Document, Table};
    let text = "A line of the text that fills the pages of this document.\n".repeat(900);
    let mut rows = Table::new(600, 2, 400.0);
    for (i, row) in rows.rows.iter_mut().enumerate() {
        row.cells[0] = Cell::with_text(&format!("Row {i}"));
    }
    let mut table = Document::from_text("Title");
    table.body.push(Arc::new(Block::Table(rows)));
    for doc in [Document::from_text(&text), table] {
        let mut whole = Session::new(doc.clone());
        let pages = whole.layout().pages.len();
        let scale = crate::viewer_layout::thumbnail_scale(whole.layout().pages[0].w) * 1.9999;
        let expected = crate::render_page_premultiplied(&mut whole, 0, scale).unwrap();
        let mut session = Session::new(doc);
        let preview = page_preview(&mut session).unwrap();
        assert!(preview.rgba == expected.rgba);
        assert!(session.layout().pages.len() * 2 < pages, "of {pages} pages");
    }
}

#[cfg(test)]
#[test]
fn template_files_are_newest_first_with_stable_name_ties() {
    use std::time::{Duration, UNIX_EPOCH};
    let folder = std::env::temp_dir().join(format!("leaf-template-order-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    for (name, seconds) in [
        ("a-old.docx", 10),
        ("z-new.docx", 30),
        ("b-tie.odt", 20),
        ("a-tie.docx", 20),
    ] {
        let file = std::fs::File::create(folder.join(name)).unwrap();
        file.set_modified(UNIX_EPOCH + Duration::from_secs(seconds))
            .unwrap();
    }
    let names = list(&folder)
        .unwrap()
        .into_iter()
        .map(|p| p.file_name().unwrap().to_string_lossy().into_owned())
        .collect::<Vec<_>>();
    assert_eq!(
        names,
        ["z-new.docx", "a-tie.docx", "b-tie.odt", "a-old.docx"]
    );
    std::fs::remove_dir_all(folder).unwrap();
}
