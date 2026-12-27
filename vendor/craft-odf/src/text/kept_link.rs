//! Leaf: what was kept from the file ([`craft_wordmodel::kept`]), found again at the save.
//!
//! WordCraft 0.22 turns the document this crate reads into its own model and back for a save,
//! and neither way carries [`Document::kept`]: every save then writes the whole file from the
//! model, losing what the model has no place for. [`Document::passthrough`] does make both
//! trips, so the reader leaves a ticket there and keeps the markup here, for as long as a
//! document (or an undo step of one) holds the ticket. The writer still uses the markup only
//! where the model is as it was read. A ticket from another run of the app finds nothing, and
//! the document is written from the model.

use std::borrow::Cow;
use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError, Weak};

use craft_wordmodel::kept::{Kept, fingerprint};
use craft_wordmodel::{Block, Blocks, Document, Paragraph};

/// `Document::passthrough` key of the ticket.
pub(super) const TICKET: &str = "leaf-odf-kept";

struct Entry {
    ticket: Weak<Vec<u8>>,
    kept: Kept,
    /// The `rev`s of the paragraphs sharing each fingerprint a `twin_wraps` entry has, in
    /// document order: `rev`s don't survive the trips, the order does.
    twins: HashMap<u64, Vec<u64>>,
}

static ENTRIES: Mutex<Vec<Entry>> = Mutex::new(Vec::new());
static NEXT: AtomicU64 = AtomicU64::new(0);

/// Leaves a ticket in `doc` for the markup it keeps, once it is read.
pub(super) fn store(doc: &mut Document) {
    let Some(k) = doc.kept.of("odt") else { return };
    let twins = twins(doc, k.twin_wraps.keys().map(|(fp, _)| *fp).collect());
    let mut salt = [0u8; 16];
    if getrandom::fill(&mut salt).is_err() {
        return;
    }
    let ticket = Arc::new(format!("{:032x}-{}", u128::from_le_bytes(salt), NEXT.fetch_add(1, Ordering::Relaxed)).into_bytes());
    let mut entries = ENTRIES.lock().unwrap_or_else(PoisonError::into_inner);
    entries.retain(|e| e.ticket.strong_count() > 0);
    entries.push(Entry { ticket: Arc::downgrade(&ticket), kept: doc.kept.clone(), twins });
    drop(entries);
    doc.passthrough.insert(TICKET.into(), ticket);
}

/// `doc` with the markup its ticket stands for, when it doesn't hold any itself.
pub(super) fn restored(doc: &Document) -> Cow<'_, Document> {
    if doc.kept.get().is_some() {
        return Cow::Borrowed(doc);
    }
    let Some(ticket) = doc.passthrough.get(TICKET) else { return Cow::Borrowed(doc) };
    let found = {
        let entries = ENTRIES.lock().unwrap_or_else(PoisonError::into_inner);
        entries.iter().find(|e| e.ticket.upgrade().is_some_and(|t| t == *ticket)).map(|e| (e.kept.clone(), e.twins.clone()))
    };
    let Some((mut kept, then)) = found else { return Cow::Borrowed(doc) };
    if !then.is_empty()
        && let Some(k) = kept.get_mut()
    {
        // The nth of as many equal paragraphs is still the nth. With one more or less there is
        // no telling which was which.
        let now = twins(doc, then.keys().copied().collect());
        let wraps = std::mem::take(&mut k.twin_wraps);
        k.twin_wraps = wraps
            .into_iter()
            .filter_map(|((fp, rev), wrap)| {
                let (then, now) = (then.get(&fp)?, now.get(&fp)?);
                let nth = then.iter().position(|r| *r == rev)?;
                (then.len() == now.len()).then(|| now.get(nth).map(|rev| ((fp, *rev), wrap))).flatten()
            })
            .collect();
    }
    let mut doc = doc.clone();
    doc.kept = kept;
    Cow::Owned(doc)
}

fn twins(doc: &Document, of: std::collections::HashSet<u64>) -> HashMap<u64, Vec<u64>> {
    let mut out: HashMap<u64, Vec<u64>> = HashMap::new();
    if !of.is_empty() {
        let mut add = |p: &Paragraph| {
            let fp = fingerprint(p);
            if of.contains(&fp) {
                out.entry(fp).or_default().push(p.rev);
            }
        };
        paragraphs(&doc.body, 0, &mut add);
        for part in doc.parts.values() {
            paragraphs(&part.blocks, 0, &mut add);
        }
    }
    out
}

fn paragraphs(blocks: &Blocks, depth: usize, add: &mut dyn FnMut(&Paragraph)) {
    for b in blocks {
        match &**b {
            Block::Para(p) => add(p),
            Block::Table(t) if depth < craft_flow::MAX_DEPTH => {
                for c in t.rows.iter().flat_map(|r| &r.cells) {
                    paragraphs(&c.blocks, depth + 1, add);
                }
            }
            Block::Table(_) => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TWINS: &str = concat!(
        r#"<?xml version="1.0"?><office:document xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" "#,
        r#"xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0" office:version="1.3" "#,
        r#"office:mimetype="application/vnd.oasis.opendocument.text"><office:body><office:text><text:p>Twin</text:p>"#,
        r#"<text:section text:name="A"><text:p>Twin</text:p></text:section><text:p>End</text:p></office:text></office:body></office:document>"#
    );

    fn content(doc: &Document) -> String {
        super::super::tests::content_of(&super::super::export(doc).unwrap())
    }

    /// `doc` as it comes back from another model: nothing kept, every paragraph a new one.
    fn carried(doc: &Document) -> Document {
        let mut doc = doc.clone();
        doc.kept = Kept::default();
        for b in &mut doc.body {
            if let Block::Para(p) = Arc::make_mut(b) {
                p.touch();
            }
        }
        doc
    }

    #[test]
    fn a_document_from_another_model_is_written_as_read() {
        let doc = super::super::import_flat(TWINS.as_bytes()).unwrap();
        let read = content(&doc);
        assert!(read.contains(r#"<text:section text:name="A">"#), "{read}");
        assert!(!read.contains(TICKET));
        assert_eq!(content(&carried(&doc)), read);
        // Edited, the rest is still written as read, around the right one of two equal paragraphs.
        let mut edited = carried(&doc);
        edited.body.pop();
        let edited = content(&edited);
        assert_eq!(edited.split("<text:section").next(), read.split("<text:section").next());
        assert!(!edited.contains("End"));
    }

    #[test]
    fn a_wrapper_goes_to_no_paragraph_when_its_twins_changed() {
        let mut doc = carried(&super::super::import_flat(TWINS.as_bytes()).unwrap());
        doc.body.remove(0);
        assert!(!content(&doc).contains("<text:section"), "which of the two is left can't be told");
    }

    #[test]
    fn markup_is_held_only_while_a_document_has_its_ticket() {
        let held = |t: &[u8]| {
            ENTRIES.lock().unwrap_or_else(PoisonError::into_inner).iter().any(|e| e.ticket.upgrade().is_some_and(|x| *x == t))
        };
        let first = super::super::import_flat(TWINS.as_bytes()).unwrap();
        let ticket = first.passthrough.get(TICKET).unwrap().to_vec();
        let undo = carried(&first);
        drop(first);
        assert!(held(&ticket));
        drop(undo);
        assert!(!held(&ticket));
        let next = super::super::import_flat(TWINS.as_bytes()).unwrap();
        assert_ne!(**next.passthrough.get(TICKET).unwrap(), ticket);
        // A ticket kept in a file from another run stands for nothing.
        let mut stale = carried(&next);
        stale.passthrough.insert(TICKET.into(), Arc::new(ticket));
        assert!(matches!(restored(&stale), Cow::Borrowed(_)));
    }
}
