//! Read-only revision snapshots and targeted public WordCraft review commands.
use serde_json::{Value, json};
use wordcraft_doc::Pos;
use wordcraft_engine::Session;
#[derive(Clone, Debug, PartialEq)]
pub struct Change {
    pub start: Pos,
    pub end: Pos,
    pub kind: String,
    pub author: String,
    pub text: String,
    pub description: String,
    raw: Value,
    /// The document's own changes when this one joins several.
    parts: Vec<Change>,
}
impl Change {
    fn is_text(&self) -> bool {
        matches!(self.kind.as_str(), "insert" | "delete" | "replace") && !self.text.is_empty()
    }
    /// The text a replacement takes away and the text it puts in its place.
    pub fn replacement(&self) -> Option<(String, String)> {
        let joined = |kind: &str| {
            let parts = self.parts.iter().filter(|part| part.kind == kind);
            parts.map(|part| part.text.as_str()).collect::<String>()
        };
        (self.kind == "replace").then(|| (joined("delete"), joined("insert")))
    }
    /// Whether `next` goes on where this change ends: the document starts a new change with
    /// every second of typing, and another one for the text that was typed over.
    fn continues_in(&self, next: &Change) -> bool {
        self.is_text()
            && next.is_text()
            && self.author == next.author
            && self.end == next.start
            && (self.kind == next.kind || !(self.text.contains('\n') || next.text.contains('\n')))
    }
    fn join(&mut self, next: Change) {
        if self.parts.is_empty() {
            self.parts.push(self.clone());
        }
        self.end = next.end.clone();
        self.text.push_str(&next.text);
        if self.kind != next.kind {
            self.kind = "replace".into();
        }
        self.parts.push(next);
    }
}
/// The tracked changes as the person made them, in document order.
pub fn changes(s: &mut Session) -> Result<Vec<Change>, String> {
    let mut joined: Vec<Change> = Vec::new();
    for change in recorded(s)? {
        // A formatting change can share the text of the change before it.
        let last = joined.iter_mut().rev().find(|c| c.is_text());
        match last.filter(|last| last.continues_in(&change)) {
            Some(last) => last.join(change),
            None => joined.push(change),
        }
    }
    Ok(joined)
}
/// The tracked changes as the document keeps them.
fn recorded(s: &mut Session) -> Result<Vec<Change>, String> {
    let value = s
        .run("review.changes", &json!({}))
        .map_err(|e| e.to_string())?;
    value
        .as_array()
        .ok_or("Invalid revision list")?
        .iter()
        .map(|v| {
            Ok(Change {
                start: serde_json::from_value(v["start"].clone()).map_err(|e| e.to_string())?,
                end: serde_json::from_value(v["end"].clone()).map_err(|e| e.to_string())?,
                kind: v["kind"].as_str().unwrap_or("").into(),
                author: v["author"].as_str().unwrap_or("").into(),
                text: v["text"].as_str().unwrap_or("").into(),
                description: v["description"].as_str().unwrap_or("").into(),
                raw: v.clone(),
                parts: Vec::new(),
            })
        })
        .collect()
}
pub fn select(s: &mut Session, change: &Change) -> Result<(), String> {
    if !changes(s)?.iter().any(|c| c == change) {
        return Err(crate::t!("This change is out of date. Refresh Review.").into());
    }
    crate::selection::select_range(s, &change.start, &change.end)
}
/// Accept or reject this change alone, with everything it joins.
pub fn resolve(s: &mut Session, change: &Change, accept: bool) -> Result<(), String> {
    if change.parts.is_empty() {
        return resolve_one(s, change, accept);
    }
    let label = if accept {
        crate::t!("Accept")
    } else {
        crate::t!("Reject")
    };
    crate::operations::atomic(s, label, |s| {
        // From the end, so the ones before stay where they are.
        for part in change.parts.iter().rev() {
            resolve_one(s, part, accept)?;
        }
        Ok(())
    })
}
/// Text and formatting changes can share their range, so the engine is told which one it is,
/// not what is selected.
fn resolve_one(s: &mut Session, change: &Change, accept: bool) -> Result<(), String> {
    let Some(index) = recorded(s)?.iter().position(|c| c == change) else {
        return Err(crate::t!("This change is out of date. Refresh Review.").into());
    };
    let original = s.edit_snapshot();
    let result = s
        .run(
            if accept {
                "review.accept"
            } else {
                "review.reject"
            },
            &json!({ "change": index }),
        )
        .map(|_| ())
        .map_err(|e| e.to_string());
    if result.is_err() {
        s.restore(original);
    }
    result
}

/// Whether the page marks the tracked changes, or shows the text as it would be with all of
/// them accepted. Only the view changes, never the document.
pub fn marked(s: &Session) -> bool {
    s.view.show_markup
}
pub fn set_marked(s: &mut Session, marked: bool) -> Result<(), String> {
    let value = if marked { "allMarkup" } else { "noMarkup" };
    s.run("review.markup", &json!({ "value": value }))
        .map(|_| ())
        .map_err(|e| e.to_string())
}

/// Accept or reject every tracked change of the document, in one undo step.
pub fn resolve_all(s: &mut Session, accept: bool) -> Result<(), String> {
    let command = if accept {
        "review.acceptAll"
    } else {
        "review.rejectAll"
    };
    s.run(command, &json!({}))
        .map(|_| ())
        .map_err(|e| e.to_string())
}
