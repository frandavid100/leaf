//! Tracked changes (ODF 1.3 §5.5): the changed regions, deleted content and the insertions open
//! around the text.

use super::{Attrs, Body, FBlock, HashMap, Inline, MAX_OPEN_INSERTIONS, MAX_REGIONS, Para, RevMark, RevisionKind, get, local};

/// A `text:changed-region` read from `text:tracked-changes`.
#[derive(Default)]
pub(in crate::text) struct Region {
    pub(in crate::text) kind: Option<RevisionKind>,
    /// Sequence number: tells regions by the same author at the same time apart.
    pub(in crate::text) id: u32,
    pub(in crate::text) author: String,
    pub(in crate::text) date: String,
    /// Leaf: who inserted what this region deletes, and when (LibreOffice writes both).
    pub(in crate::text) under: Option<(String, String)>,
    /// A deletion's deleted paragraphs and tables.
    pub(in crate::text) blocks: Vec<FBlock>,
}

impl Region {
    pub(in crate::text) fn mark(&self) -> RevMark {
        RevMark { author: self.author.trim().to_string(), date: self.date.trim().to_string(), id: Some(self.id) }
    }
}

/// Reader state saved while a deletion's content is read into its own container.
pub(in crate::text) struct DelState {
    pub(in crate::text) containers: usize,
    pub(in crate::text) tables: usize,
    pub(in crate::text) cells: usize,
    pub(in crate::text) lists_saved: usize,
    pub(in crate::text) fmt: usize,
    pub(in crate::text) lists: Vec<(Option<String>, bool)>,
    pub(in crate::text) item_used: Vec<bool>,
    /// Insertions open inside the deleted content (text inserted, then deleted).
    pub(in crate::text) ins: Vec<(String, RevMark)>,
}

/// A `text:change-start` (`start`) or `text:change-end` (attributes `a`) among the changes of
/// `kind` open (insertions, or format changes): unknown ids, other kinds' marks, ends without a
/// start and starts past [`MAX_OPEN_INSERTIONS`] are ignored.
pub(in crate::text) fn change_mark(regions: &HashMap<String, Region>, open: &mut Vec<(String, RevMark)>, kind: RevisionKind, start: bool, a: &Attrs) {
    let Some(id) = get(a, "text:change-id") else { return };
    if !start {
        if let Some(k) = open.iter().position(|(o, _)| o == id) {
            open.remove(k);
        }
        return;
    }
    if let Some(r) = regions.get(id).filter(|r| r.kind == Some(kind))
        && open.len() < MAX_OPEN_INSERTIONS
        && !open.iter().any(|(o, _)| o == id)
    {
        open.push((id.to_string(), r.mark()));
    }
}

/// Leaf: the text of `blocks` deleted by `mark`, and inserted by `under` before.
fn mark_deleted(blocks: &mut [FBlock], mark: &RevMark, under: Option<&RevMark>, depth: usize) {
    for b in blocks {
        match b {
            FBlock::Para(p) => {
                // What can't say that it is deleted (a comment, a content control) is left out.
                p.inlines.retain(|i| matches!(i, Inline::Text(..) | Inline::Field { .. } | Inline::Note { .. } | Inline::Ruby { .. } | Inline::Anchor(_)) || i.is_object());
                let mut k = 0;
                while let Some(i) = p.inlines.get(k) {
                    if i.is_object() && k.checked_sub(1).and_then(|k| p.inlines.get(k)).is_none_or(|i| i.marks_object().is_none()) {
                        p.inlines.extend(Inline::object_mark(None, Some(mark.clone())));
                        p.inlines.get_mut(k..).unwrap_or_default().rotate_right(1);
                        k += 1;
                    }
                    k += 1;
                }
                for i in &mut p.inlines {
                    if let Inline::Text(_, f) | Inline::Field { fmt: f, .. } | Inline::Note { fmt: f, .. } | Inline::Ruby { fmt: f, .. } = i {
                        f.del = Some(mark.clone());
                        f.ins = f.ins.take().or_else(|| under.cloned());
                    }
                }
                if depth > 0 {
                    p.mark_del = Some(Box::new(mark.clone()));
                }
            }
            FBlock::Table(t) if depth < super::model::MAX_DEPTH => {
                for c in t.rows.iter_mut().flatten() {
                    mark_deleted(&mut c.blocks, mark, under, depth + 1);
                }
            }
            FBlock::Table(_) => {}
        }
    }
}

impl Body<'_> {
    /// An element inside `text:tracked-changes`, outside deleted content.
    pub(in crate::text) fn tracked_start(&mut self, q: &str, a: &Attrs) {
        match local(q) {
            "changed-region" if self.region.is_none() && self.region_count < MAX_REGIONS => {
                // ODF 1.3 names it by `xml:id`; `text:id` is the older name, kept beside it.
                let id = get(a, "text:id").or_else(|| get(a, "xml:id")).unwrap_or_default().to_string();
                let r = Region { id: self.region_count as u32, ..Default::default() };
                self.region_count += 1;
                self.region = Some((id, r));
            }
            "insertion" | "deletion" | "format-change" if self.region.as_ref().is_some_and(|(_, r)| r.kind.is_none()) => {
                let kind = match local(q) {
                    "insertion" => RevisionKind::Insert,
                    "deletion" => RevisionKind::Delete,
                    _ => RevisionKind::Format,
                };
                if let Some((_, r)) = &mut self.region {
                    r.kind = Some(kind);
                }
                if kind == RevisionKind::Delete {
                    self.containers.push(Vec::new());
                    self.del = Some(DelState {
                        containers: self.containers.len(),
                        tables: self.tables.len(),
                        cells: self.cells.len(),
                        lists_saved: self.lists_saved.len(),
                        fmt: self.fmt.len(),
                        lists: std::mem::take(&mut self.lists),
                        item_used: std::mem::take(&mut self.item_used),
                        ins: Vec::new(),
                    });
                }
            }
            "insertion" if self.region.as_ref().is_some_and(|(_, r)| r.kind == Some(RevisionKind::Delete) && r.under.is_none()) => {
                if let Some((_, r)) = &mut self.region {
                    r.under = Some(Default::default());
                }
            }
            "change-info" if self.region.is_some() => self.info_at = Some(self.depth),
            _ => self.skip = 1,
        }
    }

    /// End a deletion's content: its paragraphs go to the region being read.
    pub(in crate::text) fn close_deletion(&mut self) {
        if self.del.is_none() {
            return;
        }
        self.end_para();
        let Some(d) = self.del.take() else { return };
        let base = d.containers.saturating_sub(1).min(self.containers.len());
        let blocks: Vec<FBlock> = self.containers.split_off(base).into_iter().flatten().collect();
        if self.containers.is_empty() {
            self.containers.push(Vec::new());
        }
        self.tables.truncate(d.tables);
        self.cells.truncate(d.cells);
        self.cell_repeat.truncate(d.cells);
        self.cell_styled.truncate(d.cells);
        self.cell_behind.truncate(d.cells);
        self.formulas.truncate(d.cells);
        self.cell_tops.truncate(d.cells);
        self.lists_saved.truncate(d.lists_saved);
        self.fmt.truncate(d.fmt);
        self.lists = d.lists;
        self.item_used = d.item_used;
        self.frame = None;
        self.in_desc = false;
        self.para_cont = false;
        if let Some((_, r)) = &mut self.region {
            r.blocks = blocks;
        }
    }

    /// Put a deletion's paragraphs and tables back at a `text:change` point, as deleted text
    /// (inserted by `under` before, when it says so). Inside a paragraph, each deleted paragraph
    /// mark splits it; between paragraphs, each deleted paragraph stands alone with its mark
    /// deleted.
    pub(in crate::text) fn place_deletion(&mut self, mut blocks: Vec<FBlock>, mark: RevMark, under: Option<RevMark>) {
        mark_deleted(&mut blocks, &mark, under.as_ref(), 0);
        let append = |dst: &mut Para, src: Vec<Inline>| {
            for i in src {
                match i {
                    Inline::Text(t, f) if !t.is_empty() => dst.push_text(&t, &f),
                    other => dst.inlines.push(other),
                }
            }
        };
        let Some(mut cur) = self.para.take() else {
            self.para_cont = false;
            for b in blocks {
                match b {
                    FBlock::Para(mut p) => {
                        p.mark_del = Some(Box::new(mark.clone()));
                        self.finish_para(p);
                    }
                    table => self.container().push(table),
                }
            }
            return;
        };
        let n = blocks.len();
        let mut it = blocks.into_iter().peekable();
        let mut first_mark_ins = None;
        if let Some(FBlock::Para(first)) = it.next_if(|b| matches!(b, FBlock::Para(_))) {
            first_mark_ins = first.mark_ins;
            append(&mut cur, first.inlines);
        } else if n == 0 {
            self.para = Some(cur);
            return;
        }
        if n < 2 && it.peek().is_none() {
            self.para = Some(cur);
            return;
        }
        let mut rest = Para { kind: cur.kind, list: cur.list, align: cur.align, ..Default::default() };
        // The host paragraph now ends at the first deleted paragraph's mark.
        cur.mark_del = Some(Box::new(mark.clone()));
        cur.mark_ins = first_mark_ins;
        self.finish_para(cur);
        while let Some(b) = it.next() {
            match b {
                FBlock::Para(p) if it.peek().is_none() => {
                    // The last deleted paragraph runs on into the rest of the body paragraph.
                    rest.kind = p.kind;
                    rest.align = p.align.or(rest.align);
                    append(&mut rest, p.inlines);
                }
                FBlock::Para(mut p) => {
                    p.mark_del = Some(Box::new(mark.clone()));
                    self.finish_para(p);
                }
                table => self.container().push(table),
            }
        }
        self.para = Some(rest);
    }

    pub(in crate::text) fn tracked_context(&mut self, q: &str, a: &Attrs) -> bool {
        if !self.in_tc {
            return false;
        }
        if self.del.is_none() {
            self.tracked_start(q, a);
            return true;
        }
        // Inside deleted content: only insertions (text inserted, then deleted) nest.
        if matches!(local(q), "change-start" | "change-end") {
            let regions = &self.regions;
            if let Some(d) = &mut self.del {
                change_mark(regions, &mut d.ins, RevisionKind::Insert, local(q) == "change-start", a);
            }
            return true;
        }
        if matches!(local(q), "tracked-changes" | "changed-region" | "insertion" | "deletion" | "format-change" | "change") {
            self.skip = 1;
            return true;
        }
        if local(q) == "change-info" && self.region.is_some() {
            self.info_at = Some(self.depth);
            return true;
        }
        false
    }
}
