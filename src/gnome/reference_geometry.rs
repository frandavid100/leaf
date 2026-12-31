//! Disposable TOC ranges, indexed once per canonical document revision.
use super::*;

#[derive(Default)]
pub(super) struct TocCache {
    identity: Option<(u64, u64)>,
    spans: Vec<(Pos, Pos)>,
    /// The last place asked about that was in no table of contents, with its document and how
    /// many blocks that had.
    outside: Option<(u64, usize, Pos)>,
}

impl TocCache {
    pub(super) fn clear(&mut self) {
        *self = Self::default();
    }

    pub(super) fn at(&mut self, session: &Session, position: &Pos) -> Option<(Pos, Pos)> {
        if position.story != wordcraft_doc::StoryRef::Body {
            return None;
        }
        let identity = (session.document_id(), session.rev());
        if self.identity != Some(identity) {
            perf_count("toc_lookup_scans", 1);
            self.spans = wordcraft_gnome::references::toc_spans(session);
            self.identity = Some(identity);
        }
        let span = self
            .spans
            .iter()
            .find(|(start, end)| start <= position && position <= end)
            .cloned();
        self.outside = span.is_none().then(|| {
            (
                session.document_id(),
                session.doc.body.len(),
                position.clone(),
            )
        });
        span
    }

    /// Whether a letter typed at `position` went to a paragraph known to be in no table: it
    /// can't have made one of it without more blocks, so the document needn't be read again before showing it.
    fn typed_outside(&self, session: &Session, position: &Pos) -> bool {
        self.outside
            .as_ref()
            .is_some_and(|(document, blocks, last)| {
                *document == session.document_id()
                    && *blocks == session.doc.body.len()
                    && last.story == position.story
                    && last.path == position.path
            })
    }
}

pub(super) fn cached_toc_span(ui: &Ui, session: &Session, position: &Pos) -> Option<(Pos, Pos)> {
    if ui.typing.get() && ui.toc_cache.borrow().typed_outside(session, position) {
        return None;
    }
    ui.toc_cache.borrow_mut().at(session, position)
}
