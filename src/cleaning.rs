//! Remove the spare spaces and empty paragraphs that pasted text often brings.
use serde_json::json;
use wordcraft_doc::{Block, Path, Pos, StoryRef};
use wordcraft_engine::Session;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Cleaned {
    pub spaces: usize,
    pub paragraphs: usize,
}

/// Runs of spaces to delete: all at the ends of the paragraph, all but one elsewhere.
/// Nonbreaking spaces and tabs are deliberate and stay.
fn spare_spaces(text: &str) -> Vec<(usize, usize)> {
    let mut found = Vec::new();
    let mut start = None;
    for (at, c) in text.char_indices().chain([(text.len(), '\0')]) {
        if c == ' ' {
            start.get_or_insert(at);
        } else if let Some(from) = start.take() {
            let keep = usize::from(from > 0 && at < text.len());
            if at > from + keep {
                found.push((from + keep, at));
            }
        }
    }
    found
}

/// Whether deleting this empty paragraph only removes the gap it leaves.
fn is_spare(s: &Session, story: StoryRef, path: &Path) -> bool {
    let Some(p) = s.doc.para(story, path) else {
        return false;
    };
    let sibling = |step: isize| {
        let index = path.last().checked_add_signed(step)?;
        s.doc.block(story, &path.with_last(index))
    };
    let (previous, next) = (sibling(-1), sibling(1));
    let table = |block: Option<&Block>| matches!(block, Some(Block::Table(_)));
    p.text.trim_matches(' ').is_empty()
        && p.section.is_none()
        && p.props.page_break_before != Some(true)
        && matches!(next, Some(Block::Para(_)))
        // The paragraph after a table separates it from the text.
        && !table(previous)
}

/// Clean the selected text, or the whole body without a selection, in one undo step.
pub fn clean(s: &mut Session) -> Result<Cleaned, String> {
    let selection = s.sel.clone();
    let (from, to) = if s.sel.is_collapsed() {
        (s.doc.start_of(StoryRef::Body), s.doc.end_of(StoryRef::Body))
    } else {
        s.sel.ordered()
    };
    let mut done = Cleaned::default();
    let mut spans = Vec::new();
    // From the end, so that earlier positions stay valid.
    for path in s.doc.paths_between(&from, &to).into_iter().rev() {
        let Some(p) = s.doc.para(from.story, &path) else {
            continue;
        };
        let at = |off: usize| Pos {
            story: from.story,
            path: path.clone(),
            off,
        };
        let first = if path == from.path { from.off } else { 0 };
        let last = if path == to.path { to.off } else { p.len() };
        let deleted = p.deleted_ranges();
        // A selection that only touches the paragraph does not include its mark.
        if path != to.path && first == 0 && is_spare(s, from.story, &path) {
            done.spaces += p.len();
            done.paragraphs += 1;
            let next = Pos {
                path: path.with_last(path.last() + 1),
                ..at(0)
            };
            spans.push((at(0), next));
            continue;
        }
        for (a, b) in spare_spaces(&p.text).into_iter().rev() {
            let (a, b) = (a.max(first), b.min(last));
            if a < b && !deleted.iter().any(|gone| gone.start < b && a < gone.end) {
                done.spaces += b - a;
                spans.push((at(a), at(b)));
            }
        }
    }
    if spans.is_empty() {
        return Ok(done);
    }
    crate::operations::atomic(s, crate::t!("Clean Up Text"), |s| {
        for (a, b) in &spans {
            crate::selection::select_range(s, a, b)?;
            // One step for all: the history could not hold one for each and what was before them.
            s.join_next_undo();
            s.run("text.delete", &json!({}))
                .map_err(|e| e.to_string())?;
        }
        Ok(())
    })?;
    // Return near where the person was.
    let near = s.doc.clamp(&selection.focus);
    s.sel = wordcraft_engine::Selection::caret(near);
    Ok(done)
}
