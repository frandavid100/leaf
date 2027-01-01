//! Mutaciones del documento ejecutadas exclusivamente por WordCraft.
//! No usamos GtkTextBuffer para remaquetar DOCX.
use serde_json::json;
use wordcraft_doc::Pos;
use wordcraft_engine::{CmdError, Session};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Edit {
    Insert(String),
    Paragraph,
    LineBreak,
    Backspace,
    Delete,
    DeleteWordBack,
    DeleteWordForward,
    /// A tab, or the next level at the start of a list item.
    Tab,
    /// The previous list level, or less indent.
    BackTab,
    NonBreakingSpace,
    /// A symbol or emoji, exactly as given: automatic corrections do not touch it.
    Symbol(String),
    /// A date already written as text.
    Date(String),
    MoveParagraphUp,
    MoveParagraphDown,
    Paste(String),
    Undo,
    Redo,
}

/// Returns true only when the document revision changes (not for edits
/// rejected in read-only mode). Applying an edit never writes to disk.
pub fn apply(session: &mut Session, edit: Edit) -> Result<bool, String> {
    let rev = session.rev();
    // With a selection the word keys delete it, following the same rules as the plain keys.
    let edit = match edit {
        Edit::DeleteWordBack if !session.sel.is_collapsed() => Edit::Backspace,
        Edit::DeleteWordForward if !session.sel.is_collapsed() => Edit::Delete,
        edit => edit,
    };
    let moves = match edit {
        Edit::Tab => crate::list_levels::tab_moves(session),
        Edit::BackTab => crate::list_levels::all_items(session),
        _ => false,
    };
    if moves && !crate::tables::in_table(session) {
        crate::list_levels::step(session, edit == Edit::Tab)?;
        return Ok(session.rev() != rev);
    }
    let (command, args) = match edit {
        Edit::Insert(text) if text == "\"" => {
            let quote = crate::autocorrect::spanish_quote(session).unwrap_or('"');
            ("text.insert", json!({"text": quote.to_string()}))
        }
        Edit::Insert(text) if !text.is_empty() => ("text.insert", json!({"text": text})),
        Edit::Insert(_) => return Ok(false),
        Edit::Paragraph => ("text.newParagraph", json!({})),
        Edit::LineBreak => ("text.lineBreak", json!({})),
        Edit::Backspace => ("text.backspace", json!({})),
        Edit::Delete => ("text.delete", json!({})),
        Edit::DeleteWordBack => ("text.deleteWordBack", json!({})),
        Edit::DeleteWordForward => ("text.deleteWordForward", json!({})),
        Edit::Tab => ("text.tab", json!({})),
        Edit::BackTab => ("text.backTab", json!({})),
        Edit::NonBreakingSpace => ("text.nbsp", json!({})),
        Edit::Symbol(text) => ("insert.symbol", json!({"char": text})),
        Edit::Date(text) => {
            // The engine copies what is between single quotes as it is.
            let format = format!("'{}'", text.replace('\'', "''"));
            ("insert.dateTime", json!({"format": format}))
        }
        Edit::MoveParagraphUp => ("para.moveUp", json!({})),
        Edit::MoveParagraphDown => ("para.moveDown", json!({})),
        Edit::Paste(text) if !text.is_empty() => ("edit.pasteText", json!({"text": text})),
        Edit::Paste(_) => return Ok(false),
        Edit::Undo => ("edit.undo", json!({})),
        Edit::Redo => ("edit.redo", json!({})),
    };
    if matches!(command, "text.deleteWordBack" | "text.deleteWordForward")
        && let Some((start, end)) = word_with_its_space(session, command == "text.deleteWordBack")
    {
        crate::operations::atomic(session, crate::t!("Delete Word"), |s| {
            let length = |s: &Session| s.doc.para_at(&start).map_or(0, |p| p.len());
            let before = length(s);
            let back = command == "text.deleteWordBack";
            let (command, from, to) = if back {
                ("text.backspace", &end, &start)
            } else {
                ("text.delete", &start, &end)
            };
            crate::selection::select_range(s, from, to)?;
            s.run(command, &json!({})).map_err(|e| e.to_string())?;
            // What track changes keeps is stepped over, so the next press goes on from there.
            let kept = (end.off - start.off).saturating_sub(before - length(s));
            if !back && kept > 0 {
                let off = start.off + kept;
                crate::selection::set_caret(
                    s,
                    &Pos {
                        off,
                        ..start.clone()
                    },
                    false,
                )?;
            }
            Ok(())
        })?;
        return Ok(session.rev() != rev);
    }
    if matches!(command, "text.delete" | "text.backspace") && crate::drawings::several(session) {
        crate::drawings::delete(session)?;
        return Ok(session.rev() != rev);
    }
    if matches!(command, "text.delete" | "text.backspace")
        && let Some((start, end)) = whole_paragraphs(session)
    {
        delete_whole_paragraphs(session, command, &start, &end)?;
        return Ok(session.rev() != rev);
    }
    if matches!(command, "para.moveUp" | "para.moveDown") && session.sel.focus.path.cell().is_some()
    {
        // The engine would move the whole table.
        return Ok(false);
    }
    match session.run(command, &args) {
        // Nothing to do at the start or end of the text, and nothing to report.
        Err(CmdError::Failed(reason))
            if matches!(command, "para.moveUp" | "para.moveDown")
                && reason.starts_with("already at the") => {}
        Err(error) => return Err(error.to_string()),
        Ok(_) => {}
    }
    Ok(session.rev() != rev)
}

/// What a word key deletes when the engine's own command would leave two spaces in a row or
/// join two words. `None` leaves the deletion to the engine.
fn word_with_its_space(s: &Session, back: bool) -> Option<(Pos, Pos)> {
    let caret = &s.sel.focus;
    let paragraph = s.doc.para_at(caret)?;
    let text = &paragraph.text;
    let (before, after) = (text.get(..caret.off)?, text.get(caret.off..)?);
    let (from, to) = if back {
        let from = paragraph.word_start(caret.off);
        // "one two| three" keeps one of the two spaces around the word.
        let doubled = before[..from].ends_with(' ')
            && after.starts_with(' ')
            && !before[from..].trim().is_empty();
        (from, caret.off + usize::from(doubled))
    } else {
        // "one| two three" deletes the next word, not only the space before it.
        let spaces = after.len() - after.trim_start_matches(' ').len();
        let mut to = paragraph.word_end(caret.off + spaces);
        if caret.off > 0 && !before.ends_with(char::is_whitespace) {
            let end = text[..to].trim_end_matches(' ').len();
            if end > caret.off {
                to = end;
            }
        }
        (caret.off, to)
    };
    let engine = if back {
        (paragraph.word_start(caret.off), caret.off)
    } else {
        (caret.off, paragraph.word_end(caret.off))
    };
    let at = |off| Pos {
        off,
        ..caret.clone()
    };
    (from < to && (from, to) != engine).then(|| (at(from), at(to)))
}

/// The selection when it runs from the start of a paragraph with content to the start of a
/// later one in the same container, as a triple click does. Tracked deletions keep the
/// paragraphs, and table cells and column selections have their own deletion rules.
fn whole_paragraphs(s: &Session) -> Option<(Pos, Pos)> {
    if s.doc.settings.track_changes || s.column_segments().is_some() || s.cell_range().is_some() {
        return None;
    }
    let (start, end) = s.sel.ordered();
    (start.story == end.story
        && start.off == 0
        && end.off == 0
        && start.path != end.path
        && start.path.parent() == end.path.parent()
        && s.doc.para_at(&start).is_some_and(|p| !p.is_empty()))
    .then_some((start, end))
}

/// WordCraft keeps the first paragraph's format when a deletion joins two paragraphs, unless
/// that paragraph is already empty. Empty it first, as deleting by hand in two steps does, so
/// the paragraph that stays keeps its own format (#152). Both deletions are one undo step.
fn delete_whole_paragraphs(
    s: &mut Session,
    command: &str,
    start: &Pos,
    end: &Pos,
) -> Result<(), String> {
    let label = s.registry.get(command).map_or("Delete", |spec| spec.label);
    let text_end = Pos {
        off: s.doc.para_at(start).map_or(0, |p| p.len()),
        ..start.clone()
    };
    crate::operations::atomic(s, label, |s| {
        for to in [&text_end, end] {
            crate::selection::select_range(s, start, to)?;
            s.run(command, &json!({})).map_err(|e| e.to_string())?;
        }
        Ok(())
    })
}
