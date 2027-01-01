//! Atomic page setup, preserving every section's other properties.
use serde_json::json;
use wordcraft_doc::{Pos, StoryRef, section::SectionProps};
use wordcraft_engine::{Session, cmd::page};

/// Editable core metadata. Other core/custom properties remain engine-owned.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DocumentInfo {
    pub title: String,
    pub subject: String,
    pub author: String,
    pub keywords: String,
    pub category: String,
}

impl DocumentInfo {
    pub fn current(s: &Session) -> Self {
        let c = &s.doc.core;
        Self {
            title: c.title.clone(),
            subject: c.subject.clone(),
            author: c.creator.clone(),
            keywords: c.keywords.clone(),
            category: c.category.clone(),
        }
    }

    pub fn apply(&self, s: &mut Session) -> Result<bool, String> {
        if *self == Self::current(s) {
            return Ok(false);
        }
        s.run(
            "file.properties",
            &json!({
                "title": self.title, "subject": self.subject, "author": self.author,
                "keywords": self.keywords, "category": self.category
            }),
        )
        .map_err(|e| e.to_string())?;
        Ok(true)
    }
}

#[derive(Clone, Copy, Debug)]
pub struct PageSetup {
    pub width: f32,
    pub height: f32,
    pub top: f32,
    pub bottom: f32,
    pub left: f32,
    pub right: f32,
}
impl PageSetup {
    pub fn current(s: &Session) -> Self {
        let p = page::sect(s);
        Self {
            width: p.page_w,
            height: p.page_h,
            top: p.margin_top.abs(),
            bottom: p.margin_bottom.abs(),
            left: p.margin_left,
            right: p.margin_right,
        }
    }
    pub fn section(self, mut p: SectionProps) -> Result<SectionProps, String> {
        let nums = [
            self.width,
            self.height,
            self.top,
            self.bottom,
            self.left,
            self.right,
        ];
        if nums.iter().any(|n| !n.is_finite())
            || !(7.2..=1584.0).contains(&self.width)
            || !(7.2..=1584.0).contains(&self.height)
            || nums[2..].iter().any(|n| *n < 0.0)
        {
            return Err(wordcraft_gnome::t!("Check the page size and margins").into());
        }
        if !page::margins_fit(
            (self.width, self.height),
            (self.top, self.bottom, self.left, self.right),
            p.gutter,
        ) {
            return Err(wordcraft_gnome::t!("The margins leave insufficient room for text").into());
        }
        // Displaying millimetres to two decimals must not dirty an unchanged page.
        let keep = |old: f32, new: f32| if (old - new).abs() < 0.02 { old } else { new };
        p.page_w = keep(p.page_w, self.width);
        p.page_h = keep(p.page_h, self.height);
        p.landscape = p.page_w > p.page_h;
        // A negative one is exact, whatever its header or footer takes: a new size stays so.
        p.margin_top = keep(p.margin_top.abs(), self.top).copysign(p.margin_top);
        p.margin_bottom = keep(p.margin_bottom.abs(), self.bottom).copysign(p.margin_bottom);
        p.margin_left = keep(p.margin_left, self.left);
        p.margin_right = keep(p.margin_right, self.right);
        Ok(p)
    }
}
pub fn apply(s: &mut Session, setup: PageSetup, whole: bool) -> Result<bool, String> {
    apply_at(s, setup, whole, page::section_index_of_focus(s))
}
pub fn apply_at(
    s: &mut Session,
    setup: PageSetup,
    whole: bool,
    current: usize,
) -> Result<bool, String> {
    apply_section_setup(s, whole, current, |old| setup.section(old))
}

pub fn apply_section_setup(
    s: &mut Session,
    whole: bool,
    current: usize,
    update: impl Fn(SectionProps) -> Result<SectionProps, String>,
) -> Result<bool, String> {
    let paths = s.doc.para_paths(StoryRef::Body);
    let mut start = 0;
    let mut changes = Vec::new();
    for (i, (end, old)) in s.doc.sections().into_iter().enumerate() {
        if whole || i == current {
            let new = update(old.clone())?;
            if new != *old {
                let path = paths
                    .iter()
                    .find(|p| {
                        p.0.first()
                            .is_some_and(|n| (*n as usize) >= start && (*n as usize) <= end)
                    })
                    .ok_or(wordcraft_gnome::t!(
                        "The section does not contain an editable paragraph"
                    ))?;
                changes.push((
                    Pos {
                        story: StoryRef::Body,
                        path: path.clone(),
                        off: 0,
                    },
                    new,
                ));
            }
        }
        start = end + 1;
    }
    if changes.is_empty() {
        return Ok(false);
    }
    let snap = s.edit_snapshot();
    let mark = s.undo_mark();
    let sel = s.sel.clone();
    let pending = s.pending.clone();
    let hf_return = s.hf_return.clone();
    let page_hint = s.page_hint;
    let result = (|| {
        // Anchor the grouped undo before moving to any other section.
        s.checkpoint(wordcraft_gnome::t!("Document Properties"));
        for (pos, props) in changes {
            s.run("caret.set", &json!({"pos":pos}))?;
            s.join_next_undo();
            s.run("layout.pageSetup", &json!({"section":props}))?;
        }
        s.run(
            "select.range",
            &json!({"anchor":sel.anchor,"focus":sel.focus}),
        )?;
        Ok::<_, wordcraft_engine::CmdError>(())
    })();
    match result {
        Ok(()) => {
            s.pending = pending;
            s.hf_return = hf_return;
            s.page_hint = page_hint;
            s.merge_undo_since(mark);
            Ok(true)
        }
        Err(e) => {
            s.restore(snap);
            s.pending = pending;
            s.hf_return = hf_return;
            s.page_hint = page_hint;
            Err(e.to_string())
        }
    }
}

/// Column layout is still owned by WordCraft, including section creation around selected text.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ColumnKind {
    Equal,
    Left,
    Right,
    Custom,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ColumnScope {
    Section,
    Document,
    Selection,
    Forward,
}
#[derive(Clone, Debug)]
pub struct ColumnSetup {
    pub count: u32,
    pub space: f32,
    pub separator: bool,
    pub kind: ColumnKind,
    pub widths: Vec<(f32, f32)>,
}
impl ColumnSetup {
    /// Classify imported fixed widths by their actual proportions, rather than
    /// treating every explicit-width representation as an unmatched preset.
    pub fn preset(&self, width: f32) -> Option<(u32, ColumnKind)> {
        let current = self.resolved(width).ok()?;
        for (count, kind) in [
            (1, ColumnKind::Equal),
            (2, ColumnKind::Equal),
            (3, ColumnKind::Equal),
            (2, ColumnKind::Left),
            (2, ColumnKind::Right),
        ] {
            let preset = Self {
                count,
                kind,
                space: self.space,
                separator: self.separator,
                widths: Vec::new(),
            };
            let Ok(wanted) = preset.resolved(width) else {
                continue;
            };
            let grid = |c: &wordcraft_doc::section::Columns| {
                if c.widths.is_empty() {
                    (0..c.count)
                        .map(|i| {
                            (
                                (width - c.space * (c.count - 1) as f32) / c.count as f32,
                                if i + 1 < c.count { c.space } else { 0. },
                            )
                        })
                        .collect::<Vec<_>>()
                } else {
                    c.widths.clone()
                }
            };
            if current.count == wanted.count
                && grid(&current)
                    .iter()
                    .zip(grid(&wanted))
                    .all(|((w, g), (x, y))| (w - x).abs() < 0.02 && (g - y).abs() < 0.02)
            {
                return Some((count, kind));
            }
        }
        None
    }
    pub fn current(s: &Session) -> Self {
        Self::for_scope(s, ColumnScope::Section)
    }
    pub fn for_scope(s: &Session, scope: ColumnScope) -> Self {
        let c = column_section(s, scope).columns;
        Self {
            count: c.count,
            space: c.widths.first().map_or(c.space, |(_, gap)| *gap),
            separator: c.separator,
            kind: if c.widths.is_empty() {
                ColumnKind::Equal
            } else {
                ColumnKind::Custom
            },
            widths: c.widths,
        }
    }
    pub fn resolved(&self, text_width: f32) -> Result<wordcraft_doc::section::Columns, String> {
        use wordcraft_doc::section::Columns;
        let bad = || {
            wordcraft_gnome::t!(
                "The columns do not fit in the text area. Reduce their number, width or spacing."
            )
            .to_string()
        };
        if !(1..=12).contains(&self.count)
            || !self.space.is_finite()
            || !(0.0..=300.0).contains(&self.space)
        {
            return Err(wordcraft_gnome::t!(
                "Use 1 to 12 columns with spacing between 0 and 105.83 mm."
            )
            .into());
        }
        let count = if matches!(self.kind, ColumnKind::Left | ColumnKind::Right) {
            2
        } else {
            self.count
        };
        let widths = match self.kind {
            ColumnKind::Equal => Vec::new(),
            ColumnKind::Left => vec![
                ((text_width - self.space) / 3.0, self.space),
                ((text_width - self.space) * 2.0 / 3.0, 0.0),
            ],
            ColumnKind::Right => vec![
                ((text_width - self.space) * 2.0 / 3.0, self.space),
                ((text_width - self.space) / 3.0, 0.0),
            ],
            ColumnKind::Custom => {
                if self.widths.len() != count as usize {
                    return Err(crate::t!("Enter a width for each column.").into());
                }
                self.widths
                    .iter()
                    .enumerate()
                    .map(|(i, (w, g))| (*w, if i + 1 == count as usize { 0.0 } else { *g }))
                    .collect()
            }
        };
        if widths.is_empty() {
            if (text_width - self.space * (count - 1) as f32) / (count as f32) < 18.0 {
                return Err(bad());
            }
        } else if widths.iter().any(|(w, g)| {
            !w.is_finite() || !g.is_finite() || *w < 18.0 || !(0.0..=300.0).contains(g)
        }) || widths.iter().map(|(w, g)| w + g).sum::<f32>() > text_width + 0.02
        {
            return Err(bad());
        }
        Ok(Columns {
            count,
            space: widths.first().map(|c| c.1).unwrap_or(self.space),
            separator: self.separator,
            widths: if count == 1 { Vec::new() } else { widths },
        })
    }
}
fn same_columns(a: &wordcraft_doc::section::Columns, b: &wordcraft_doc::section::Columns) -> bool {
    let near = |x: f32, y: f32| (x - y).abs() < 0.02;
    if a.count != b.count || !near(a.space, b.space) || a.separator != b.separator {
        return false;
    }
    a.widths.len() == b.widths.len()
        && a.widths
            .iter()
            .zip(&b.widths)
            .all(|((w, g), (x, y))| near(*w, *x) && near(*g, *y))
}
pub fn column_target_sections(s: &Session, scope: ColumnScope) -> Vec<SectionProps> {
    let current = page::section_index_of_focus(s);
    let (a, b) = s.sel.ordered();
    let lo = a.path.0.first().copied().unwrap_or(0) as usize;
    let raw_hi = b.path.0.first().copied().unwrap_or(0) as usize;
    let sections = s.doc.sections();
    let hi = if b.off == 0 && raw_hi > lo && sections.iter().any(|(end, _)| end + 1 == raw_hi) {
        raw_hi - 1
    } else {
        raw_hi
    };
    let mut start = 0;
    let mut targets = Vec::new();
    for (i, (end, p)) in sections.into_iter().enumerate() {
        let applies = match scope {
            ColumnScope::Section => i == current,
            ColumnScope::Document => true,
            ColumnScope::Selection => end >= lo && start <= hi,
            ColumnScope::Forward => i >= current,
        };
        if applies {
            targets.push(p.clone());
        }
        start = end + 1;
    }
    targets
}
pub fn column_section(s: &Session, scope: ColumnScope) -> SectionProps {
    column_target_sections(s, scope)
        .into_iter()
        .next()
        .unwrap_or_else(|| page::sect(s))
}
pub fn columns_mixed(s: &Session, scope: ColumnScope) -> bool {
    let sections = column_target_sections(s, scope);
    sections.first().is_some_and(|first| {
        sections
            .iter()
            .skip(1)
            .any(|p| !same_columns(&first.columns, &p.columns))
    })
}
pub fn apply_columns(
    s: &mut Session,
    setup: &ColumnSetup,
    scope: ColumnScope,
) -> Result<bool, String> {
    if scope == ColumnScope::Selection && !page::selection_sectionable(s) {
        return Err(
            wordcraft_gnome::t!("Select text in the document body, outside tables.").into(),
        );
    }
    if scope == ColumnScope::Forward
        && (s.sel.focus.story != StoryRef::Body || s.sel.focus.path.depth() != 0)
    {
        return Err(
            wordcraft_gnome::t!("Place the cursor in the document body, outside a table.").into(),
        );
    }
    let focus = column_section(s, scope);
    let mut setup = setup.clone();
    let keep = |old: f32, new: f32| if (old - new).abs() < 0.02 { old } else { new };
    setup.space = keep(focus.columns.space, setup.space);
    for ((w, g), (ow, og)) in setup.widths.iter_mut().zip(&focus.columns.widths) {
        *w = keep(*ow, *w);
        *g = keep(*og, *g);
    }
    let wanted = setup.resolved(focus.text_width())?;
    let current = page::section_index_of_focus(s);
    let (a, b) = s.sel.ordered();
    let lo = a.path.0.first().copied().unwrap_or(0) as usize;
    let raw_hi = b.path.0.first().copied().unwrap_or(0) as usize;
    let hi =
        if b.off == 0 && raw_hi > lo && s.doc.sections().iter().any(|(end, _)| end + 1 == raw_hi) {
            raw_hi - 1
        } else {
            raw_hi
        };
    let near = |a: f32, b: f32| (a - b).abs() < 0.02;
    let same = |a: &wordcraft_doc::section::Columns, b: &wordcraft_doc::section::Columns| {
        a.count == b.count
            && near(a.space, b.space)
            && a.separator == b.separator
            && a.widths.len() == b.widths.len()
            && a.widths
                .iter()
                .zip(&b.widths)
                .all(|((w, g), (x, y))| near(*w, *x) && near(*g, *y))
    };
    let mut start = 0;
    let mut unchanged = true;
    for (i, (end, p)) in s.doc.sections().into_iter().enumerate() {
        let target = match scope {
            ColumnScope::Document => true,
            ColumnScope::Selection => end >= lo && start <= hi,
            _ => i == current,
        };
        if target {
            // Presets are resolved at the focus by the upstream command. Refuse overflow in
            // other target sections instead of silently clipping imported mixed-size documents.
            let check = ColumnSetup {
                kind: if wanted.widths.is_empty() {
                    ColumnKind::Equal
                } else {
                    ColumnKind::Custom
                },
                count: wanted.count,
                space: wanted.space,
                separator: wanted.separator,
                widths: wanted.widths.clone(),
            };
            check.resolved(p.text_width())?;
            unchanged &= same(&p.columns, &wanted);
        }
        start = end + 1;
    }
    if unchanged {
        return Ok(false);
    }
    let snap = s.edit_snapshot();
    let pending = s.pending.clone();
    let sel = s.sel.clone();
    let mark = s.undo_mark();
    let mut args = json!({"count":wanted.count,"space":wanted.space,"separator":wanted.separator,"apply":match scope{ColumnScope::Section=>"section",ColumnScope::Document=>"document",ColumnScope::Selection=>"selection",ColumnScope::Forward=>"forward"}});
    if !wanted.widths.is_empty() {
        args["widths"] = json!(wanted.widths);
    }
    let result = (|| {
        s.checkpoint(wordcraft_gnome::t!("Columns"));
        if scope == ColumnScope::Section {
            s.run("caret.set", &json!({"pos":sel.focus}))?;
        }
        s.join_next_undo();
        s.run("layout.columns", &args)?;
        if matches!(scope, ColumnScope::Section | ColumnScope::Document) {
            s.run(
                "select.range",
                &json!({"anchor":sel.anchor,"focus":sel.focus}),
            )?;
        }
        Ok::<_, wordcraft_engine::CmdError>(())
    })();
    match result {
        Ok(()) => {
            s.pending = pending;
            s.merge_undo_since(mark);
            Ok(true)
        }
        Err(e) => {
            s.restore(snap);
            s.pending = pending;
            Err(e.to_string())
        }
    }
}
