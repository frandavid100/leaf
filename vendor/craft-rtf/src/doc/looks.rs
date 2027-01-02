//! Leaf: the formatting words beyond the usual ones: underlines of every kind, capitals, letter
//! spacing, tab stops, shading, frames, and the settings of a table's rows and of the document.

use std::sync::Arc;

use craft_wordmodel::para::{Anchor, FloatAlign};
use craft_wordmodel::props::{
    Align, Border, Borders, CharProps, EmphasisMark, Highlight, ParaProps, TabAlign, TabLeader, TabStop, TableFloat, TextDirection, TextFrame, Underline,
};
use craft_wordmodel::section::{LineNumberRestart, LineNumbering, PageBorderPages, PageVAlign, NotePos};

use super::more::note_option;
use super::reader::Reader;
use super::state::{Dest, SecFmt};

/// Most tab stops read of one paragraph, as the document keeps.
const MAX_TABS: usize = 64;

/// The settings of the document itself that the file gives.
#[derive(Clone, Debug, Default)]
pub(super) struct DocSet {
    pub(super) facing: bool,
    pub(super) mirror: bool,
    pub(super) hyphenate: bool,
    pub(super) track: bool,
    pub(super) tab: Option<f32>,
    pub(super) lang: Option<u16>,
    /// The page's background shows.
    pub(super) page_shown: bool,
}

/// What a row's definition (`\trowd`) says of the row and its table, beyond its cells.
#[derive(Clone, Debug, Default)]
pub(super) struct RowDef {
    /// `\trleft`, twips.
    pub(super) left: i32,
    pub(super) gap: Option<i32>,
    pub(super) height: i32,
    pub(super) align: Option<Align>,
    pub(super) keep: bool,
    /// Padding (top, left, bottom, right), twips.
    pub(super) pads: [Option<i32>; 4],
    pub(super) float: Option<TableFloat>,
    /// `\trftsWidth` and `\trwWidth`.
    pub(super) width: (i32, i32),
    pub(super) auto_fit: bool,
}

impl RowDef {
    /// Its cells' padding (top, left, bottom, right), when it gives any.
    pub(super) fn margins(&self) -> Option<[f32; 4]> {
        if self.gap.is_none() && self.pads.iter().all(Option::is_none) {
            return None;
        }
        // Half the room between two cells is each one's.
        let gap = self.gap.unwrap_or(0);
        let [t, l, b, r] = self.pads;
        Some([t.unwrap_or(0), l.unwrap_or(gap), b.unwrap_or(0), r.unwrap_or(gap)].map(|v| points(v).max(0.0)))
    }
}

/// What the rows' definitions say of their table, and the room each row leaves before its first
/// cell, in twips from the table's edge.
pub(super) fn table_extra(rows: &[RowDef], rtl: bool) -> (super::model::TableExtra, Vec<Option<i32>>) {
    let first = rows.first().cloned().unwrap_or_default();
    let left = rows.iter().map(|d| d.left).min().unwrap_or(0);
    // Rows a few twips apart are as Word's own files leave them, not rows apart.
    let gaps: Vec<Option<i32>> = rows.iter().map(|d| Some(d.left.saturating_sub(left)).filter(|g| *g > 60)).collect();
    let extra = super::model::TableExtra {
        align: first.align,
        left: Some(points(left)).filter(|v| *v != 0.0 && first.align.is_none() && first.float.is_none()),
        width: (first.width.0 == 3 && first.width.1 > 0).then(|| points(first.width.1)),
        width_pct: (first.width.0 == 2 && first.width.1 > 0).then(|| (first.width.1 as f32 / 50.0).min(100.0)),
        heights: rows.iter().map(|d| (d.height != 0).then(|| (points(d.height).abs(), d.height < 0))).collect(),
        keep_rows: rows.iter().map(|d| d.keep).collect(),
        fixed: !first.auto_fit,
        float: first.float,
        margins: first.margins(),
        gaps: gaps.iter().map(Option::is_some).collect(),
        rtl,
        ..Default::default()
    };
    (extra, gaps)
}

/// Points of `v` twips.
pub(super) fn points(v: i32) -> f32 {
    (v as f32 / 20.0).clamp(-1584.0, 1584.0)
}

/// The place of a padding word's side (`\trpaddl`) in top, left, bottom, right.
fn side(c: Option<char>) -> Option<usize> {
    "tlbr".find(c?)
}

fn underline(w: &str) -> Option<Underline> {
    Some(match w {
        "ul" => Underline::Single,
        "ulw" => Underline::Words,
        "uldb" => Underline::Double,
        "ulth" => Underline::Thick,
        "uld" | "ulthd" => Underline::Dotted,
        "uldash" | "ulldash" => Underline::Dash,
        "ulthdash" | "ulthldash" => Underline::DashHeavy,
        "uldashd" | "ulthdashd" => Underline::DotDash,
        "uldashdd" | "ulthdashdd" => Underline::DotDotDash,
        "ulwave" | "ulhwave" => Underline::Wave,
        "ululdbwave" => Underline::DoubleWave,
        "ulnone" => Underline::None,
        _ => return None,
    })
}

/// A character formatting word read here (see [`Reader::look_word`]).
pub(super) fn is_char_look(w: &str) -> bool {
    underline(w).is_some()
        || matches!(
            w,
            "caps"
                | "scaps"
                | "outl"
                | "shad"
                | "embo"
                | "impr"
                | "expnd"
                | "expndtw"
                | "charscalex"
                | "kerning"
                | "ulc"
                | "lang"
                | "noproof"
                | "rtlch"
                | "ltrch"
                | "accnone"
                | "accdot"
                | "acccomma"
                | "acccircle"
                | "accunderdot"
        )
}

/// A paragraph formatting word read here.
pub(super) fn is_para_look(w: &str) -> bool {
    tab_word(w)
        || frame_word(w)
        || matches!(w, "keep" | "keepn" | "contextualspace" | "sbauto" | "saauto" | "noline" | "indmirror" | "nosnaplinegrid" | "hyphpar" | "cbpat" | "cfpat" | "shading" | "box" | "brsp")
}

fn tab_word(w: &str) -> bool {
    matches!(w, "tx" | "tb" | "tqc" | "tqr" | "tqdec" | "tldot" | "tlhyph" | "tlul" | "tlth" | "tleq" | "tlmdot")
}

fn frame_word(w: &str) -> bool {
    matches!(
        w,
        "absw"
            | "absh"
            | "pvpg"
            | "pvmrg"
            | "pvpara"
            | "phpg"
            | "phmrg"
            | "phcol"
            | "posx"
            | "posnegx"
            | "posxl"
            | "posxc"
            | "posxr"
            | "posxi"
            | "posxo"
            | "posy"
            | "posnegy"
            | "posyt"
            | "posyc"
            | "posyb"
            | "posyil"
            | "posyin"
            | "posyout"
            | "dxfrtext"
            | "dfrmtxtx"
            | "dfrmtxty"
            | "nowrap"
            | "overlay"
            | "wrapdefault"
            | "wraparound"
            | "wraptight"
            | "wrapthrough"
            | "abslock"
    )
}

impl Reader {
    fn px(&mut self) -> &mut ParaProps {
        Arc::make_mut(self.st.px.get_or_insert_with(Default::default))
    }

    fn cx(&mut self) -> &mut CharProps {
        self.st.fmt.extra.get_or_insert_with(Default::default)
    }

    /// A formatting word of these, applied: true then, unless the word also means something to
    /// the rest of the reader.
    pub(super) fn look_word(&mut self, w: &str, p: Option<i32>) -> bool {
        if !self.marks_on {
            // Only a document keeps them: the text formats' flow has no use for them.
            return false;
        }
        let on = p != Some(0);
        let v = p.unwrap_or(0);
        if let Some(u) = underline(w) {
            let off = u == Underline::None || !on;
            let kind = (!off && u != Underline::Single).then_some(u);
            if kind.is_some() || self.st.fmt.extra.is_some() {
                self.cx().underline = kind;
            }
            self.st.fmt.underline = !off;
            return true;
        }
        // Text with nothing of these has none of them to take away, as most of it.
        if self.st.fmt.extra.is_none() {
            let none = match w {
                "lang" => v != 1024 && u16::try_from(v).ok() == self.set.lang,
                "caps" | "scaps" | "outl" | "shad" | "embo" | "impr" | "noproof" => !on,
                "ltrch" => true,
                "expnd" | "expndtw" | "kerning" => v == 0,
                "charscalex" => v == 100,
                _ => false,
            };
            if none {
                return true;
            }
        }
        if self.tab_stop(w, v) || self.frame(w, v, on) || self.row_word(w, v, on) || self.border_look(w, v) {
            return true;
        }
        match w {
            "caps" => self.cx().caps = on.then_some(true),
            "scaps" => self.cx().small_caps = on.then_some(true),
            "outl" => self.cx().outline = on.then_some(true),
            "shad" => self.cx().shadow = on.then_some(true),
            "embo" => self.cx().emboss = on.then_some(true),
            "impr" => self.cx().engrave = on.then_some(true),
            // The one that comes last is the text's, whose font and size are the usual words'.
            "rtlch" => self.cx().rtl = Some(true),
            "ltrch" => self.cx().rtl = None,
            "noproof" => self.cx().no_proof = on.then_some(true),
            "striked" => {
                self.cx().double_strike = (p == Some(1)).then_some(true);
                self.st.fmt.strike = on;
            }
            // Quarter points, then the same in twips.
            "expnd" => self.cx().spacing = (v != 0).then_some(v.clamp(-6336, 6336) as f32 / 4.0),
            "expndtw" => self.cx().spacing = (v != 0).then_some(points(v)),
            "charscalex" => self.cx().scale = (v != 100 && v > 0).then_some(v.clamp(1, 600) as f32),
            "kerning" => self.cx().kern = (v > 0).then_some(v.min(3276) as f32 / 2.0),
            "ulc" => {
                let c = self.colors.get(v.max(0) as usize).copied().flatten();
                self.cx().underline_color = c;
            }
            "accnone" => self.cx().emphasis = None,
            "accdot" => self.cx().emphasis = Some(EmphasisMark::Dot),
            "acccomma" => self.cx().emphasis = Some(EmphasisMark::Comma),
            "acccircle" => self.cx().emphasis = Some(EmphasisMark::Circle),
            "accunderdot" => self.cx().emphasis = Some(EmphasisMark::UnderDot),
            "lang" => {
                let id = u16::try_from(v).unwrap_or(0);
                // 1024 is text with no language, left unchecked.
                self.cx().no_proof = (id == 1024).then_some(true);
                let own = if self.set.lang == Some(id) { None } else { craft_doc_binary::lang::tag(id) };
                self.cx().lang = own.map(str::to_string);
            }
            "highlight" => {
                let c = self.colors.get(v.max(0) as usize).copied().flatten();
                let pen = c.and_then(|c| Highlight::ALL.into_iter().find(|h| h.rgb() == Some(c)));
                self.st.fmt.highlight = pen;
                // A colour that is none of Word's pens is the text's shading.
                if pen.is_some() || c.is_none() {
                    return true;
                }
                self.st.fmt.background = c;
            }
            "keep" => self.px().keep_lines = Some(on),
            "keepn" => self.px().keep_next = Some(on),
            "contextualspace" => self.px().contextual_spacing = Some(on),
            "sbauto" => self.px().space_before_auto = on.then_some(true),
            "saauto" => self.px().space_after_auto = on.then_some(true),
            "noline" => self.px().suppress_line_numbers = Some(on),
            "indmirror" => self.px().mirror_indents = Some(on),
            "nosnaplinegrid" => self.px().snap_to_grid = Some(!on),
            "hyphpar" => self.px().suppress_hyphens = Some(!on),
            "cbpat" => {
                let c = self.colors.get(v.max(0) as usize).copied().flatten();
                self.px().shading = c;
            }
            "shading" => {
                self.st.ink.0 = v;
                self.px();
            }
            "cfpat" => self.st.ink.1 = self.colors.get(v.max(0) as usize).copied().flatten(),
            "facingp" => self.set.facing = on,
            "margmirror" => self.set.mirror = on,
            "hyphauto" => self.set.hyphenate = on,
            "revisions" => self.set.track = on,
            "viewbksp" => self.set.page_shown = on,
            "deftab" => self.set.tab = (v > 0).then(|| points(v)),
            "deflang" => self.set.lang = u16::try_from(v).ok(),
            "gutter" => self.page.gutter = points(v).max(0.0),
            // Where the notes go and how they are numbered (`\enddoc` is the footnotes').
            "endnotes" | "enddoc" => self.more.notes[0].pos = Some(if w == "enddoc" { NotePos::DocEnd } else { NotePos::SectEnd }),
            "aendnotes" | "aenddoc" => self.more.notes[1].pos = Some(if w == "aenddoc" { NotePos::DocEnd } else { NotePos::SectEnd }),
            _ => {
                let (i, w) = match (w.strip_prefix("aftn"), w.strip_prefix("ftn")) {
                    (Some(w), _) => (1, w),
                    (_, Some(w)) => (0, w),
                    _ => return false,
                };
                return note_option(&mut self.more.notes[i], w, v.max(i32::from(p.is_none())));
            }
        }
        true
    }

    fn tab_stop(&mut self, w: &str, v: i32) -> bool {
        if !tab_word(w) {
            return false;
        }
        let (align, leader) = &mut self.st.tab;
        match w {
            "tqc" => *align = TabAlign::Center,
            "tqr" => *align = TabAlign::Right,
            "tqdec" => *align = TabAlign::Decimal,
            "tldot" => *leader = TabLeader::Dot,
            "tlhyph" | "tleq" => *leader = TabLeader::Hyphen,
            "tlul" | "tlth" => *leader = TabLeader::Underscore,
            "tlmdot" => *leader = TabLeader::MiddleDot,
            _ => {
                let (align, leader) = std::mem::take(&mut self.st.tab);
                let stop = TabStop { pos: points(v), align: if w == "tb" { TabAlign::Bar } else { align }, leader };
                let tabs = self.px().tabs.get_or_insert_with(Vec::new);
                if tabs.len() < MAX_TABS && !tabs.iter().any(|t| t.pos == stop.pos) {
                    tabs.push(stop);
                }
            }
        }
        true
    }

    fn frame(&mut self, w: &str, v: i32, on: bool) -> bool {
        if !frame_word(w) || (w == "abslock" && !on) {
            return frame_word(w);
        }
        // How text goes round it says nothing of a paragraph that isn't in a frame.
        let place = w.starts_with("abs") || w.starts_with("ph") || w.starts_with("pv") || w.starts_with("pos");
        self.st.framed |= place && (v != 0 || !w.starts_with("abs"));
        let f = self.px().frame.get_or_insert_with(|| TextFrame {
            h_anchor: "text".into(),
            v_anchor: "margin".into(),
            wrap: "auto".into(),
            ..TextFrame::default()
        });
        let at = points(v);
        let text = |s: &str| Some(s.to_string());
        match w {
            "absw" => f.w = (v > 0).then_some(at),
            "absh" => (f.h, f.h_exact) = ((v != 0).then_some(at.abs()), v < 0),
            "pvpg" => f.v_anchor = "page".into(),
            "pvmrg" => f.v_anchor = "margin".into(),
            "pvpara" => f.v_anchor = "text".into(),
            "phpg" => f.h_anchor = "page".into(),
            "phmrg" => f.h_anchor = "margin".into(),
            "phcol" => f.h_anchor = "text".into(),
            "posx" | "posnegx" => (f.x, f.x_align) = (at, None),
            "posxl" => f.x_align = text("left"),
            "posxc" => f.x_align = text("center"),
            "posxr" => f.x_align = text("right"),
            "posxi" => f.x_align = text("inside"),
            "posxo" => f.x_align = text("outside"),
            "posy" | "posnegy" => (f.y, f.y_align) = (at, None),
            "posyt" => f.y_align = text("top"),
            "posyc" => f.y_align = text("center"),
            "posyb" => f.y_align = text("bottom"),
            "posyin" => f.y_align = text("inside"),
            "posyout" => f.y_align = text("outside"),
            "dxfrtext" => (f.h_space, f.v_space) = (at.max(0.0), at.max(0.0)),
            "dfrmtxtx" => f.h_space = at.max(0.0),
            "dfrmtxty" => f.v_space = at.max(0.0),
            "nowrap" => f.wrap = "notBeside".into(),
            "overlay" => f.wrap = "none".into(),
            "wrapdefault" => f.wrap = "auto".into(),
            "wraparound" => f.wrap = "around".into(),
            "wraptight" => f.wrap = "tight".into(),
            "wrapthrough" => f.wrap = "through".into(),
            "abslock" => f.anchor_lock = Some(true),
            _ => {}
        }
        true
    }

    /// Changes each border being described: a paragraph's, a cell's, a page's or a run's.
    pub(super) fn with_borders(&mut self, change: impl Fn(&mut Option<Border>)) {
        let sides = |b: &mut Borders, side: char| match side {
            't' => change(&mut b.top),
            'l' => change(&mut b.left),
            'b' => change(&mut b.bottom),
            'r' => change(&mut b.right),
            'w' => change(&mut b.between),
            'x' => [&mut b.top, &mut b.left, &mut b.bottom, &mut b.right].into_iter().for_each(&change),
            _ => {}
        };
        if let Some(c) = self.cell_side {
            return sides(&mut self.def_cur.borders, c);
        }
        match self.st.border_side {
            Some('c') => change(&mut self.cx().border),
            Some(c) if c.is_ascii_uppercase() => {
                let b = self.sec.borders.get_or_insert_with(Default::default);
                sides(b, c.to_ascii_lowercase());
            }
            Some(c) => sides(&mut self.st.borders, c),
            None => {}
        }
    }

    fn border_look(&mut self, w: &str, v: i32) -> bool {
        match w {
            "brdrbtw" | "box" if self.cell_side.is_none() => self.st.border_side = Some(if w == "box" { 'x' } else { 'w' }),
            "chbrdr" => (self.cell_side, self.st.border_side) = (None, Some('c')),
            "pgbrdrt" | "pgbrdrl" | "pgbrdrb" | "pgbrdrr" => {
                self.cell_side = None;
                self.st.border_side = w.chars().last().map(|c| c.to_ascii_uppercase());
            }
            "brsp" => {
                let space = points(v).clamp(0.0, 31.0);
                self.with_borders(|b| {
                    if let Some(b) = b {
                        b.space = space;
                    }
                });
            }
            "brdrsh" => match (self.cell_side, self.st.border_side) {
                (None, Some(c)) if c.is_ascii_uppercase() => self.sec.border_shadow = true,
                (None, Some('t' | 'l' | 'b' | 'r' | 'x')) => self.px().box_shadow = Some(true),
                _ => {}
            },
            _ => return false,
        }
        true
    }

    /// A word of a row's definition.
    fn row_word(&mut self, w: &str, v: i32, on: bool) -> bool {
        let r = &mut self.row_def;
        match w {
            "trleft" => r.left = v,
            "trgaph" => r.gap = Some(v),
            "trrh" => r.height = v,
            "trqc" => r.align = Some(Align::Center),
            "trqr" => r.align = Some(Align::Right),
            "trql" => r.align = None,
            "trkeep" => r.keep = on,
            "trautofit" => r.auto_fit = on,
            "trftsWidth" => r.width.0 = v,
            "trwWidth" => r.width.1 = v,
            "trpaddt" | "trpaddl" | "trpaddb" | "trpaddr" => {
                if let Some(slot) = side(w.chars().last()).and_then(|i| r.pads.get_mut(i)) {
                    *slot = Some(v);
                }
            }
            // Word has a cell's left padding in `\clpadt` and its top one in `\clpadl`.
            "clpadt" | "clpadl" | "clpadb" | "clpadr" => {
                let of = match w.chars().last() {
                    Some('t') => Some('l'),
                    Some('l') => Some('t'),
                    c => c,
                };
                if let Some(slot) = side(of).and_then(|i| self.def_cur.pads.get_mut(i)) {
                    *slot = Some(v);
                }
            }
            "clshdng" => self.def_cur.ink.0 = v,
            "clcfpat" => self.def_cur.ink.1 = self.colors.get(v.max(0) as usize).copied().flatten(),
            "cltxtbrl" | "cltxtbrlv" => self.def_cur.direction = TextDirection::Down,
            "cltxbtlr" => self.def_cur.direction = TextDirection::Up,
            "cltxlrtbv" => self.def_cur.direction = TextDirection::DownLeftToRight,
            _ => return self.table_place(w, v, on),
        }
        true
    }

    fn table_place(&mut self, w: &str, v: i32, on: bool) -> bool {
        if !(w.starts_with("tp") || w.starts_with("tdfrmtxt") || w == "tabsnoovrlp") {
            return false;
        }
        // Word's table with any of these but no place is in the text's flow.
        let f = self.row_def.float.get_or_insert_with(|| TableFloat { overlap: true, v_rel: Anchor::Paragraph, ..TableFloat::default() });
        let at = points(v);
        match w {
            "tphpg" => f.h_rel = Anchor::Page,
            "tphmrg" => f.h_rel = Anchor::Margin,
            "tphcol" => f.h_rel = Anchor::Column,
            "tpvpg" => f.v_rel = Anchor::Page,
            "tpvmrg" => f.v_rel = Anchor::Margin,
            "tpvpara" => f.v_rel = Anchor::Paragraph,
            "tposx" | "tposnegx" => (f.x, f.h_align) = (at, None),
            "tposxl" => f.h_align = Some(FloatAlign::Start),
            "tposxc" => f.h_align = Some(FloatAlign::Center),
            "tposxr" => f.h_align = Some(FloatAlign::End),
            "tposxi" => f.h_align = Some(FloatAlign::Inside),
            "tposxo" => f.h_align = Some(FloatAlign::Outside),
            "tposy" | "tposnegy" => (f.y, f.v_align) = (at, None),
            "tposyt" => f.v_align = Some(FloatAlign::Start),
            "tposyc" => f.v_align = Some(FloatAlign::Center),
            "tposyb" => f.v_align = Some(FloatAlign::End),
            "tposyin" => f.v_align = Some(FloatAlign::Inside),
            "tposyoutv" => f.v_align = Some(FloatAlign::Outside),
            "tdfrmtxtLeft" => f.dist[0] = at,
            "tdfrmtxtTop" => f.dist[1] = at,
            "tdfrmtxtRight" => f.dist[2] = at,
            "tdfrmtxtBottom" => f.dist[3] = at,
            "tabsnoovrlp" => f.overlap = !on,
            _ => return false,
        }
        true
    }
}

impl SecFmt {
    /// A section's word beyond the usual ones.
    pub(super) fn look_word(&mut self, w: &str, v: i32) -> bool {
        match w {
            "guttersxn" => self.gutter = Some(points(v).max(0.0)),
            "vertal" | "vertalb" => self.valign = PageVAlign::Bottom,
            "vertalt" => self.valign = PageVAlign::Top,
            "vertalc" => self.valign = PageVAlign::Center,
            "vertalj" => self.valign = PageVAlign::Justify,
            _ if w.starts_with("saftn") || w.starts_with("sftn") => {
                let i = usize::from(w.starts_with("sa"));
                return note_option(&mut self.notes[i], w.trim_start_matches(['s', 'a']).trim_start_matches("ftn"), v.max(1));
            }
            "rtlsect" => self.rtl = true,
            "ltrsect" => self.rtl = false,
            "linemod" => self.line_numbers().count_by = v.clamp(0, 32_767) as u32,
            "linex" => self.line_numbers().distance = points(v).max(0.0),
            "linestarts" => self.line_numbers().start = v.clamp(0, 32_767) as u32,
            "lineppage" => self.line_numbers().restart = LineNumberRestart::Page,
            "linerestart" => self.line_numbers().restart = LineNumberRestart::Section,
            "linecont" => self.line_numbers().restart = LineNumberRestart::Continuous,
            "pgbrdropt" => {
                self.border_place.pages = match v & 7 {
                    1 => PageBorderPages::First,
                    2 => PageBorderPages::NotFirst,
                    _ => PageBorderPages::All,
                };
                self.border_place.behind = v & 8 != 0;
                self.border_place.from_text = v & 32 == 0;
            }
            _ => return false,
        }
        true
    }

    fn line_numbers(&mut self) -> &mut LineNumbering {
        self.lines.get_or_insert_with(|| LineNumbering { count_by: 0, ..LineNumbering::default() })
    }
}

/// Whether a formatting word belongs to what an `\oldcprops` or `\oldpprops` group may hold.
pub(super) fn is_look(w: &str) -> bool {
    is_char_look(w) || is_para_look(w)
}

/// Whether the reader is where formatting counts.
pub(super) fn formats(d: Dest) -> bool {
    matches!(d, Dest::Body | Dest::OldProps(_))
}
