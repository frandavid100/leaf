//! Document references use WordCraft's canonical stories, fields and history.
use serde_json::json;
use wordcraft_doc::{
    PartKind, Pos, StoryRef,
    para::{InlineObject, NoteKind},
};
use wordcraft_engine::Session;

/// Turn every footnote into an endnote, or the other way round.
pub fn convert_notes(s: &mut Session, to_endnotes: bool) -> Result<(), String> {
    use wordcraft_doc::PartKind;
    let from = if to_endnotes {
        PartKind::Footnote
    } else {
        PartKind::Endnote
    };
    if !s.doc.parts.values().any(|part| part.kind == from) {
        return Err(if to_endnotes {
            wordcraft_gnome::t!("The document has no footnotes")
        } else {
            wordcraft_gnome::t!("The document has no endnotes")
        }
        .into());
    }
    let to = if to_endnotes { "endnote" } else { "footnote" };
    s.run("references.convertNotes", &serde_json::json!({"to": to}))
        .map(|_| ())
        .map_err(|e| e.to_string())
}
pub fn insert_footnote(s: &mut Session) -> Result<(), String> {
    if s.sel.focus.story != StoryRef::Body {
        return Err(wordcraft_gnome::t!(
            "Place the cursor in the document body to insert a footnote."
        )
        .into());
    }
    s.run("references.footnote", &json!({}))
        .map_err(|e| e.to_string())?;
    Ok(())
}

pub fn footnote_refs(s: &Session) -> Vec<(Pos, u32)> {
    s.doc
        .para_paths(StoryRef::Body)
        .into_iter()
        .flat_map(|path| {
            let p = s.doc.para(StoryRef::Body, &path).unwrap();
            p.object_offsets()
                .into_iter()
                .filter_map(move |off| match p.object_at(off) {
                    Some(InlineObject::NoteRef {
                        kind: NoteKind::Footnote,
                        id,
                        ..
                    }) => Some((
                        Pos {
                            story: StoryRef::Body,
                            path: path.clone(),
                            off,
                        },
                        *id,
                    )),
                    _ => None,
                })
        })
        .collect()
}

/// Whether the cursor is beside the number of a footnote in the text.
pub fn at_footnote(s: &Session) -> bool {
    footnote_refs(s).iter().any(|(pos, _)| beside(s, pos))
}

fn beside(s: &Session, pos: &Pos) -> bool {
    let focus = &s.sel.focus;
    pos.path == focus.path
        && pos.story == focus.story
        && (pos.off == focus.off || pos.off + wordcraft_doc::para::OBJ.len_utf8() == focus.off)
}

/// Whether the cursor is in the text of a footnote.
pub fn in_footnote(s: &Session) -> bool {
    matches!(s.sel.focus.story, StoryRef::Part(id)
        if s.doc.parts.get(&id).is_some_and(|part| part.kind == PartKind::Footnote))
}

pub fn open_footnote(s: &mut Session, next: bool) -> Result<(), String> {
    let refs = footnote_refs(s);
    let current = match s.sel.focus.story {
        StoryRef::Part(id) => refs
            .iter()
            .find(|(_, note)| *note == id)
            .map(|(p, _)| p.clone()),
        StoryRef::Body => Some(s.sel.focus.clone()),
    };
    let target = if next {
        refs.iter()
            .find(|(p, _)| current.as_ref().is_some_and(|c| p > c))
            .or(refs.first())
    } else {
        refs.iter().find(|(p, _)| beside(s, p))
    };
    let (_, id) = target.ok_or(wordcraft_gnome::t!(
        "Select a footnote reference, or use Next Footnote."
    ))?;
    let pos = s.doc.end_of(StoryRef::Part(*id));
    crate::selection::set_caret(s, &pos, false)
}

pub fn return_to_reference(s: &mut Session) -> Result<(), String> {
    let StoryRef::Part(id) = s.sel.focus.story else {
        return Err(wordcraft_gnome::t!("Place the cursor in a footnote first.").into());
    };
    if s.doc
        .parts
        .get(&id)
        .is_none_or(|p| p.kind != PartKind::Footnote)
    {
        return Err(wordcraft_gnome::t!("Place the cursor in a footnote first.").into());
    }
    let (mut pos, _) = footnote_refs(s)
        .into_iter()
        .find(|(_, note)| *note == id)
        .ok_or(wordcraft_gnome::t!(
            "The footnote reference could not be found."
        ))?;
    pos.off += wordcraft_doc::para::OBJ.len_utf8();
    crate::selection::set_caret(s, &pos, false)
}

/// Run `update` leaving citations and bibliographies as their application wrote them. The engine
/// reads one source of each citation, so it would take the others out of the text, and it writes
/// fewer styles and kinds of source than Word. Without sources it has no citation to write again.
pub(crate) fn keeping_citations<T>(s: &mut Session, update: impl FnOnce(&mut Session) -> T) -> T {
    fn is_bibliography(o: &InlineObject) -> bool {
        matches!(o, InlineObject::Field { instr, .. } | InlineObject::FieldStart { instr, .. }
            if instr.trim_start().starts_with("BIBLIOGRAPHY"))
    }
    let each = |s: &mut Session, change: &mut dyn FnMut(&mut bool)| {
        for path in s.doc.para_paths(StoryRef::Body) {
            // The others stay shared with the document's copies.
            let has = s
                .doc
                .para(StoryRef::Body, &path)
                .is_some_and(|p| p.objects.iter().any(is_bibliography));
            if has && let Ok(p) = s.doc.para_mut(StoryRef::Body, &path) {
                for o in p.objects.iter_mut().filter(|o| is_bibliography(o)) {
                    if let InlineObject::Field { locked, .. }
                    | InlineObject::FieldStart { locked, .. } = o
                    {
                        change(locked);
                    }
                }
            }
        }
    };
    if s.doc.sources.is_empty() {
        return update(s);
    }
    let sources = std::mem::take(&mut s.doc.sources);
    let mut locks = Vec::new();
    each(s, &mut |locked| locks.push(std::mem::replace(locked, true)));
    let result = update(s);
    let mut locks = locks.into_iter();
    each(s, &mut |locked| *locked = locks.next().unwrap_or(*locked));
    s.doc.sources = sources;
    result
}

pub fn update(s: &mut Session) -> Result<(), String> {
    let before = s.doc.clone();
    let snap = s.edit_snapshot();
    let mark = s.undo_mark();
    s.checkpoint(wordcraft_gnome::t!("Update References"));
    let result = keeping_citations(s, |s| {
        s.join_next_undo();
        s.run("references.updateFields", &json!({"all":true}))
            .map_err(|e| e.to_string())?;
        if s.doc.para_paths(StoryRef::Body).iter().any(|path| {
            s.doc.para(StoryRef::Body, path).is_some_and(|p| p.object_offsets().iter().any(|off|
                matches!(p.object_at(*off), Some(InlineObject::Field { instr, .. }) if instr.trim_start().starts_with("TOC "))))
        }) {
            s.join_next_undo();
            s.run("references.updateToc", &json!({})).map_err(|e| e.to_string())?;
            // The regenerated contents can move reference targets onto new pages.
            s.join_next_undo();
            s.run("references.updateFields", &json!({"all":true})).map_err(|e| e.to_string())?;
        }
        Ok(())
    });
    if result.is_err() || s.doc == before {
        s.restore(snap);
    } else {
        s.merge_undo_since(mark);
    }
    result
}

/// A caption belongs only to an explicitly selected picture or the targeted table.
pub fn caption_kind(s: &Session) -> Option<&'static str> {
    if crate::pictures::selected(s).is_some() {
        Some("Figure")
    } else if crate::tables::in_table(s) {
        Some("Table")
    } else {
        None
    }
}
pub fn insert_caption(s: &mut Session) -> Result<(), String> {
    crate::captions::set_visible(s, true)
}

pub fn insert_field(s: &mut Session, instr: &str) -> Result<(), String> {
    s.run("insert.field", &json!({"instr":instr}))
        .map_err(|e| e.to_string())?;
    Ok(())
}

fn derived_field(instr: &str) -> bool {
    let field = wordcraft_engine::cmd::references::FieldCode::parse(instr);
    // AUTHOR/TITLE with a literal argument are setters in the public engine.
    // Automatic display refresh must not overwrite the user's metadata.
    if matches!(field.name.as_str(), "AUTHOR" | "TITLE") && !field.args.is_empty() {
        return false;
    }
    matches!(
        field.name.as_str(),
        "REF"
            | "PAGEREF"
            | "SEQ"
            | "STYLEREF"
            | "TOC"
            | "PAGE"
            | "NUMPAGES"
            | "AUTHOR"
            | "TITLE"
            | "FILENAME"
    )
}

/// Whether the automatic refresh recomputes a field. `ranged` is a field read from a file with
/// its result as ordinary text.
fn refreshed_field(instr: &str, ranged: bool) -> bool {
    let field = wordcraft_engine::cmd::references::FieldCode::parse(instr);
    derived_field(instr) && !(field.name == "TOC" && (ranged || field.is_table_of_figures()))
}

/// Check canonical blocks before cloning a Session; ordinary documents need no refresh.
fn has_derived_fields(doc: &wordcraft_doc::Document) -> bool {
    fn in_blocks(blocks: &wordcraft_doc::Blocks) -> bool {
        blocks.iter().any(|block| match &**block {
            wordcraft_doc::Block::Para(p) => p.objects.iter().any(|object| {
                matches!(object, InlineObject::Field { instr, .. } | InlineObject::FieldStart { instr, .. } if derived_field(instr))
            }),
            wordcraft_doc::Block::Table(table) => table.rows.iter().any(|row| row.cells.iter().any(|cell| in_blocks(&cell.blocks))),
        })
    }
    in_blocks(&doc.body) || doc.parts.values().any(|part| in_blocks(&part.blocks))
}

/// Refresh only document-derived values. Other fields retain their values and locks.
/// Generated values are recomputed after source Undo/Redo without adding a history step.
pub fn refresh_derived(s: &mut Session) -> Result<bool, String> {
    let Some(mut probe) = derived_probe(s) else {
        return Ok(false);
    };
    if !compute_derived(&mut probe)? {
        return Ok(false);
    }
    apply_derived(s, probe);
    Ok(true)
}

/// A separate session holding a copy of the document, on which derived values
/// can be recomputed without touching the live session. `None` when the
/// document has no derived fields. The probe can be moved to a worker thread.
pub fn derived_probe(s: &Session) -> Option<Session> {
    if !has_derived_fields(&s.doc) {
        return None;
    }
    let mut probe = Session::new(s.doc.clone());
    probe.sel = s.sel.clone();
    probe.page_hint = s.page_hint;
    probe.path = s.path.clone();
    probe.pending = s.pending.clone();
    s.share_pages(&mut probe);
    Some(probe)
}

/// Recomputes derived values on a probe from `derived_probe`.
/// Returns whether anything changed.
pub fn compute_derived(probe: &mut Session) -> Result<bool, String> {
    refresh_derived_inner(probe)
}

/// Installs a probe's recomputed values in the live session.
/// The caller must make sure the live document has not changed since the probe
/// was taken.
pub fn apply_derived(s: &mut Session, probe: Session) {
    // Derived values are recomputable document data, not a separate user edit.
    // Keep the engine's source undo/redo stacks intact, including redo after Undo.
    let dirty = s.dirty;
    s.doc = probe.doc;
    s.sel = probe.sel;
    s.touch();
    s.dirty = dirty;
}

/// Whether a paragraph has a field that refreshing leaves as it is.
fn keeps_a_field(p: &wordcraft_doc::Paragraph) -> bool {
    p.objects.iter().any(|o| match o {
        InlineObject::Field { instr, .. } => !refreshed_field(instr, false),
        InlineObject::FieldStart { instr, .. } => !refreshed_field(instr, true),
        _ => false,
    })
}

fn refresh_derived_inner(s: &mut Session) -> Result<bool, String> {
    let snapshot = s.edit_snapshot();
    let before = s.doc.clone();
    let selection = s.sel.clone();
    let mark = s.undo_mark().saturating_sub(1);
    let pending = s.pending.clone();
    let hint = s.page_hint;
    // Lock non-derived fields while invoking the canonical public update command.
    // An index read from a file is locked too: rebuilding it replaces the entries its author
    // may have edited, and saving a small correction must not do that. The page numbers in it
    // are fields of their own and still follow the text; Update rebuilds the entries.
    let stories: Vec<_> = std::iter::once(StoryRef::Body)
        .chain(s.doc.parts.keys().copied().map(StoryRef::Part))
        .collect();
    let mut locks = Vec::new();
    for story in &stories {
        for path in s.doc.para_paths(*story) {
            // The others stay shared with the document this is a copy of.
            if !s.doc.para(*story, &path).is_some_and(keeps_a_field) {
                continue;
            }
            let p = s.doc.para_mut(*story, &path).map_err(|e| e.to_string())?;
            for o in &mut p.objects {
                let ranged = matches!(o, InlineObject::FieldStart { .. });
                if let InlineObject::Field { instr, locked, .. }
                | InlineObject::FieldStart { instr, locked, .. } = o
                {
                    if !refreshed_field(instr, ranged) {
                        locks.push(*locked);
                        *locked = true;
                    }
                }
            }
        }
    }
    // Recomputed values are not the reader's edits: with change tracking on, saving would add
    // tracked changes to the document that nobody made. A document protected to track every
    // change would turn tracking back on.
    let tracking = std::mem::take(&mut s.doc.settings.track_changes);
    let only_tracked = s.doc.settings.protection.as_deref() == Some("trackedChanges");
    let protection = only_tracked
        .then(|| s.doc.settings.protection.take())
        .flatten();
    let result = update(s);
    s.doc.settings.track_changes = tracking;
    if only_tracked {
        s.doc.settings.protection = protection;
    }
    if result.is_err() {
        s.restore(snapshot);
        s.pending = pending;
        s.page_hint = hint;
        // A protected document refuses the update, not the save: its values stay as they were.
        if s.doc.settings.protection.is_some() {
            return Ok(false);
        }
        return result.map(|_| false);
    }
    let mut locks = locks.into_iter();
    for story in &stories {
        for path in s.doc.para_paths(*story) {
            if !s.doc.para(*story, &path).is_some_and(keeps_a_field) {
                continue;
            }
            let p = s.doc.para_mut(*story, &path).map_err(|e| e.to_string())?;
            for o in &mut p.objects {
                let ranged = matches!(o, InlineObject::FieldStart { .. });
                if let InlineObject::Field { instr, locked, .. }
                | InlineObject::FieldStart { instr, locked, .. } = o
                {
                    if !refreshed_field(instr, ranged) {
                        *locked = locks.next().unwrap_or(*locked);
                    }
                }
            }
        }
    }
    if s.doc == before {
        s.restore(snapshot);
        s.pending = pending;
        s.page_hint = hint;
        return Ok(false);
    }
    // Regenerating the table can insert or remove entry paragraphs ahead of the caret. The tables
    // kept as they were, above or below, move nothing.
    let delta = s.doc.body.len() as isize - before.body.len() as isize;
    let toc_end = before
        .body
        .iter()
        .position(|b| b.as_para().is_some_and(holds_toc))
        .map(|start| toc_end(&before, start));
    let shift = |mut p: Pos| {
        if p.story == StoryRef::Body
            && let Some(i) = p.path.0.first_mut()
        {
            if toc_end.is_some_and(|end| *i as usize > end) {
                *i = (*i as isize + delta).max(0) as u32;
            }
        }
        s.doc.clamp(&p)
    };
    s.sel = wordcraft_engine::Selection {
        anchor: shift(selection.anchor),
        focus: shift(selection.focus),
    };
    s.pending = pending;
    s.page_hint = hint;
    s.merge_undo_since(mark);
    Ok(true)
}

pub fn toc_at(s: &Session, pos: &Pos) -> bool {
    let mut probe = Session::new(s.doc.clone());
    probe.sel = wordcraft_engine::Selection::caret(pos.clone());
    wordcraft_engine::cmd::references::caret_in_toc(&probe)
}

/// Insert a table of contents at the caret. A document that has one gets another, and the
/// first stays as it is: an explicit Create operation never edits an existing table.
pub fn insert_toc(s: &mut Session, args: &serde_json::Value) -> Result<(), String> {
    let mut args = args.clone();
    args["add"] = json!(true);
    s.run("references.toc", &args)
        .map(|_| ())
        .map_err(|e| e.to_string())
}

/// The tables of contents that can be edited, in document order: where each one's field is and
/// its instruction. Not the tables of figures.
fn toc_fields(s: &Session) -> Vec<(Pos, String)> {
    let mut fields = Vec::new();
    for path in s.doc.para_paths(StoryRef::Body) {
        let Some(p) = s.doc.para(StoryRef::Body, &path) else {
            continue;
        };
        for (off, object) in p.objects_with_offsets() {
            if let InlineObject::Field {
                instr,
                locked: false,
                ..
            }
            | InlineObject::FieldStart {
                instr,
                locked: false,
                ..
            } = object
            {
                let f = wordcraft_engine::cmd::references::FieldCode::parse(instr);
                if f.name == "TOC" && !f.is_table_of_figures() {
                    fields.push((
                        Pos {
                            story: StoryRef::Body,
                            path: path.clone(),
                            off,
                        },
                        instr.clone(),
                    ));
                }
            }
        }
    }
    fields
}

pub fn toc_field(s: &Session) -> Option<(Pos, String)> {
    toc_fields(s).into_iter().next()
}

/// The table of contents that holds `pos`: where its field is and its instruction.
pub fn toc_field_at(s: &Session, pos: &Pos) -> Option<(Pos, String)> {
    let (start, end) = toc_span_at(s, pos)?;
    toc_fields(s)
        .into_iter()
        .find(|(at, _)| start.path <= at.path && at.path <= end.path)
}

/// Give the table of contents whose field is at `at` another instruction, and rebuild it.
pub fn edit_toc(s: &mut Session, at: &Pos, code: &str, title: Option<&str>) -> Result<(), String> {
    let missing = || {
        String::from(wordcraft_gnome::t!(
            "The table of contents could not be found."
        ))
    };
    // Rebuilding the tables above moves this one, but not its place among them.
    let nth = toc_fields(s)
        .iter()
        .position(|(field, _)| field == at)
        .ok_or_else(missing)?;
    let snapshot = s.edit_snapshot();
    let mark = s.undo_mark();
    let result = (|| {
        // The field around the entries of a table read from a file holds the caret past its start.
        let around = |p: &wordcraft_doc::Paragraph| {
            matches!(p.object_at(at.off), Some(InlineObject::FieldStart { .. }))
        };
        let mut inside = at.clone();
        if s.doc.para_at(at).is_some_and(around) {
            inside.off += wordcraft_doc::para::OBJ.len_utf8();
        }
        crate::selection::set_caret(s, &inside, false)?;
        s.run("fields.setCode", &json!({"code":code}))
            .map_err(|e| e.to_string())?;
        if let Some(title) = title {
            if let Some((at, _)) = toc_fields(s).into_iter().nth(nth) {
                if s.doc
                    .para_at(&at)
                    .is_some_and(|p| p.props.style.as_deref() == Some("TOCHeading"))
                {
                    let start = Pos {
                        off: 0,
                        ..at.clone()
                    };
                    crate::selection::select_range(s, &start, &at)?;
                    s.join_next_undo();
                    s.run("text.insert", &json!({"text":title}))
                        .map_err(|e| e.to_string())?;
                }
            }
        }
        Ok(())
    })();
    if result.is_err() {
        s.restore(snapshot)
    } else {
        s.merge_undo_since(mark)
    }
    result
}

/// Canonical TOC span: generated entries belong to their TOC field; imported
/// range fields retain their own explicit boundaries. Styles alone are not a TOC.
pub fn toc_spans(s: &Session) -> Vec<(Pos, Pos)> {
    // Asked again on every key: most documents have no field to look into.
    if !any_field(&s.doc.body) {
        return Vec::new();
    }
    let mut spans = Vec::new();
    for range in s.doc.field_ranges(StoryRef::Body) {
        let field = wordcraft_engine::cmd::references::FieldCode::parse(&range.instr);
        if field.name == "TOC" && !field.is_table_of_figures() {
            spans.push((range.start, range.end));
        }
    }
    for (start, block) in s.doc.body.iter().enumerate() {
        if !block.as_para().is_some_and(holds_toc) {
            continue;
        }
        let end = toc_end(&s.doc, start);
        let a = Pos::body(start, 0);
        let z = Pos::body(end, s.doc.body[end].as_para().unwrap().len());
        spans.push((a, z));
    }
    spans
}

fn any_field(blocks: &wordcraft_doc::Blocks) -> bool {
    blocks.iter().any(|block| match &**block {
        wordcraft_doc::Block::Para(p) => p.objects.iter().any(|object| {
            matches!(
                object,
                InlineObject::Field { .. } | InlineObject::FieldStart { .. }
            )
        }),
        wordcraft_doc::Block::Table(t) => t
            .rows
            .iter()
            .flat_map(|row| &row.cells)
            .any(|cell| any_field(&cell.blocks)),
    })
}

/// Whether the paragraph holds a table of contents as the engine makes it: a field, with the
/// entries in the paragraphs below.
fn holds_toc(p: &wordcraft_doc::Paragraph) -> bool {
    p.objects.iter().any(|object| {
        let InlineObject::Field { instr, .. } = object else {
            return false;
        };
        let field = wordcraft_engine::cmd::references::FieldCode::parse(instr);
        field.name == "TOC" && !field.is_table_of_figures()
    })
}

/// The last entry of the table of contents whose field is in paragraph `start`. The field of
/// another table, right below, is where this one ends.
fn toc_end(doc: &wordcraft_doc::Document, start: usize) -> usize {
    let entry = |p: &wordcraft_doc::Paragraph| {
        let style = p.props.style.as_deref();
        style.is_some_and(|st| st.starts_with("TOC") && st != "TOCHeading")
            && !p.objects.iter().any(|object| {
                matches!(object, InlineObject::FieldStart { instr, .. }
                    if wordcraft_engine::cmd::references::FieldCode::parse(instr).name == "TOC")
            })
    };
    let below = doc.body.iter().skip(start + 1);
    start + below.take_while(|b| b.as_para().is_some_and(entry)).count()
}

/// Canonical TOC membership for adapters without a retained view index.
pub fn toc_span_at(s: &Session, pos: &Pos) -> Option<(Pos, Pos)> {
    if pos.story != StoryRef::Body {
        return None;
    }
    toc_spans(s)
        .into_iter()
        .find(|(start, end)| start <= pos && pos <= end)
}

/// Whether `pos` is in an index that `update` rebuilds: a table of contents or of figures.
pub fn in_index(s: &Session, pos: &Pos) -> bool {
    toc_span_at(s, pos).is_some()
        || pos.story == StoryRef::Body
            && figure_tables(s)
                .iter()
                .any(|r| r.start <= *pos && *pos <= r.end)
}

/// Whether [`update`] has an index to rebuild.
pub fn has_index(s: &Session) -> bool {
    toc_field(s).is_some() || !figure_tables(s).is_empty()
}

fn figure_tables(s: &Session) -> Vec<wordcraft_doc::FieldRange> {
    let figures = |r: &wordcraft_doc::FieldRange| {
        !r.locked
            && wordcraft_engine::cmd::references::FieldCode::parse(&r.instr).is_table_of_figures()
    };
    let mut ranges = s.doc.field_ranges(StoryRef::Body);
    ranges.retain(figures);
    ranges
}

/// Follow the stored hyperlink/bookmark, never the cached page number or title.
pub fn toc_destination(s: &Session, pos: &Pos) -> Option<String> {
    toc_span_at(s, pos)?;
    let (_, _, url) = crate::links::range_at(s, pos)?;
    let name = url.strip_prefix('#')?;
    s.doc
        .bookmarks()
        .iter()
        .any(|(n, _)| n == name)
        .then_some(url)
}

#[cfg(test)]
mod worker_tests {
    #[test]
    fn probe_can_move_to_a_worker_thread() {
        fn assert_send<T: Send>() {}
        assert_send::<wordcraft_engine::Session>();
    }
}
