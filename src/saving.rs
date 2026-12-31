//! Save through WordCraft: DOCX and ODT, and Markdown and RTF, which keep less of a document.
use serde_json::json;
use std::path::Path;
use wordcraft_engine::Session;
use wordcraft_engine::io::file_stamp;

/// Why the document can't be saved with this name. An ODT file carries what OpenDocument has
/// no form for, so only DOCX has something to refuse.
pub fn format_preservation_error(session: &Session, path: &Path) -> Option<&'static str> {
    // The engine refuses these; say why in the user's language, before autosave tries.
    let docx = path
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("docx"));
    (docx && session.doc.has_radio_controls()).then(|| {
        wordcraft_gnome::t!(
            "Save as ODT to preserve option button groups. DOCX files cannot keep them editable."
        )
    })
}

/// What happened to a document's file since Leaf read or wrote it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OnDisk {
    /// Nothing, or the document has no file.
    Same,
    /// Another program wrote it: saving now would lose what it wrote.
    Changed,
    /// It was moved or deleted, or its disk is not there.
    Gone,
}

/// Look at the document's file without reading it: its size and the time of its last change.
pub fn on_disk(session: &Session) -> OnDisk {
    let Some(path) = session.path.as_deref() else {
        return OnDisk::Same;
    };
    match file_stamp(path) {
        None => OnDisk::Gone,
        now if now == session.disk_stamp => OnDisk::Same,
        Some(_) => OnDisk::Changed,
    }
}

/// Save without being asked to: only over the file as Leaf left it.
pub fn save_unattended(session: &mut Session, path: &Path) -> Result<(), String> {
    let refused = |session: &Session| match on_disk(session) {
        OnDisk::Same => None,
        OnDisk::Changed => Some(wordcraft_gnome::t!("Another program has changed the file.")),
        OnDisk::Gone => Some(wordcraft_gnome::t!("The file is no longer in its folder.")),
    };
    // Before preparing the document, which takes a while in a long one.
    if let Some(error) = refused(session) {
        return Err(error.into());
    }
    // The engine looks again just before it replaces the file.
    write(session, path, true).map_err(|error| refused(session).map_or(error, str::to_owned))
}

/// Save because the user asks for it, whatever the file has now.
pub fn save(session: &mut Session, path: &Path) -> Result<(), String> {
    write(session, path, false)
}

fn write(session: &mut Session, path: &Path, if_unchanged: bool) -> Result<(), String> {
    if let Some(error) = format_preservation_error(session, path) {
        return Err(error.into());
    }
    let ext = path.extension().and_then(|x| x.to_str()).unwrap_or("");
    let whole = ["docx", "odt"].iter().any(|x| ext.eq_ignore_ascii_case(x));
    if !whole && crate::simple_formats::format(path).is_none() {
        return Err(wordcraft_gnome::t!("Use a .docx or .odt extension").into());
    }
    let path = path.to_str().ok_or(wordcraft_gnome::t!(
        "The file name has characters that Leaf cannot use. Rename the file and try again."
    ))?;
    // Prepare derived values in a disposable session. A failed write leaves the
    // live document, source history and revision exactly as they were.
    let mut prepared = Session::new(session.doc.clone());
    prepared.sel = session.sel.clone();
    prepared.page_hint = session.page_hint;
    prepared.path = Some(path.into());
    crate::references::refresh_derived(&mut prepared)?;
    let changed = prepared.doc != session.doc;
    let old_doc = session.doc.clone();
    let old_selection = session.sel.clone();
    let old_path = session.path.clone();
    let old_dirty = session.dirty;
    if changed {
        session.doc = prepared.doc;
        session.sel = prepared.sel;
        session.relayout();
    }
    let result = match session.run(
        "file.saveAs",
        &json!({"path": path, "ifUnchanged": if_unchanged}),
    ) {
        Ok(value) => value,
        Err(error) => {
            if changed {
                session.doc = old_doc;
                session.sel = old_selection;
                session.relayout();
            }
            session.path = old_path;
            session.dirty = old_dirty;
            return Err(error.to_string());
        }
    };
    if changed {
        session.touch();
        session.dirty = false;
    }
    if result["saved"] != true {
        return Err(wordcraft_gnome::t!(
            "It is not certain that the document was saved. Save a copy to be sure."
        )
        .into());
    }
    // The engine takes a document saved as Markdown for a copy and keeps its former file.
    let file = Path::new(path);
    if session.path.as_deref() != Some(file) {
        session.path = Some(file.to_path_buf());
        session.disk_stamp = file_stamp(file);
        session.dirty = false;
    }
    Ok(())
}

/// The formats a copy can be written in, with less than a document keeps.
pub const EXPORTED: [&str; 4] = ["rtf", "md", "html", "txt"];

/// The format of [`EXPORTED`] a file name asks for.
pub fn exported_format(path: &Path) -> Option<&'static str> {
    let extension = path.extension()?;
    EXPORTED
        .into_iter()
        .find(|kind| extension.eq_ignore_ascii_case(kind))
}

/// Write a copy in another format. The document keeps its own file and its state.
pub fn export(session: &Session, path: &Path) -> Result<(), String> {
    if exported_format(path).is_none() {
        return Err(
            wordcraft_gnome::t!("Include .rtf, .md, .html or .txt in the file name").into(),
        );
    }
    let path = path.to_str().ok_or(wordcraft_gnome::t!(
        "The file name has characters that Leaf cannot use. Rename the file and try again."
    ))?;
    let mut copy = Session::new(session.doc.clone());
    crate::references::refresh_derived(&mut copy)?;
    copy.run("file.save", &json!({"path": path, "copy": true}))
        .map(|_| ())
        .map_err(|e| e.to_string())
}

/// Write a copy in a format that was chosen before the file name. A name that says another of
/// the formats wins. One that says none is kept as it is, because the file chooser has already
/// asked about replacing that file, and Flatpak only lets Leaf write that one.
pub fn export_as(session: &Session, path: &Path, format: &str) -> Result<(), String> {
    if exported_format(path).is_some() {
        return export(session, path);
    }
    if destination(path).is_ok_and(|same| same == path) {
        return Err(
            wordcraft_gnome::t!("Include .rtf, .md, .html or .txt in the file name").into(),
        );
    }
    let folder = crate::private_folder::PrivateFolder::new()?;
    let copy = folder.path().join("copy").with_extension(format);
    export(session, &copy)?;
    copy_over(&copy, path)
}

/// Write `bytes` to the file at `path`. A file already there is replaced only once they are all
/// written: writing straight into it would leave it cut short when the disk fills up.
pub fn replace_file(path: &Path, bytes: &[u8]) -> Result<(), String> {
    let path = path.to_str().ok_or(wordcraft_gnome::t!(
        "The file name has characters that Leaf cannot use. Rename the file and try again."
    ))?;
    wordcraft_engine::io::write_file(path, bytes)
}

/// Copy a file, with the care of [`replace_file`] for the one already at `path`.
pub fn copy_over(from: &Path, path: &Path) -> Result<(), String> {
    replace_file(path, &std::fs::read(from).map_err(|e| e.to_string())?)
}

/// Set the password that later saves encrypt the file with, or remove it with `None`.
pub fn set_password(session: &mut Session, password: Option<&str>) -> Result<(), String> {
    session
        .run("file.encrypt", &json!({"password": password}))
        .map(|_| ())
        .map_err(|e| e.to_string())
}

/// Whether [`save`] failed because the file or its folder cannot be written, so another
/// destination can work. WordCraft returns text; Rust always ends an OS error with its code.
pub fn write_denied(error: &str) -> bool {
    #[cfg(windows)]
    const CODES: &[i32] = &[5, 19]; // ERROR_ACCESS_DENIED, ERROR_WRITE_PROTECT
    #[cfg(not(windows))]
    const CODES: &[i32] = &[1, 13, 30]; // EPERM, EACCES, EROFS
    CODES
        .iter()
        .any(|code| error.contains(&format!("(os error {code})")))
        || (cfg!(windows) && error.ends_with("file is read-only"))
}

/// Do not silently choose a format from a dialog filter: the filename is explicit.
pub fn destination(path: &Path) -> Result<std::path::PathBuf, String> {
    if path.extension().is_none() {
        return Ok(path.with_extension("docx"));
    }
    let ext = path.extension().and_then(|x| x.to_str()).unwrap_or("");
    if ["docx", "odt"].iter().any(|x| ext.eq_ignore_ascii_case(x)) {
        Ok(path.to_path_buf())
    } else {
        Err(wordcraft_gnome::t!("The file name must end in .docx or .odt").into())
    }
}
