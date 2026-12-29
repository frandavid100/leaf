//! Save through WordCraft; only DOCX and ODT are exposed by this prototype.
use serde_json::json;
use std::path::Path;
use wordcraft_engine::Session;

/// Prevent silent loss through the pinned upstream ODT exporter. The recovery
/// copy is engine-native; this guard applies to document files and autosave.
pub fn requires_docx(session: &Session) -> bool {
    !session.doc.core.category.is_empty()
        || crate::proofing_defaults::odt_loses_inheritance(session)
        || crate::styles::odt_loses_next(session)
        || odt_structure_error(session).is_some()
}

pub fn format_preservation_error(session: &Session, path: &Path) -> Option<&'static str> {
    let is = |ext: &str| {
        path.extension()
            .is_some_and(|e| e.eq_ignore_ascii_case(ext))
    };
    // The engine refuses these; say why in the user's language, before autosave tries.
    if is("docx") && session.doc.has_radio_controls() {
        return Some(wordcraft_gnome::t!(
            "Save as ODT to preserve option button groups. DOCX files cannot keep them editable."
        ));
    }
    if !is("odt") {
        return None;
    }
    if crate::proofing_defaults::odt_loses_inheritance(session) {
        return Some(wordcraft_gnome::t!(
            "Save as DOCX to preserve inherited language and review settings. The current ODT exporter flattens them."
        ));
    }
    if crate::styles::odt_loses_next(session) {
        return Some(wordcraft_gnome::t!(
            "Save as DOCX to preserve the following paragraph style. The current ODT exporter cannot keep it."
        ));
    }
    if let Some(error) = odt_structure_error(session) {
        return Some(error);
    }
    (!session.doc.core.category.is_empty()).then(|| wordcraft_gnome::t!("Save as DOCX to preserve the document category. The current ODT exporter cannot keep it."))
}

fn odt_structure_error(session: &Session) -> Option<&'static str> {
    use wordcraft_doc::{InlineObject, StoryRef, para::COLUMN_BREAK, section::SectionStart};
    if crate::captions::requires_docx(&session.doc) {
        return Some(wordcraft_gnome::t!(
            "Save as DOCX to preserve caption associations and hidden caption text."
        ));
    }
    if crate::pictures::has_linked(&session.doc) {
        return Some(wordcraft_gnome::t!(
            "Save as DOCX to preserve pictures linked to another file. The current ODT exporter cannot keep them."
        ));
    }
    if crate::tables::has_descriptions(&session.doc) {
        return Some(wordcraft_gnome::t!(
            "Save as DOCX to preserve table descriptions. The current ODT exporter cannot keep them."
        ));
    }
    if session.doc.sections().iter().any(|(_, section)| {
        section.gutter != 0.0
            || section.valign != wordcraft_doc::section::PageVAlign::Top
            || section.rtl
            || section.text_direction != wordcraft_doc::props::TextDirection::Horizontal
            || section.line_numbers.is_some()
    }) {
        return Some(wordcraft_gnome::t!(
            "Save as DOCX to preserve the section gutter, alignment, direction or line numbering."
        ));
    }
    if session.doc.sections().iter().skip(1).any(|(_, section)| {
        matches!(
            section.start,
            SectionStart::Continuous
                | SectionStart::EvenPage
                | SectionStart::OddPage
                | SectionStart::NextColumn
        )
    }) || session
        .doc
        .plain_text(StoryRef::Body)
        .contains(COLUMN_BREAK)
    {
        return Some(wordcraft_gnome::t!(
            "Save as DOCX to preserve column breaks and continuous, even-page or odd-page sections."
        ));
    }
    if wordcraft_engine::cmd::review::has_format_changes(&session.doc) {
        return Some(wordcraft_gnome::t!(
            "Save as DOCX to preserve tracked formatting changes. The current ODT exporter cannot keep them."
        ));
    }
    if !wordcraft_engine::cmd::review::move_changes(session).is_empty() {
        return Some(wordcraft_gnome::t!(
            "Save as DOCX to preserve tracked moves. The current ODT exporter cannot keep their association."
        ));
    }
    let (mut equation, mut effects, mut reference, mut toc) = (false, false, false, false);
    for story in
        std::iter::once(StoryRef::Body).chain(session.doc.parts.keys().copied().map(StoryRef::Part))
    {
        for path in session.doc.para_paths(story) {
            for o in &session.doc.para(story, &path).unwrap().objects {
                match o {
                    InlineObject::Equation { linear, math, .. } => {
                        let text = if math.nodes.is_empty() {
                            linear.clone()
                        } else {
                            wordcraft_doc::math::to_linear(&math.nodes)
                        };
                        equation |= !math.omml.is_empty()
                            || math.linear
                            || (!math.nodes.is_empty()
                                && wordcraft_doc::math::parse_linear(&text) != math.nodes);
                    }
                    InlineObject::FieldStart { instr, .. } | InlineObject::Field { instr, .. } => {
                        toc |= instr
                            .split_whitespace()
                            .next()
                            .is_some_and(|name| name.eq_ignore_ascii_case("TOC"));
                        reference |= instr.split_whitespace().next().is_some_and(|s| {
                            [
                                "REF", "PAGEREF", "SEQ", "AUTHOR", "TITLE", "FILENAME", "DATE",
                                "TIME",
                            ]
                            .iter()
                            .any(|name| s.eq_ignore_ascii_case(name))
                        });
                    }
                    InlineObject::Image { fx, .. } => effects |= *fx != Default::default(),
                    _ => {}
                }
            }
        }
    }
    if equation {
        Some(wordcraft_gnome::t!(
            "Save as DOCX to preserve the original equation structure and formatting."
        ))
    } else if reference || toc {
        Some(wordcraft_gnome::t!(
            "Save as DOCX to preserve all table of contents and automatic field options."
        ))
    } else if effects {
        Some(wordcraft_gnome::t!(
            "Save as DOCX to preserve picture effects. The current ODT exporter cannot keep them."
        ))
    } else {
        None
    }
}

pub fn save(session: &mut Session, path: &Path) -> Result<(), String> {
    if let Some(error) = format_preservation_error(session, path) {
        return Err(error.into());
    }
    let ext = path.extension().and_then(|x| x.to_str()).unwrap_or("");
    if !["docx", "odt"].iter().any(|x| ext.eq_ignore_ascii_case(x)) {
        return Err(wordcraft_gnome::t!("Use a .docx or .odt extension").into());
    }
    let path = path
        .to_str()
        .ok_or(wordcraft_gnome::t!("The path is not UTF-8"))?;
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
    let result = match session.run("file.saveAs", &json!({"path":path})) {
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
        return Err(
            wordcraft_gnome::t!("WordCraft did not confirm that the document was saved").into(),
        );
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
    let path = path
        .to_str()
        .ok_or(wordcraft_gnome::t!("The path is not UTF-8"))?;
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
    let folder = crate::comparison::Private::new()?;
    let copy = folder.0.join("copy").with_extension(format);
    export(session, &copy)?;
    std::fs::copy(&copy, path)
        .map(|_| ())
        .map_err(|e| e.to_string())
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
