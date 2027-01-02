//! Bookmarks and comment threads backed exclusively by public WordCraft APIs.
//! These values are read-only snapshots for the sidebar, never a second model.
use serde_json::json;
use wordcraft_doc::{InlineObject, Pos, StoryRef};
use wordcraft_engine::Session;

#[derive(Clone, Debug, PartialEq)]
pub struct Comment {
    pub id: u32,
    pub parent: Option<u32>,
    pub author: String,
    pub date: String,
    pub text: String,
    pub resolved: bool,
    pub anchor: Option<Pos>,
}

pub fn bookmarks(session: &Session) -> Vec<String> {
    session
        .doc
        .bookmarks()
        .into_iter()
        .filter_map(|(name, _)| (!name.starts_with('_')).then_some(name))
        .collect()
}

pub fn can_bookmark(session: &Session) -> bool {
    session.sel.anchor.story == StoryRef::Body
        && session.sel.focus.story == StoryRef::Body
        && session.doc.settings.protection.is_none()
}

pub fn can_comment(session: &Session) -> bool {
    !matches!(
        session.doc.settings.protection.as_deref(),
        Some("readOnly" | "forms")
    )
}

pub fn add_bookmark(session: &mut Session, name: &str) -> Result<(), String> {
    let name = name.trim();
    if !can_bookmark(session) {
        return Err(wordcraft_gnome::t!(
            "Bookmarks can only be added to the editable document body."
        )
        .into());
    }
    if name.starts_with('_') || !wordcraft_engine::cmd::insert::bookmark_name_ok(name) {
        return Err(wordcraft_gnome::t!("Use a name beginning with a letter, with letters, numbers or underscores, and at most 40 characters.").into());
    }
    // Upstream replaces duplicate names. The UI must not silently move an existing mark.
    let exists = std::iter::once(StoryRef::Body)
        .chain(session.doc.parts.keys().copied().map(StoryRef::Part))
        .any(|story| {
            session.doc.para_paths(story).iter().any(|path| {
                session.doc.para(story, path).is_some_and(|p| {
                    p.objects.iter().any(|o| {
                matches!(o, wordcraft_doc::InlineObject::BookmarkStart { name: n } if n == name)
            })
                })
            })
        });
    if exists {
        return Err(wordcraft_gnome::t!("A bookmark with this name already exists.").into());
    }
    command(session, "insert.bookmark", json!({"name": name}))
}

pub fn delete_bookmark(session: &mut Session, name: &str) -> Result<(), String> {
    command(session, "insert.deleteBookmark", json!({"name": name}))
}

pub fn goto_bookmark(session: &mut Session, name: &str) -> Result<(), String> {
    command(session, "edit.goto", json!({"bookmark": name}))
}

pub fn comments(session: &Session) -> Vec<Comment> {
    wordcraft_engine::cmd::review::comment_list(session)
        .into_iter()
        .filter_map(|(id, anchor)| {
            let c = session.doc.comments.get(&id)?;
            Some(Comment {
                id,
                anchor,
                parent: c.parent,
                author: c.author.clone(),
                date: c.date.clone(),
                resolved: c.resolved,
                text: session.doc.plain_text(StoryRef::Part(c.part)),
            })
        })
        .collect()
}

/// Replies inherit their parent's anchor. Broken/cyclic imported threads are safe.
pub fn comment_anchor(session: &Session, id: u32) -> Option<Pos> {
    let list = comments(session);
    anchor_in(&list, id)
}

pub fn anchor_in(list: &[Comment], id: u32) -> Option<Pos> {
    let mut at = id;
    let mut seen = std::collections::HashSet::new();
    while seen.insert(at) {
        let c = list.iter().find(|c| c.id == at)?;
        if let Some(anchor) = &c.anchor {
            return Some(anchor.clone());
        }
        at = c.parent?;
    }
    None
}

pub fn thread_root(list: &[Comment], id: u32) -> u32 {
    let mut at = id;
    let mut seen = std::collections::HashSet::new();
    while seen.insert(at) {
        let Some(parent) = list
            .iter()
            .find(|c| c.id == at)
            .and_then(|c| c.parent)
            .filter(|p| list.iter().any(|c| c.id == *p))
        else {
            return at;
        };
        at = parent;
    }
    seen.into_iter().min().unwrap_or(id)
}

/// All matching threads in reading order, including overlapping comment ranges.
pub fn threads_at(session: &Session, pos: &Pos) -> Vec<u32> {
    let list = comments(session);
    let mut matches = Vec::new();
    for c in &list {
        let Some(anchor) = &c.anchor else { continue };
        if anchor.story != pos.story || anchor > pos {
            continue;
        }
        let end = session
            .doc
            .para_paths(anchor.story)
            .into_iter()
            .skip_while(|p| p != &anchor.path)
            .find_map(|path| {
                let p = session.doc.para(anchor.story, &path)?;
                let off = p.objects_with_offsets().find_map(|(off, o)| {
                    matches!(o,wordcraft_doc::InlineObject::CommentEnd{id}if *id==c.id)
                        .then_some(off)
                })?;
                Some(Pos {
                    story: anchor.story,
                    path,
                    off,
                })
            });
        if end.as_ref().is_some_and(|end| pos < end) {
            let root = thread_root(&list, c.id);
            if !matches.contains(&root) {
                matches.push(root);
            }
        }
    }
    matches
}

pub fn goto_comment(session: &mut Session, id: u32) -> Result<(), String> {
    let list = comments(session);
    let mut anchor = anchor_in(&list, id).ok_or(wordcraft_gnome::t!(
        "This comment has no visible anchor in the document."
    ))?;
    let root = list
        .iter()
        .find(|c| c.anchor.as_ref() == Some(&anchor))
        .map(|c| c.id)
        .unwrap_or(id);
    anchor.off += wordcraft_doc::para::OBJ.len_utf8();
    let end = session
        .doc
        .para_paths(anchor.story)
        .into_iter()
        .skip_while(|p| *p != anchor.path)
        .find_map(|path| {
            let para = session.doc.para(anchor.story, &path)?;
            let off = para.objects_with_offsets().find_map(|(off, object)| {
                (matches!(object, wordcraft_doc::InlineObject::CommentEnd { id } if *id == root)
                    && (path != anchor.path || off >= anchor.off))
                    .then_some(off)
            })?;
            Some(Pos {
                story: anchor.story,
                path,
                off,
            })
        })
        .unwrap_or_else(|| anchor.clone());
    crate::selection::select_range(session, &anchor, &end)
}

/// The words a comment is about, on one line. Empty when it marks a place without text.
pub fn comment_quote(session: &Session, comment: &Comment) -> String {
    let Some(at) = &comment.anchor else {
        return String::new();
    };
    let Some(p) = session.doc.para(at.story, &at.path) else {
        return String::new();
    };
    let end = p
        .objects_with_offsets()
        .find_map(|(off, o)| {
            matches!(o, InlineObject::CommentEnd { id } if *id == comment.id).then_some(off)
        })
        .unwrap_or(p.text.len());
    quote(p.text.get(at.off..end).unwrap_or_default())
}

/// The words selected for a new comment, as the comment will show them.
pub fn selection_quote(session: &Session) -> String {
    quote(&session.selected_text())
}

fn quote(text: &str) -> String {
    text.replace(wordcraft_doc::para::OBJ, "")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

/// What a comment written with nothing selected is about: the paragraph of the caret, and its words.
/// A word alone, which is what the engine takes, says little of what the comment is about.
pub fn paragraph(session: &Session) -> Option<(Pos, Pos, String)> {
    let at = &session.sel.focus;
    if !session.sel.is_collapsed() || at.story != StoryRef::Body {
        return None;
    }
    let text = &session.doc.para_at(at)?.text;
    let said = quote(text);
    let [start, end] = [0, text.len()].map(|off| Pos { off, ..at.clone() });
    (!said.is_empty()).then_some((start, end, said))
}

/// A thread in the order it is read: the comment and every reply below it.
pub fn thread(list: &[Comment], root: u32) -> Vec<Comment> {
    let mut seen = std::collections::HashSet::new();
    let mut stack = vec![root];
    let mut thread = Vec::new();
    while let Some(id) = stack.pop() {
        if !seen.insert(id) {
            continue;
        }
        thread.extend(list.iter().find(|c| c.id == id).cloned());
        stack.extend(
            list.iter()
                .rev()
                .filter(|c| c.parent == Some(id))
                .map(|c| c.id),
        );
    }
    thread
}

fn nonempty(text: &str) -> Result<(), String> {
    if text.trim().is_empty() {
        Err(wordcraft_gnome::t!("Enter some comment text.").into())
    } else {
        Ok(())
    }
}

/// Where a new comment goes. Word ignores the ones anchored inside a note, a text box, a header
/// or a footer ([MS-OI29500], on ISO 29500-1 17.13.4.5), and they would be lost once it saves the file. One written
/// in a note or a text box goes on its mark in the text; `None` is the selection itself.
pub fn comment_place(session: &Session) -> Result<Option<(Pos, Pos)>, String> {
    let StoryRef::Part(part) = session.sel.focus.story else {
        return Ok(None);
    };
    for path in session.doc.para_paths(StoryRef::Body) {
        let Some(p) = session.doc.para(StoryRef::Body, &path) else {
            continue;
        };
        let holds = |o: &InlineObject| match o {
            InlineObject::NoteRef { id, .. } => *id == part,
            o => o.text_boxes().contains(&part),
        };
        if let Some((off, _)) = p.objects_with_offsets().find(|(_, o)| holds(o)) {
            let start = Pos {
                story: StoryRef::Body,
                path,
                off,
            };
            let end = Pos {
                off: off + wordcraft_doc::para::OBJ.len_utf8(),
                ..start.clone()
            };
            return Ok(Some((start, end)));
        }
    }
    Err(wordcraft_gnome::t!("Word documents can't have comments here. Add it in the text.").into())
}

pub fn add_comment(session: &mut Session, text: &str) -> Result<(), String> {
    nonempty(text)?;
    let writing = session.sel.clone();
    let place = comment_place(session)?;
    let moved = place.is_some();
    if let Some((start, end)) = place {
        crate::selection::select_range(session, &start, &end)?;
    }
    let result = command(session, "review.newComment", json!({"text": text}));
    if moved {
        session.sel = writing;
    }
    result
}

pub fn edit_comment(session: &mut Session, id: u32, text: &str) -> Result<(), String> {
    nonempty(text)?;
    command(
        session,
        "review.editComment",
        json!({"id": id, "text": text}),
    )
}

pub fn reply(session: &mut Session, id: u32, text: &str) -> Result<(), String> {
    nonempty(text)?;
    command(session, "review.reply", json!({"id": id, "text": text}))
}

pub fn resolve(session: &mut Session, id: u32, value: bool) -> Result<(), String> {
    command(
        session,
        "review.resolveComment",
        json!({"id": id, "value": value}),
    )
}

pub fn delete_comment(session: &mut Session, id: u32) -> Result<(), String> {
    command(session, "review.deleteComment", json!({"id": id}))
}

fn command(session: &mut Session, id: &str, params: serde_json::Value) -> Result<(), String> {
    session
        .run(id, &params)
        .map(|_| ())
        .map_err(|e| e.to_string())
}
