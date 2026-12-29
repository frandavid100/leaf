//! Read-only, bounded filename suggestions for the native save chooser.
use std::path::Path;
use wordcraft_engine::Session;

/// Keep complete UTF-8 characters and leave room for extensions on common filesystems.
fn stem(text: &str) -> Option<String> {
    let mut result = String::new();
    let mut space = false;
    for c in text.chars() {
        if c.is_whitespace() || c.is_control() || "/\\:*?\"<>|".contains(c) {
            space = !result.is_empty();
            continue;
        }
        if result.len() + c.len_utf8() + usize::from(space) > 180 {
            break;
        }
        if space {
            result.push(' ');
            space = false;
        }
        result.push(c);
    }
    let result = result.trim_matches([' ', '.']);
    (!result.is_empty()).then(|| result.to_owned())
}

/// Existing files use a copy suffix; unnamed documents use metadata, then a heading.
/// This never changes document metadata, selection or history.
pub fn suggestion(session: &Session, source: Option<&Path>, docx: bool) -> String {
    let title = stem(&session.doc.core.title);
    let name = source
        .and_then(Path::file_stem)
        .and_then(|s| s.to_str())
        .and_then(stem)
        .or(title)
        .or_else(|| {
            crate::navigation::headings(&session.doc)
                .iter()
                .find_map(|h| stem(&h.text))
        })
        .unwrap_or_else(|| crate::t!("Document").into());
    let own = source.and_then(|path| {
        let odt = path
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("odt"));
        odt.then_some("odt")
            .or_else(|| crate::simple_formats::format(path))
    });
    let ext = own.filter(|_| !docx).unwrap_or("docx");
    // A Markdown or RTF file saved as a Word document is not a copy with the same name.
    let same = !docx || source.is_some_and(|path| crate::simple_formats::format(path).is_none());
    let name = if same && source.is_some_and(|path| !crate::is_imported(path)) {
        copy_of(&name)
    } else {
        name
    };
    format!("{name}.{ext}")
}

/// The name of a copy of this document.
pub fn copy_of(name: &str) -> String {
    crate::i18n::interpolate(crate::t!("{name} — Copy"), &[("name", name.to_owned())])
}

/// The document portal gives a sandboxed application one file on its own, without its folder.
pub fn in_document_portal(path: &Path) -> bool {
    path.starts_with("/run/flatpak/doc")
        || (path.starts_with("/run/user")
            && path
                .components()
                .nth(4)
                .is_some_and(|c| c.as_os_str() == "doc"))
}

/// The file to write when the save dialog returned `chosen`. `offered` is the extension the
/// suggested name had and `format` the one of the format picked from the list. Picking another
/// format wins over the suggested name, and typing a known extension wins over the list.
pub fn target(chosen: &Path, offered: &str, format: &str) -> std::path::PathBuf {
    let typed = chosen
        .extension()
        .map(|e| e.to_string_lossy().to_lowercase())
        .filter(|e| ["docx", "odt", "rtf", "md", "markdown"].contains(&e.as_str()));
    match typed.as_deref() {
        Some(typed) if format == offered || typed == format => chosen.to_path_buf(),
        Some(_) => chosen.with_extension(format),
        // "Report v1.2" has no extension: it only looks as if it had one.
        None => {
            let mut name = chosen.file_name().unwrap_or_default().to_os_string();
            name.push(format!(".{format}"));
            chosen.with_file_name(name)
        }
    }
}

/// Give a file another name in the same folder. The extension stays, because it says what
/// the file contains, and an existing file is never replaced.
pub fn rename(path: &Path, name: &str) -> Result<std::path::PathBuf, String> {
    let extension = path.extension().map(|e| e.to_string_lossy().into_owned());
    let mut name = name.trim().to_owned();
    if let Some(extension) = &extension {
        let suffix = format!(".{}", extension.to_lowercase());
        if name.to_lowercase().ends_with(&suffix) {
            name.truncate(name.len() - suffix.len());
        }
    }
    let name = name.trim();
    if name.is_empty() || name.starts_with('.') || name.contains(['/', '\0']) {
        return Err(crate::t!("This name cannot be used for a file.").into());
    }
    // Renaming it there can lose it.
    if in_document_portal(path) {
        return Err(crate::t!(
            "Leaf only has access to this file, not to its folder. Use Save As to give it another name."
        )
        .into());
    }
    let target = path.with_file_name(match &extension {
        Some(extension) => format!("{name}.{extension}"),
        None => name.to_owned(),
    });
    if target == path {
        return Ok(target);
    }
    if target.symlink_metadata().is_ok() {
        return Err(crate::t!("There is already a file with this name.").into());
    }
    std::fs::rename(path, &target).map_err(|e| {
        crate::i18n::interpolate(crate::t!("Could Not Rename: {e}"), &[("e", e.to_string())])
    })?;
    Ok(target)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn title_is_safe_and_read_only() {
        let mut s = crate::sample_session();
        s.doc.core.title = " . / Plan:\n日本語\\2026? . ".into();
        let before = (
            s.rev(),
            s.undo_depth(),
            s.sel.clone(),
            s.doc.core.title.clone(),
        );
        assert_eq!(suggestion(&s, None, false), "Plan 日本語 2026.docx");
        assert_eq!(
            before,
            (
                s.rev(),
                s.undo_depth(),
                s.sel.clone(),
                s.doc.core.title.clone()
            )
        );
    }

    #[test]
    fn first_heading_is_used_when_title_is_empty() {
        let mut s = Session::new(wordcraft_doc::Document::from_text("Lesson plan\nBody"));
        s.run("para.style", &serde_json::json!({"style":"Heading1"}))
            .unwrap();
        let before = (s.rev(), s.undo_depth(), s.sel.clone());
        assert_eq!(suggestion(&s, None, false), "Lesson plan.docx");
        s.doc.core.title = "Title takes precedence".into();
        assert_eq!(suggestion(&s, None, false), "Title takes precedence.docx");
        assert_eq!(before, (s.rev(), s.undo_depth(), s.sel.clone()));
    }

    #[test]
    fn bounded_unicode_and_copy_format() {
        let mut s = Session::new(wordcraft_doc::Document::new());
        s.doc.core.title = "界".repeat(300);
        let name = suggestion(&s, None, false);
        assert!(name.len() <= 185);
        assert_eq!(name.chars().filter(|c| *c == '界').count(), 60);
        assert!(suggestion(&s, Some(Path::new("/tmp/Original.odt")), false).ends_with(".odt"));
        assert!(suggestion(&s, Some(Path::new("/tmp/Original.odt")), true).ends_with(".docx"));
        assert_eq!(
            suggestion(&s, Some(Path::new("/tmp/Notes.txt")), false),
            "Notes.docx"
        );
        let rtf = Some(Path::new("/tmp/Notes.rtf"));
        assert_eq!(
            suggestion(&s, rtf, false),
            format!("{}.rtf", copy_of("Notes"))
        );
        assert_eq!(suggestion(&s, rtf, true), "Notes.docx");
        s.doc.core.title = "../\\\n..".into();
        assert_eq!(
            suggestion(&s, None, false),
            format!("{}.docx", crate::t!("Document"))
        );
    }

    #[test]
    fn the_chosen_format_and_a_typed_extension_decide_the_file() {
        // Compared as paths, because Windows joins the name with its own separator.
        let check = |chosen: &str, offered, format, expected: &str| {
            let file = target(Path::new(chosen), offered, format);
            assert_eq!(file.as_path(), Path::new(expected));
        };
        check("/a/Report.docx", "docx", "docx", "/a/Report.docx");
        check("/a/Report.docx", "docx", "odt", "/a/Report.odt");
        check("/a/Report.odt", "docx", "docx", "/a/Report.odt");
        check("/a/Report", "docx", "odt", "/a/Report.odt");
        check("/a/Report.docx", "docx", "md", "/a/Report.md");
        check("/a/Report.markdown", "md", "md", "/a/Report.markdown");
        check("/a/Report.md", "md", "docx", "/a/Report.docx");
        check("/a/Report v1.2", "docx", "docx", "/a/Report v1.2.docx");
    }
}
