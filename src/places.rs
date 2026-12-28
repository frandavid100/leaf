//! Where the caret was in each document, so it can be reopened there.
//! Kept with Leaf's state, never inside the document.
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use wordcraft_doc::{Pos, StoryRef};
use wordcraft_engine::Session;

const LIMIT: usize = 200;

fn file() -> PathBuf {
    let recovery = crate::preferences::recovery_root();
    recovery
        .parent()
        .unwrap_or(&recovery)
        .join("reading-places.json")
}

fn key(path: &Path) -> Option<String> {
    Some(path.canonicalize().ok()?.to_str()?.to_owned())
}

/// Entries from oldest to newest.
fn read() -> Vec<Value> {
    std::fs::read(file())
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default()
}

fn write(entries: &[Value]) -> std::io::Result<()> {
    let target = file();
    if let Some(folder) = target.parent() {
        std::fs::create_dir_all(folder)?;
    }
    let temporary = target.with_extension(format!("{}.tmp", std::process::id()));
    std::fs::write(&temporary, json!(entries).to_string())?;
    std::fs::rename(temporary, target)
}

/// Remember the caret of a document that is being closed. The start needs no entry.
pub fn remember(session: &Session, path: &Path) {
    let Some(name) = key(path) else { return };
    let caret = &session.sel.focus;
    if caret.story != StoryRef::Body {
        return;
    }
    let mut entries = read();
    let before = entries.len();
    entries.retain(|entry| entry["file"] != name.as_str());
    if *caret != session.doc.start_of(StoryRef::Body) {
        entries.push(json!({"file": name, "block": caret.path.0, "offset": caret.off}));
    } else if entries.len() == before {
        return;
    }
    let extra = entries.len().saturating_sub(LIMIT);
    // A lost place is not worth interrupting the person who closes a document.
    let _ = write(&entries[extra..]);
}

/// Put the caret back. The file may have changed since, so a place that no longer
/// exists is ignored.
pub fn restore(session: &mut Session, path: &Path) -> bool {
    let place = key(path).and_then(|name| {
        let entry = read()
            .into_iter()
            .find(|entry| entry["file"] == name.as_str())?;
        let block: Vec<u32> = serde_json::from_value(entry["block"].clone()).ok()?;
        let off = usize::try_from(entry["offset"].as_u64()?).ok()?;
        Some(Pos {
            story: StoryRef::Body,
            path: wordcraft_doc::Path(block),
            off,
        })
    });
    let Some(place) = place else { return false };
    let exists = session
        .doc
        .para_at(&place)
        .is_some_and(|p| p.text.is_char_boundary(place.off));
    exists && crate::selection::set_caret(session, &place, false).is_ok()
}

pub fn forget_all() {
    let _ = std::fs::remove_file(file());
}
