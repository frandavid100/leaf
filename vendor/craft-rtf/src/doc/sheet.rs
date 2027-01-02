//! Leaf: the stylesheet with all the formatting of its styles, and what each paragraph and run
//! changes of its own.
//!
//! RTF states the formatting of every paragraph and run in full, whatever its style, and so do
//! most stylesheets for each style. A document keeps the style and what is not as the style says,
//! so once the text is read, [`Sheet`] takes from each paragraph and run what its style already
//! gives it, and says outright what the style gives and the text doesn't have.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::Arc;

use craft_wordmodel::props::{Borders, CharProps, Highlight, LineSpacing, NumRef, ParaProps, TabAlign, TabStop, TextColor, TextFrame, Underline, VertAlign};
use craft_wordmodel::{Align, Document, Style, StyleKind};

use super::lists::NUM_LABEL;
use super::reader::Reader;
use super::state::{Dest, St};
use super::styles::is_format_word;
use super::{Fmt, Inline, Para, model};

/// What the reader writes in place of a style's id until the styles have theirs: the number of a
/// paragraph's style, with a `!` when the paragraph states all its formatting, and of a run's.
const PARA_LABEL: &str = "\u{F8F2}s";
const CHAR_LABEL: &str = "\u{F8F2}cs";

/// A style as the stylesheet writes it.
#[derive(Clone, Default)]
pub(super) struct Entry {
    pub(super) name: String,
    based_on: Option<i32>,
    next: Option<i32>,
    link: Option<i32>,
    quick: bool,
    hidden: bool,
    /// It gives formatting, not only its name.
    pub(super) stated: bool,
    pub(super) st: Box<St>,
}

/// The place of a style in [`Reader::sheet`]: character styles have numbers of their own.
pub(super) fn key(character: bool, number: i32) -> i32 {
    if character { -1 - number.saturating_abs() } else { number }
}

/// Whether formatting says the font or the size of its text, as that of a file that states all.
fn whole(f: &Fmt) -> bool {
    f.size.is_some() || f.font.is_some() || f.code
}

impl Reader {
    /// Read one word with the formatting `st` in place of the text's.
    pub(super) fn format_apart(&mut self, st: &mut St, word: &str, param: Option<i32>) {
        st.dest = Dest::OldProps(true);
        std::mem::swap(&mut self.st, st);
        self.word(word, param, false, false);
        std::mem::swap(&mut self.st, st);
    }

    /// A word of a style in the stylesheet.
    pub(super) fn entry_word(&mut self, word: &str, param: Option<i32>) {
        let v = param.unwrap_or(0);
        let e = &mut self.entry;
        match word {
            "s" | "cs" | "ds" | "ts" => *e = Entry::default(),
            // 222 is none.
            "sbasedon" => e.based_on = Some(v).filter(|v| *v != 222),
            "snext" => e.next = Some(v),
            "slink" => e.link = Some(v),
            "sqformat" => e.quick = true,
            "ssemihidden" => e.hidden = param != Some(0),
            _ if is_format_word(word) => {
                let mut st = std::mem::take(&mut e.st);
                e.stated = true;
                self.format_apart(&mut st, word, param);
                self.entry.st = st;
            }
            _ => {}
        }
    }

    /// The style of the formatting `st`, when the stylesheet says more of it than its name.
    pub(super) fn own_style(&self, st: &St) -> Option<&Entry> {
        let e = self.sheet.get(&st.style)?;
        (e.stated || self.style_kind(st).is_none()).then_some(e)
    }

    /// Name the style of `p`, read with the formatting `st`, and keep what its mark says.
    pub(super) fn label_para(&mut self, p: &mut Para) {
        if self.own_style(&self.st).is_none() {
            return;
        }
        let all = whole(&self.st.fmt) || p.inlines.iter().any(|i| matches!(i, Inline::Text(_, f) if whole(f)));
        let style = self.st.style;
        let label = |p: &mut Para, all: bool| {
            p.extra.get_or_insert_with(Default::default).style = Some(format!("{PARA_LABEL}{style}{}", if all { "!" } else { "" }));
        };
        label(p, all);
        if let Some(c) = p.fmt_change.as_deref_mut()
            && let Some(old) = c.old.extra.as_deref_mut().and_then(|x| x.style.as_mut())
            && all
        {
            old.push('!');
        }
        let mut f = self.st.fmt.clone();
        (f.link, f.ins, f.del, f.fmt_change) = (None, None, None, None);
        self.label_run(&mut f);
        let mark = model::char_props(&f);
        if !mark.is_empty() {
            p.marker = Some(Box::new(mark));
        }
    }

    /// The label of the style of a tracked change's old paragraph formatting.
    pub(super) fn old_label(&self, st: &St) -> Option<String> {
        self.own_style(st).map(|_| format!("{PARA_LABEL}{}", st.style))
    }

    /// Name the character style of text with the formatting `f`.
    pub(super) fn label_run(&self, f: &mut Fmt) {
        let cs = self.st.cs;
        if cs != 0 && self.sheet.contains_key(&key(true, cs)) {
            f.extra.get_or_insert_with(Default::default).style = Some(format!("{CHAR_LABEL}{cs}"));
        }
    }

    /// The styles of the stylesheet in the document `doc`, whose lists have the ids `nums`.
    pub(super) fn sheet(&self, doc: &mut Document, nums: HashMap<u32, u32>) -> Sheet {
        let styles = Arc::make_mut(&mut doc.styles);
        let (dp, dc) = (&styles.default_para, &styles.default_chr);
        let mut sheet = Sheet { styles: HashMap::new(), para: plain_para(dp), chr: plain_chr(dc), nums };
        let names: Vec<&str> = self.sheet.values().map(|e| e.name.as_str()).collect();
        let ids: BTreeMap<i32, (String, String, bool)> =
            self.sheet.keys().copied().zip(craft_doc_binary::style_names(&names)).filter(|(_, n)| !n.0.is_empty()).collect();
        let any_quick = self.sheet.values().any(|e| e.quick);
        for &k in self.sheet.keys() {
            self.whole_style(k, &ids, &mut sheet, 0);
        }
        for (&k, e) in &self.sheet {
            let Some((id, name, builtin)) = ids.get(&k) else { continue };
            let character = k < 0;
            if character && id == "DefaultParagraphFont" {
                continue;
            }
            let kind = if character { StyleKind::Character } else { StyleKind::Paragraph };
            let known = styles.get(id).filter(|s| s.kind == kind).cloned();
            if !e.stated && known.is_some() {
                continue;
            }
            let other = |n: Option<i32>, character: bool| {
                n.map(|n| key(character, n)).filter(|n| *n != k).and_then(|n| ids.get(&n)).map(|i| i.0.clone()).filter(|i| i != "DefaultParagraphFont")
            };
            let base = e.based_on.map(|n| key(character, n)).filter(|n| *n != k).and_then(|n| sheet.styles.get(&n)).cloned().unwrap_or_default();
            let own = sheet.styles.get(&k).cloned().unwrap_or_default();
            let (mut para, mut chr) = (own.para, own.chr);
            sheet.settle_para(&mut para, &base.para, !character);
            sheet.settle_chr(&mut chr, &base.chr, !character);
            // A heading's level is its name's, in files that don't say it.
            if para.outline_level.is_none() && *builtin {
                para.outline_level = known.as_ref().and_then(|s| s.para.outline_level);
            }
            styles.upsert(Style {
                id: id.clone(),
                name: name.clone(),
                kind,
                based_on: other(e.based_on, character),
                next: (!character).then(|| other(e.next, false)).flatten(),
                linked: other(e.link, !character),
                builtin: *builtin,
                hidden: e.hidden,
                quick: e.quick || (!any_quick && !character && known.as_ref().is_none_or(|s| s.quick)),
                priority: known.as_ref().and_then(|s| s.priority),
                para,
                chr,
                ..Style::default()
            });
        }
        sheet
    }

    /// Put in `sheet` the whole formatting of style `k`, and of those it is based on.
    fn whole_style(&self, k: i32, ids: &BTreeMap<i32, (String, String, bool)>, sheet: &mut Sheet, depth: usize) -> Whole {
        if let Some(w) = sheet.styles.get(&k) {
            return w.clone();
        }
        let Some(e) = self.sheet.get(&k).filter(|_| depth < 32) else { return Whole::default() };
        // Meanwhile, so that a loop ends.
        sheet.styles.insert(k, Whole::default());
        let character = k < 0;
        let all = !character && whole(&e.st.fmt);
        let mut w = match e.based_on.map(|n| key(character, n)).filter(|n| *n != k && !all) {
            Some(n) => self.whole_style(n, ids, sheet, depth + 1),
            None => Whole::default(),
        };
        w.id = ids.get(&k).map(|i| i.0.clone()).filter(|id| !character || id != "DefaultParagraphFont");
        if !character {
            let mut p = model::para_props(&self.para_props(&St { style: i32::MIN, ..(*e.st).clone() }), None);
            (p.style, p.widow_control) = (None, e.st.widctlpar);
            p.outline_level = e.st.outline.filter(|o| *o < 9);
            sheet.list_id(&mut p);
            w.para.overlay(&p);
        }
        w.chr.overlay(&model::char_props(&e.st.fmt));
        sheet.styles.insert(k, w.clone());
        w
    }

    /// The numbers of the lists (`\ls`) its styles use.
    pub(super) fn sheet_lists(&self, into: &mut BTreeSet<i32>) {
        into.extend(self.sheet.values().filter_map(|e| e.st.ls));
    }
}

/// All the formatting of a style, what is unsaid being RTF's own.
#[derive(Clone, Default)]
struct Whole {
    id: Option<String>,
    para: ParaProps,
    chr: CharProps,
}

/// The styles read, by [`key`].
pub(super) struct Sheet {
    styles: HashMap<i32, Whole>,
    /// The formatting of text that says nothing of its own.
    para: ParaProps,
    chr: CharProps,
    nums: HashMap<u32, u32>,
}

/// RTF's own paragraph formatting, over the document's.
fn plain_para(d: &ParaProps) -> ParaProps {
    ParaProps {
        align: Some(Align::Left),
        indent_left: Some(0.0),
        indent_right: Some(0.0),
        indent_first: Some(0.0),
        space_before: Some(0.0),
        space_after: Some(0.0),
        space_before_auto: Some(false),
        space_after_auto: Some(false),
        line_spacing: Some(LineSpacing::Multiple(1.0)),
        contextual_spacing: Some(false),
        mirror_indents: Some(false),
        keep_next: Some(false),
        keep_lines: Some(false),
        page_break_before: Some(false),
        widow_control: d.widow_control.or(Some(true)),
        outline_level: Some(9),
        numbering: Some(NumRef { num: 0, level: 0 }),
        borders: Some(Borders::default()),
        box_shadow: Some(false),
        suppress_hyphens: Some(false),
        suppress_line_numbers: Some(false),
        bidi: Some(false),
        // A frame without a size is none.
        frame: Some(TextFrame { w: Some(0.0), h: Some(0.0), ..TextFrame::default() }),
        snap_to_grid: Some(true),
        ..ParaProps::default()
    }
}

/// The same of text.
fn plain_chr(d: &CharProps) -> CharProps {
    CharProps {
        font: d.font.clone(),
        size: d.size.or(Some(12.0)),
        lang: d.lang.clone(),
        bold: Some(false),
        italic: Some(false),
        underline: Some(Underline::None),
        strike: Some(false),
        double_strike: Some(false),
        color: Some(TextColor::Auto),
        highlight: Some(Highlight::None),
        vert_align: Some(VertAlign::Baseline),
        caps: Some(false),
        small_caps: Some(false),
        hidden: Some(false),
        spacing: Some(0.0),
        scale: Some(100.0),
        position: Some(0.0),
        kern: Some(0.0),
        outline: Some(false),
        shadow: Some(false),
        emboss: Some(false),
        engrave: Some(false),
        no_proof: Some(false),
        rtl: Some(false),
        ..CharProps::default()
    }
}

/// Keep of `$t` only what is not as in `$b`; with `$all`, what `$b` has and `$t` doesn't say is
/// `$d`'s.
macro_rules! settle {
    ($t:expr, $b:expr, $d:expr, $all:expr; $($f:ident),* $(,)?) => { $(
        if $t.$f.is_some() {
            if $t.$f == $b.$f || ($b.$f.is_none() && $t.$f == $d.$f) {
                $t.$f = None;
            }
        } else if $all && $b.$f.is_some() && $b.$f != $d.$f {
            $t.$f = $d.$f.clone();
        }
    )* };
}

impl Sheet {
    fn settle_chr(&self, t: &mut CharProps, b: &CharProps, all: bool) {
        let d = &self.chr;
        if all && t.shading.is_none() && b.shading.is_some() {
            t.no_shading = Some(true);
        } else if t.shading == b.shading {
            t.shading = None;
        }
        settle!(t, b, d, all; font, size, lang, bold, italic, underline, underline_color, strike, double_strike, color, highlight, border, vert_align, caps,
            small_caps, hidden, spacing, scale, position, kern, emphasis, outline, shadow, emboss, engrave, no_proof, rtl);
    }

    fn settle_para(&self, t: &mut ParaProps, b: &ParaProps, all: bool) {
        let d = &self.para;
        if all && t.shading.is_none() && b.shading.is_some() {
            t.no_shading = Some(true);
        } else if t.shading == b.shading {
            t.shading = None;
        }
        // The indents of an item of another list are its own, not those the style gives its own
        // list, even when they are the same.
        let indents = (t.indent_left, t.indent_right, t.indent_first);
        t.tabs = settle_tabs(t.tabs.take(), b.tabs.as_deref().unwrap_or_default(), all);
        settle!(t, b, d, all; align, indent_left, indent_right, indent_first, space_before, space_after, space_before_auto, space_after_auto, line_spacing,
            contextual_spacing, mirror_indents, keep_next, keep_lines, page_break_before, widow_control, outline_level, numbering, borders, box_shadow,
            suppress_hyphens, suppress_line_numbers, bidi, frame, snap_to_grid);
        if t.numbering.is_some_and(|n| n.num != 0) {
            (t.indent_left, t.indent_right, t.indent_first) = indents;
        }
    }

    /// The document's id of a list in place of the reader's.
    fn list_id(&self, p: &mut ParaProps) {
        if let Some(n) = p.numbering.filter(|n| n.num >= NUM_LABEL) {
            p.numbering = self.nums.get(&n.num).map(|id| NumRef { num: *id, ..n });
        }
    }

    /// The style `p` is labelled with, in place of the label, and only what `p` changes of it.
    fn para_props(&self, p: &mut ParaProps) -> Option<&Whole> {
        self.list_id(p);
        let label = p.style.as_deref()?.strip_prefix(PARA_LABEL)?;
        let all = label.ends_with('!');
        let w = label.trim_end_matches('!').parse().ok().and_then(|n: i32| self.styles.get(&n));
        // The default one goes unsaid.
        p.style = w.and_then(|w| w.id.clone()).filter(|id| id != "Normal");
        let w = w?;
        self.settle_para(p, &w.para, all);
        Some(w)
    }

    fn chr_props(&self, c: &mut CharProps, style: Option<&Whole>) {
        let label = c.style.as_deref().and_then(|s| s.strip_prefix(CHAR_LABEL));
        let cs = label.and_then(|n| n.parse().ok()).and_then(|n: i32| self.styles.get(&key(true, n)));
        if label.is_some() {
            c.style = cs.and_then(|w| w.id.clone());
        }
        let all = c.size.is_some() || c.font.is_some();
        // Text in a character style that says something says all that isn't as in the style.
        let says = cs.is_some() && !CharProps { style: None, link: None, ins: None, del: None, fmt_change: None, ..c.clone() }.is_empty();
        match (style, cs) {
            (None, None) => {}
            (Some(s), None) => self.settle_chr(c, &s.chr, all),
            (None, Some(cs)) => self.settle_chr(c, &cs.chr, says),
            (Some(s), Some(cs)) => {
                if says && !all {
                    self.settle_chr(c, &cs.chr.clone().minus(c), true);
                }
                self.settle_chr(c, &s.chr.clone().overlaid(&cs.chr), all);
            }
        }
    }

    /// Give the document's paragraphs their styles and lists.
    pub(super) fn apply(&self, doc: &mut Document) {
        let mut each = |p: &mut craft_wordmodel::Paragraph| {
            if let Some(c) = p.props.fmt_change.as_deref_mut() {
                self.para_props(&mut c.old);
            }
            let style = self.para_props(&mut p.props);
            self.chr_props(&mut p.mark, style);
            for r in &mut p.runs {
                if let Some(c) = r.props.fmt_change.as_deref_mut() {
                    self.chr_props(&mut c.old, style);
                }
                self.chr_props(&mut r.props, style);
            }
            p.normalize();
        };
        for b in &mut doc.body {
            craft_wordmodel::walk::each_para_mut(Arc::make_mut(b), 0, &mut each);
        }
        for part in doc.parts.values_mut() {
            for b in &mut part.blocks {
                craft_wordmodel::walk::each_para_mut(Arc::make_mut(b), 0, &mut each);
            }
        }
    }
}

/// The tab stops of `t` that `b` doesn't have, and those of `b` it doesn't, cleared.
fn settle_tabs(t: Option<Vec<TabStop>>, b: &[TabStop], all: bool) -> Option<Vec<TabStop>> {
    let t = t.unwrap_or_default();
    let mut out: Vec<TabStop> = t.iter().filter(|s| !b.contains(s)).cloned().collect();
    if all {
        out.extend(b.iter().filter(|s| !t.iter().any(|x| (x.pos - s.pos).abs() < 0.5)).map(|s| TabStop { align: TabAlign::Clear, ..s.clone() }));
        out.sort_by(|a, b| a.pos.total_cmp(&b.pos));
    }
    (!out.is_empty()).then_some(out)
}
