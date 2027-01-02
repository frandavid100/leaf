//! Leaf: the document written as RTF with all that RTF has a form for, from the word model
//! itself rather than from the flow the other text formats share.
//!
//! RTF carries no inheritance between a paragraph and its style: a paragraph, a run and a style
//! each state all of their formatting. So every one is written resolved, with only what differs
//! from RTF's own defaults (`\pard\plain`).

use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::Arc;

use craft_wordmodel::numbering::{Counters, Level, LevelSuffix};
use craft_wordmodel::para::{Anchor, FloatAlign, NoteKind, OBJ, PTabAlign};
use craft_wordmodel::props::{
    Align, Border, Borders, CellSpacingKind, CharProps, NumRef, EmphasisMark, HeightRule, LineSpacing, ParaProps, TabAlign, TabLeader, TabStop, TableFloat, TextColor,
    TextDirection, TextFrame, Underline, VAlign, VMerge, VertAlign,
};
use craft_wordmodel::resolve::{ResolvedChar, ResolvedPara};
use craft_wordmodel::section::{LineNumberRestart, NotePos, NoteProps, NoteRestart, NumFormat, PageBorderPages, PageVAlign};
use craft_wordmodel::styles::StyleKind;
use craft_wordmodel::{Block, Blocks, Document, InlineObject, Paragraph, SectionProps, Table, symbol_fonts};

use super::model;
use super::export::{Tables, esc, esc_font, rtf_border_style, sect_words};
use crate::date::{date_words, iso_to_dttm};
use crate::write::Interned;

/// Tables in tables written as such; deeper ones give their text to the cell around them.
const MAX_NEST: usize = 8;

/// Twips (or any other unit of `per` to the point) of `v` points.
pub(super) fn units(v: f32, per: f32) -> i64 {
    if v.is_finite() { (v.clamp(-1_584.0, 1_584.0) * per).round() as i64 } else { 0 }
}

pub(super) fn twips(v: f32) -> i64 {
    units(v, 20.0)
}

/// Where text is being written: notes and comments have no notes or comments of their own, and
/// headers, footers and text boxes none either.
#[derive(Clone, Copy, PartialEq)]
pub(super) enum Story {
    Body,
    Note(u32),
    Comment,
    Apart,
}

/// What a control word sets, so that the words of two formattings can be compared.
type Words = Vec<(&'static str, String)>;

pub(super) struct Saver<'a> {
    pub(super) doc: &'a Document,
    pub(super) t: Tables,
    authors: Option<Interned<String, String>>,
    /// `\s` and `\cs` numbers of the styles the text uses, in the order of the stylesheet.
    styles: Vec<(String, StyleKind)>,
    style_index: HashMap<(String, bool), usize>,
    /// The list instances the text uses (`\ls1` is the first).
    nums: Vec<u32>,
    notes_written: [bool; 2],
    /// The first section's headers were written.
    headers_started: bool,
    /// The last runs' formatting, and the control words for it.
    looks: VecDeque<(Option<String>, CharProps, Arc<str>)>,
    story: Story,
    /// Comments whose text was written, and those with a range in the text.
    annotated: HashSet<u32>,
    /// For each field start still to come in the story being written, whether the field is
    /// written as one (see [`Saver::plan`]), and for each field open whether it was, with the
    /// paragraph it opened in.
    fields: VecDeque<bool>,
    open: Vec<Option<usize>>,
    /// The paragraph being written, counted, and its control words.
    para_at: usize,
    para_now: String,
    labels: Counters,
    /// The language `\plain` goes back to (`\deflang`): the text's own.
    lang: u16,
    /// Width of the text in the section being written, points.
    width: f32,
    /// The section being written, and whether it is its headers and footers that are.
    here: &'a SectionProps,
    header: bool,
    /// The sections after the one being written, last first.
    sections: Vec<&'a SectionProps>,
    /// Shapes written, for their `\shplid` and stacking.
    pub(super) shapes: usize,
}

/// The styles with a fixed number: what the reader of an RTF file without our names knows them by.
fn fixed_style(id: &str) -> Option<usize> {
    Some(match id {
        "Normal" => 0,
        "Heading1" => 1,
        "Heading2" => 2,
        "Heading3" => 3,
        "Heading4" => 4,
        "Heading5" => 5,
        "Heading6" => 6,
        "Title" => 7,
        "Quote" => 8,
        "Code" => 9,
        _ => return None,
    })
}

fn underline_word(u: Underline) -> &'static str {
    match u {
        Underline::None => "\\ulnone",
        Underline::Single => "\\ul",
        Underline::Words => "\\ulw",
        Underline::Double => "\\uldb",
        Underline::Thick => "\\ulth",
        Underline::Dotted => "\\uld",
        Underline::Dash => "\\uldash",
        Underline::DashHeavy => "\\ulthdash",
        Underline::DotDash => "\\uldashd",
        Underline::DotDotDash => "\\uldashdd",
        Underline::Wave => "\\ulwave",
        Underline::DoubleWave => "\\ululdbwave",
    }
}

fn align_word(a: Align) -> &'static str {
    match a {
        Align::Center => "\\qc",
        Align::Right => "\\qr",
        Align::Justify => "\\qj",
        Align::Distribute => "\\qd",
        _ => "\\ql",
    }
}

/// `\levelnfc`'s code of a number format: its place among Word's (see `ListLevel::format_of`).
fn format_code(f: NumFormat) -> usize {
    match f {
        NumFormat::None => 255,
        _ => NumFormat::ALL.iter().position(|x| *x == f).filter(|i| *i <= 0x27).unwrap_or(0),
    }
}

impl<'a> Saver<'a> {
    fn new(doc: &'a Document) -> Saver<'a> {
        let base = doc.styles.resolve_char(None, &CharProps::default());
        let mut s = Saver {
            doc,
            t: Tables::new(base.font),
            authors: None,
            styles: Vec::new(),
            style_index: HashMap::new(),
            nums: Vec::new(),
            notes_written: [false; 2],
            headers_started: false,
            looks: VecDeque::new(),
            story: Story::Body,
            annotated: HashSet::new(),
            fields: VecDeque::new(),
            open: Vec::new(),
            para_at: 0,
            para_now: String::new(),
            labels: Counters::default(),
            lang: base.lang.as_deref().and_then(craft_doc_binary::lang::lcid).unwrap_or(1033),
            width: 468.0,
            here: &doc.last_section,
            header: false,
            sections: Vec::new(),
            shapes: 0,
        };
        for id in ["Normal", "Heading1", "Heading2", "Heading3", "Heading4", "Heading5", "Heading6", "Title", "Quote", "Code"] {
            s.style_index.insert((id.to_string(), false), s.styles.len());
            s.styles.push((id.to_string(), StyleKind::Paragraph));
        }
        s
    }

    /// The number of style `id` in this file's stylesheet; none for a style the document lacks.
    fn style(&mut self, id: &str, character: bool) -> Option<usize> {
        if let Some(n) = fixed_style(id).filter(|_| !character) {
            return Some(n);
        }
        if let Some(n) = self.style_index.get(&(id.to_string(), character)) {
            return Some(*n);
        }
        let st = self.doc.styles.get(id).filter(|s| (s.kind == StyleKind::Character) == character && s.kind != StyleKind::Table)?;
        self.style_index.insert((id.to_string(), character), self.styles.len());
        self.styles.push((id.to_string(), st.kind));
        Some(self.styles.len() - 1)
    }

    fn author(&mut self, a: &str) -> usize {
        let authors = self.authors.get_or_insert_with(Interned::new);
        let a = a.trim();
        if a.is_empty() { 0 } else { authors.insert(a.to_string(), || a.to_string()) + 1 }
    }

    /// `auth` and `date` with the author and date of revision `i`.
    fn revision(&mut self, auth: &str, date: &str, i: u32) -> String {
        let Some(r) = self.doc.revisions.get(i as usize) else { return format!("{auth}0") };
        let mut s = format!("{auth}{}", self.author(&r.author));
        if let Some(d) = iso_to_dttm(&r.date) {
            s.push_str(&format!("{date}{}", d as i32));
        }
        s
    }

    fn change_marks(&mut self, ins: Option<u32>, del: Option<u32>) -> String {
        let mut s = String::new();
        if let Some(i) = ins {
            s.push_str(&self.revision("\\revised\\revauth", "\\revdttm", i));
        }
        if let Some(i) = del {
            s.push_str(&self.revision("\\deleted\\revauthdel", "\\revdttmdel", i));
        }
        s
    }

    // ----- Characters

    /// All of a run's formatting, each property with the word that sets it, off included.
    fn char_words(&mut self, c: &ResolvedChar) -> Words {
        // Right-to-left text has its own font, size and weight.
        let own = c.rtl.then(|| c.complex());
        let c = own.as_ref().unwrap_or(c);
        let flag = |on: bool, yes: &str, no: &str| if on { yes.to_string() } else { no.to_string() };
        let mut w: Words = vec![("rtlch", flag(c.rtl, "\\rtlch", "\\ltrch")), ("f", format!("\\f{}", self.t.font(&c.font))), ("fs", format!("\\fs{}", units(c.size, 2.0).clamp(2, 3276)))];
        w.push(("b", flag(c.bold, "\\b", "\\b0")));
        w.push(("i", flag(c.italic, "\\i", "\\i0")));
        w.push(("ul", underline_word(c.underline).to_string()));
        let line = c.underline_color.filter(|_| c.underline != Underline::None).map_or(0, |x| self.t.color(x));
        w.push(("ulc", format!("\\ulc{line}")));
        w.push(("strike", flag(c.strike && !c.double_strike, "\\strike", "\\strike0")));
        w.push(("striked", flag(c.double_strike, "\\striked1", "\\striked0")));
        w.push((
            "script",
            match c.vert_align {
                VertAlign::Superscript => "\\super",
                VertAlign::Subscript => "\\sub",
                VertAlign::Baseline => "\\nosupersub",
            }
            .to_string(),
        ));
        let n = units(c.position, 2.0);
        let up = if n == 0 {
            String::new()
        } else if n > 0 {
            format!("\\up{n}")
        } else {
            format!("\\dn{}", -n)
        };
        // Either takes back the one before it, but for a superscript or a subscript after it.
        let at = w.len() - usize::from(c.vert_align != VertAlign::Baseline);
        w.insert(at, ("up", up));
        let color = match c.color {
            TextColor::Rgb(x) => self.t.color(x),
            TextColor::Auto => 0,
        };
        w.push(("cf", format!("\\cf{color}")));
        w.push(("highlight", format!("\\highlight{}", c.highlight.map_or(0, |x| self.t.color(x)))));
        w.push(("chcbpat", format!("\\chcbpat{}", c.shading.map_or(0, |x| self.t.color(x)))));
        w.push(("caps", flag(c.caps, "\\caps", "\\caps0")));
        w.push(("scaps", flag(c.small_caps, "\\scaps", "\\scaps0")));
        w.push(("v", flag(c.hidden, "\\v", "\\v0")));
        w.push(("outl", flag(c.outline, "\\outl", "\\outl0")));
        w.push(("shad", flag(c.shadow, "\\shad", "\\shad0")));
        w.push(("embo", flag(c.emboss, "\\embo", "\\embo0")));
        w.push(("impr", flag(c.engrave, "\\impr", "\\impr0")));
        let space = units(c.spacing, 20.0);
        w.push(("expnd", format!("\\expnd{}\\expndtw{space}", space / 5)));
        w.push(("charscalex", format!("\\charscalex{}", units(c.scale, 1.0).clamp(1, 600))));
        w.push(("kerning", format!("\\kerning{}", units(c.kern, 2.0).max(0))));
        w.push((
            "acc",
            match c.emphasis {
                EmphasisMark::None => "\\accnone",
                EmphasisMark::Dot => "\\accdot",
                EmphasisMark::Comma => "\\acccomma",
                EmphasisMark::Circle => "\\acccircle",
                EmphasisMark::UnderDot => "\\accunderdot",
            }
            .to_string(),
        ));
        let border = c.border.filter(Border::is_drawn).map_or(String::new(), |b| format!("\\chbrdr{}", self.border_words(b.as_drawn(), true)));
        w.push(("chbrdr", border));
        if let Some(id) = c.lang.as_deref().and_then(craft_doc_binary::lang::lcid) {
            w.push(("lang", if id == self.lang { String::new() } else { format!("\\lang{id}\\langnp{id}") }));
        }
        // After the language, which turns the checking on.
        w.push(("noproof", flag(c.no_proof, "\\noproof", "")));
        w
    }

    /// The words of `words` that say other than what a run has after `\plain`, and always its font
    /// and size: text that says them says all of its formatting, whatever its style.
    fn stated(words: &Words) -> String {
        let mut out = String::new();
        for (key, word) in words {
            let plain = match *key {
                "ul" => word == "\\ulnone",
                "ulc" => word == "\\ulc0",
                "striked" => word == "\\striked0",
                "script" => word == "\\nosupersub",
                "cf" => word == "\\cf0",
                "highlight" => word == "\\highlight0",
                "chcbpat" => word == "\\chcbpat0",
                "expnd" => word == "\\expnd0\\expndtw0",
                "charscalex" => word == "\\charscalex100",
                "kerning" => word == "\\kerning0",
                "acc" => word == "\\accnone",
                "rtlch" => word == "\\ltrch",
                "b" | "i" | "strike" | "caps" | "scaps" | "v" | "outl" | "shad" | "embo" | "impr" => word.ends_with('0'),
                _ => false,
            };
            if !plain {
                out.push_str(word);
            }
        }
        out
    }

    /// The control words of a run with `props` in a paragraph of style `style`.
    fn run_ctl(&mut self, style: Option<&str>, props: &CharProps) -> Arc<str> {
        // Text goes back and forth between a few looks.
        if let Some((_, _, words)) = self.looks.iter().find(|(s, p, _)| s.as_deref() == style && p == props) {
            return words.clone();
        }
        let words: Arc<str> = self.new_run_ctl(style, props).into();
        if self.looks.len() >= 4 {
            self.looks.pop_front();
        }
        self.looks.push_back((style.map(str::to_string), props.clone(), words.clone()));
        words
    }

    fn new_run_ctl(&mut self, style: Option<&str>, props: &CharProps) -> String {
        let now = self.doc.styles.resolve_char(style, props);
        let words = self.char_words(&now);
        let mut out = String::new();
        if let Some(c) = &props.fmt_change {
            // The properties the change altered, as they were, then who changed them and when.
            let old = CharProps { link: props.link.clone(), ins: None, del: None, fmt_change: None, ..c.old.clone() };
            let old = self.doc.styles.resolve_char(style, &old);
            let old: String = self.char_words(&old).into_iter().filter(|o| !words.contains(o)).map(|o| o.1).collect();
            let who = self.revision("\\crauth", "\\crdate", c.rev);
            out.push_str(&format!("{{\\*\\oldcprops {old}{who}}}"));
        }
        out.push_str(&self.change_marks(props.ins, props.del));
        if let Some(n) = props.style.as_deref().and_then(|id| self.style(id, true)) {
            out.push_str(&format!("\\cs{n}"));
        }
        out.push_str(&Self::stated(&words));
        out
    }

    // ----- Paragraphs

    fn border_words(&mut self, b: Border, space: bool) -> String {
        let mut out = format!("{}\\brdrw{}", rtf_border_style(b.style), twips(b.width).clamp(1, 255));
        if space && twips(b.space) > 0 {
            out.push_str(&format!("\\brsp{}", twips(b.space)));
        }
        if let Some(c) = b.color {
            out.push_str(&format!("\\brdrcf{}", self.t.color(c)));
        }
        out
    }

    fn para_borders(&mut self, b: &Borders, shadow: bool) -> String {
        let mut out = String::new();
        for (word, side) in
            [("\\brdrt", b.top), ("\\brdrl", b.left), ("\\brdrb", b.bottom), ("\\brdrr", b.right), ("\\brdrbtw", b.between)]
        {
            if let Some(x) = side.filter(Border::is_drawn) {
                out.push_str(word);
                if shadow {
                    out.push_str("\\brdrsh");
                }
                out.push_str(&self.border_words(x.as_drawn(), true));
            }
        }
        out
    }

    fn frame_words(f: &TextFrame) -> String {
        let mut o = String::new();
        if let Some(w) = f.w {
            o.push_str(&format!("\\absw{}", twips(w)));
        }
        if let Some(h) = f.h {
            o.push_str(&format!("\\absh{}", if f.h_exact { -twips(h) } else { twips(h) }));
        }
        o.push_str(match f.v_anchor.as_str() {
            "page" => "\\pvpg",
            "margin" => "\\pvmrg",
            _ => "\\pvpara",
        });
        o.push_str(match f.h_anchor.as_str() {
            "page" => "\\phpg",
            "margin" => "\\phmrg",
            _ => "\\phcol",
        });
        match f.x_align.as_deref() {
            Some("center") => o.push_str("\\posxc"),
            Some("right") => o.push_str("\\posxr"),
            Some("inside") => o.push_str("\\posxi"),
            Some("outside") => o.push_str("\\posxo"),
            Some("left") => o.push_str("\\posxl"),
            _ if f.x < 0.0 => o.push_str(&format!("\\posnegx{}", twips(f.x))),
            _ => o.push_str(&format!("\\posx{}", twips(f.x))),
        }
        match f.y_align.as_deref() {
            Some("center") => o.push_str("\\posyc"),
            Some("bottom") => o.push_str("\\posyb"),
            Some("top") => o.push_str("\\posyt"),
            Some("inside") => o.push_str("\\posyin"),
            Some("outside") => o.push_str("\\posyout"),
            _ if f.y < 0.0 => o.push_str(&format!("\\posnegy{}", twips(f.y))),
            _ => o.push_str(&format!("\\posy{}", twips(f.y))),
        }
        o.push_str(&format!("\\dfrmtxtx{}\\dfrmtxty{}", twips(f.h_space).max(0), twips(f.v_space).max(0)));
        o.push_str(match f.wrap.as_str() {
            "around" => "\\wraparound",
            "tight" => "\\wraptight",
            "through" => "\\wrapthrough",
            "none" => "\\overlay",
            "notBeside" => "\\nowrap",
            _ => "\\wrapdefault",
        });
        if f.anchor_lock == Some(true) {
            o.push_str("\\abslock1");
        }
        o
    }

    /// The paragraph formatting of `rp`, with its alignment before its direction (see the
    /// reader's `side_align`). Zeros are written only where `said`, the paragraph's own
    /// properties, has them: nothing else tells them from the style's.
    fn para_words(&mut self, rp: &ResolvedPara, said: Option<&ParaProps>) -> String {
        let mut o = String::from(align_word(rp.align));
        if rp.bidi {
            o.push_str("\\rtlpar");
        }
        if let Some(l) = rp.outline_level.filter(|l| *l < 9) {
            o.push_str(&format!("\\outlinelevel{l}"));
        }
        for (on, word) in [
            (rp.page_break_before, "\\pagebb"),
            (rp.keep_lines, "\\keep"),
            (rp.keep_next, "\\keepn"),
            (rp.contextual_spacing, "\\contextualspace"),
            (rp.suppress_line_numbers, "\\noline"),
            (rp.suppress_hyphens, "\\hyphpar0"),
            (rp.mirror_indents, "\\indmirror"),
            (!rp.snap_to_grid, "\\nosnaplinegrid"),
        ] {
            if on {
                o.push_str(word);
            }
        }
        // Written either way: without a word a paragraph follows the document's `\widowctrl`.
        o.push_str(if rp.widow_control { "\\widctlpar" } else { "\\nowidctlpar" });
        let own = |f: fn(&ParaProps) -> Option<f32>| said.is_some_and(|p| f(p).is_some());
        for (word, v, own) in [
            ("sb", rp.space_before, own(|p| p.space_before)),
            ("sa", rp.space_after, own(|p| p.space_after)),
            ("li", rp.indent_left, own(|p| p.indent_left)),
            ("ri", rp.indent_right, own(|p| p.indent_right)),
            ("fi", rp.indent_first, own(|p| p.indent_first)),
        ] {
            if own || twips(v) != 0 {
                o.push_str(&format!("\\{word}{}", twips(v)));
            }
        }
        for (on, word) in [(rp.before_auto, "\\sbauto1"), (rp.after_auto, "\\saauto1")] {
            if on {
                o.push_str(word);
            }
        }
        let line = said.is_some_and(|p| p.line_spacing.is_some());
        match rp.line_spacing {
            LineSpacing::Multiple(m) if line || units(m, 240.0) != 240 => o.push_str(&format!("\\sl{}\\slmult1", units(m, 240.0).max(1))),
            LineSpacing::Exactly(v) => o.push_str(&format!("\\sl{}\\slmult0", -twips(v.abs().max(0.7)))),
            LineSpacing::AtLeast(v) if line || twips(v) > 0 => o.push_str(&format!("\\sl{}\\slmult0", twips(v))),
            _ => {}
        }
        for t in &rp.tabs {
            if t.align == TabAlign::Clear {
                continue;
            }
            if t.align == TabAlign::Bar {
                o.push_str(&format!("\\tb{}", twips(t.pos)));
                continue;
            }
            o.push_str(match t.align {
                TabAlign::Center => "\\tqc",
                TabAlign::Right => "\\tqr",
                TabAlign::Decimal => "\\tqdec",
                _ => "",
            });
            o.push_str(match t.leader {
                TabLeader::Dot => "\\tldot",
                TabLeader::Hyphen => "\\tlhyph",
                TabLeader::Underscore => "\\tlul",
                TabLeader::MiddleDot => "\\tlmdot",
                TabLeader::None => "",
            });
            o.push_str(&format!("\\tx{}", twips(t.pos)));
        }
        if let Some(c) = rp.shading {
            o.push_str(&format!("\\cbpat{}", self.t.color(c)));
        }
        if let Some(b) = rp.borders {
            o.push_str(&self.para_borders(&b, rp.box_shadow));
        }
        if let Some(f) = &rp.frame {
            o.push_str(&Self::frame_words(f));
        }
        o
    }

    /// The list of a paragraph with `props`, when its number or bullet shows.
    fn list_of(&self, rp: &ResolvedPara) -> Option<(NumRef, &'a Level)> {
        let n = rp.numbering.as_ref().filter(|n| n.num != 0)?;
        let level = self.doc.numbering.level(n.num, n.level.min(8))?;
        Some((n.clone(), level))
    }

    /// `props` resolved, its indents those of its list level where it has none of its own (as the
    /// layout places it).
    fn resolved(&self, props: &ParaProps) -> ResolvedPara {
        let mut rp = self.doc.styles.resolve_para(props);
        let own = |v: Option<f32>, chars: Option<f32>| v.is_some() || chars.is_some_and(|c| c != 0.0);
        let own_left = own(props.indent_left, props.indent_left_chars);
        let own_first = own(props.indent_first, props.indent_first_chars);
        if let Some((_, level)) = self.list_of(&rp) {
            let (style_left, style_first) =
                if props.numbering.is_some() { (false, false) } else { self.doc.styles.indents_over_list(props.style.as_deref().unwrap_or("Normal")) };
            if let Some(v) = level.left().filter(|_| !own_left && !style_left) {
                rp.indent_left = v;
            }
            if let Some(v) = level.hang().filter(|_| !own_first && !style_first) {
                rp.indent_first = -v;
            }
        } else if props.numbering.as_ref().is_some_and(|n| n.num == 0) {
            if !own_left {
                rp.indent_left = 0.0;
            }
            if !own_first {
                rp.indent_first = 0.0;
            }
        }
        rp
    }

    fn list_words(&mut self, rp: &ResolvedPara) -> String {
        let Some((n, _)) = self.list_of(rp) else { return String::new() };
        let ls = match self.nums.iter().position(|x| *x == n.num) {
            Some(i) => i + 1,
            None => {
                self.nums.push(n.num);
                self.nums.len()
            }
        };
        format!("\\ls{ls}\\ilvl{}", n.level.min(8))
    }

    /// `\pard\plain` and the paragraph's formatting, with the tab stops `more`.
    fn para_ctl(&mut self, props: &ParaProps, nest: usize, more: &[TabStop], old: bool) -> String {
        let mut rp = self.resolved(props);
        rp.tabs.extend_from_slice(more);
        let mut out = String::from("\\pard\\plain");
        if nest > 0 {
            out.push_str("\\intbl");
        }
        if nest > 1 {
            out.push_str(&format!("\\itap{nest}"));
        }
        if let Some(n) = self.style(&rp.style, false).filter(|n| *n > 0) {
            out.push_str(&format!("\\s{n}"));
        }
        out.push_str(&self.para_words(&rp, old.then_some(props)));
        out.push_str(&self.list_words(&rp));
        out
    }

    fn para(&mut self, p: &Paragraph, nest: usize, end: &str, out: &mut String) {
        let style = p.props.style.as_deref();
        // A positional tab is a tab to a stop where the text area's centre or right edge is.
        let mut stops: Vec<TabStop> = Vec::new();
        for o in &p.objects {
            if let InlineObject::PositionalTab { align, leader, .. } = o {
                let (pos, align) = match align {
                    PTabAlign::Center => (self.width / 2.0, TabAlign::Center),
                    PTabAlign::Right => (self.width, TabAlign::Right),
                    PTabAlign::Left => continue,
                };
                if !stops.iter().any(|s| s.align == align) {
                    stops.push(TabStop { pos, align, leader: *leader });
                }
            }
        }
        let words = self.para_ctl(&p.props, nest, &stops, false);
        self.para_at += 1;
        out.push_str(&words);
        if let Some(c) = &p.props.fmt_change {
            let old = self.para_ctl(&c.old, nest, &[], true);
            let who = self.revision("\\prauth", "\\prdate", c.rev);
            out.push_str(&format!("{{\\*\\oldpprops {old}}}{who}"));
        }
        // The mark's formatting: an empty paragraph's height, and its number's.
        let mark = CharProps { ins: None, del: None, fmt_change: None, link: None, hidden: None, ..p.mark.clone() };
        let mark = self.run_ctl(style, &mark);
        let rp = self.doc.styles.resolve_para(&p.props);
        if let Some((n, _)) = self.list_of(&rp)
            && let Some((label, level)) = self.labels.next_label(&self.doc.numbering, n.num, n.level.min(8))
        {
            // For the readers without list tables: what the number or bullet shows.
            let label = level.chr.font.as_deref().map_or_else(|| label.clone(), |f| symbol_fonts::map_text(f, &label));
            let gap = match level.suffix {
                LevelSuffix::Tab => "\\tab",
                LevelSuffix::Space => " ",
                LevelSuffix::Nothing => "",
            };
            out.push_str(&format!("{{\\listtext\\pard\\plain {}{gap}}}", esc(&label)));
        }
        self.para_now = words;
        self.inlines(p, style, out);
        let change = self.change_marks(p.mark.ins, p.mark.del);
        if !change.is_empty() || p.text.is_empty() {
            out.push_str(&format!("{{{mark}{change}{end}}}"));
        } else {
            // The text has groups of its own, so this is only the mark's.
            out.push_str(&format!("{mark}{end}"));
        }
        out.push('\n');
    }

    // ----- Text and objects

    /// For each field start in `bl`, in order, whether its end is where RTF can close it: in the
    /// same run of paragraphs, with no table or section break between. What the others show is
    /// written as text.
    fn plan(bl: &Blocks) -> VecDeque<bool> {
        let mut plan = VecDeque::new();
        let mut open: Vec<usize> = Vec::new();
        for b in bl.iter() {
            let Block::Para(p) = &**b else {
                open.clear();
                continue;
            };
            for o in &p.objects {
                match o {
                    InlineObject::FieldStart { .. } => {
                        open.push(plan.len());
                        plan.push_back(false);
                    }
                    InlineObject::FieldEnd => {
                        if let Some(written) = open.pop().and_then(|i| plan.get_mut(i)) {
                            *written = true;
                        }
                    }
                    _ => {}
                }
            }
            if p.section.is_some() {
                open.clear();
            }
        }
        plan
    }

    /// Ends the link being written and starts `target`'s, when it is another.
    fn link_to(now: &mut Option<String>, target: Option<&str>, out: &mut String) {
        if now.as_deref() == target {
            return;
        }
        if now.is_some() {
            out.push_str("}}");
        }
        if let Some(l) = target {
            // In a field's quotes `\\` is one backslash; a quote is stored as `%22`.
            let quoted = l.replace('\\', "\\\\").replace('"', "%22");
            out.push_str(&format!("{{\\field{{\\*\\fldinst{{HYPERLINK \"{}\"}}}}{{\\fldrslt", esc(&quoted)));
        }
        *now = target.map(str::to_string);
    }

    fn inlines(&mut self, p: &Paragraph, style: Option<&str>, out: &mut String) {
        let mut objects = p.objects.iter();
        let mut link: Option<String> = None;
        for (range, props) in p.run_ranges() {
            let Some(text) = p.text.get(range) else { continue };
            // A script, `file:`, UNC or other non-web target is written as plain text, as the
            // HTML and Markdown exporters do: Word follows a HYPERLINK field's target on click,
            // and a UNC one leaks the reader's NTLM credentials.
            let target = props.link.as_deref().filter(|l| craft_wordmodel::link::is_safe_href(l));
            let ctl = self.run_ctl(style, props);
            let mut rest = text;
            while !rest.is_empty() {
                let (plain, after) = match rest.find(OBJ) {
                    Some(i) => (rest.get(..i).unwrap_or(""), rest.get(i + OBJ.len_utf8()..)),
                    None => (rest, None),
                };
                if !plain.is_empty() {
                    Self::link_to(&mut link, target, out);
                    out.push_str(&format!("{{{ctl} {}}}", esc(plain)));
                }
                let Some(after) = after else { break };
                if let Some(o) = objects.next() {
                    let edge = matches!(o, InlineObject::FieldStart { .. } | InlineObject::FieldEnd);
                    Self::link_to(&mut link, target.filter(|_| !edge), out);
                    self.object(o, props, style, &ctl, out);
                }
                rest = after;
            }
        }
        Self::link_to(&mut link, None, out);
    }

    fn object(&mut self, o: &InlineObject, props: &CharProps, style: Option<&str>, ctl: &str, out: &mut String) {
        let hidden = self.doc.styles.resolve_char(style, props).hidden;
        let commented = |id: &u32| self.story == Story::Body && self.doc.comments.contains_key(id);
        let locked_word = |locked: bool| if locked { "\\fldlock" } else { "" };
        match o {
            InlineObject::Field { instr, result, locked, .. } => {
                let lock = locked_word(*locked);
                out.push_str(&format!("{{\\field{lock}{{\\*\\fldinst {{{ctl} {}}}}}{{\\fldrslt {{{ctl} {}}}}}}}", esc(instr.trim()), esc(result)));
            }
            InlineObject::FieldStart { instr, locked, form, .. } => {
                let written = self.fields.pop_front().unwrap_or(false);
                self.open.push(written.then_some(self.para_at));
                if written {
                    let lock = locked_word(*locked);
                    let form = super::more::write_form(form).unwrap_or_default();
                    out.push_str(&format!("{{\\field{lock}{{\\*\\fldinst {{{ctl} {}}}{form}}}{{\\fldrslt ", esc(instr.trim())));
                }
            }
            InlineObject::FieldEnd => {
                if let Some(Some(at)) = self.open.pop() {
                    out.push_str("}}");
                    if at != self.para_at {
                        // The groups' end brings back the formatting of the paragraph they
                        // started in.
                        out.push_str(&self.para_now);
                        out.push(' ');
                    }
                }
            }
            InlineObject::NoteRef { kind, id, custom } => self.note(*kind, *id, custom, hidden, out),
            InlineObject::BookmarkStart { name } => out.push_str(&format!("{{\\*\\bkmkstart {}}}", esc(name))),
            InlineObject::BookmarkEnd { name } => out.push_str(&format!("{{\\*\\bkmkend {}}}", esc(name))),
            InlineObject::CommentStart { id } if commented(id) => out.push_str(&format!("{{\\*\\atrfstart {id}}}")),
            InlineObject::CommentEnd { id } if commented(id) => {
                out.push_str(&format!("{{\\*\\atrfend {id}}}"));
                if self.annotated.insert(*id) {
                    self.comment(*id, out);
                }
            }
            InlineObject::Equation { linear: text, .. } | InlineObject::Ruby { base: text, .. } | InlineObject::Opaque { text, .. } => {
                if !text.is_empty() {
                    out.push_str(&format!("{{{ctl} {}}}", esc(text)));
                }
            }
            InlineObject::PositionalTab { .. } => out.push_str(&format!("{{{ctl}\\tab}}")),
            // A hidden object would be written as a visible one.
            InlineObject::Image { .. } | InlineObject::Shape { .. } | InlineObject::Group { .. } if !hidden => self.drawing(o, props.link.as_deref(), out),
            _ => {}
        }
    }

    /// The blocks of a story of its own, in the place of the text being written.
    pub(super) fn apart(&mut self, bl: &Blocks, story: Story, out: &mut String) {
        let fields = std::mem::take(&mut self.fields);
        let open = std::mem::take(&mut self.open);
        let now = std::mem::take(&mut self.para_now);
        let labels = std::mem::take(&mut self.labels);
        let at = std::mem::replace(&mut self.story, story);
        self.blocks(bl, 0, "\\par", out);
        self.fields = fields;
        self.open = open;
        self.para_now = now;
        self.labels = labels;
        self.story = at;
    }

    fn note(&mut self, kind: NoteKind, id: u32, custom: &str, hidden: bool, out: &mut String) {
        match self.story {
            Story::Note(own) if own == id => {
                let mark = if custom.is_empty() { "\\chftn".to_string() } else { format!(" {}", esc(custom)) };
                out.push_str(&format!("{{\\super{mark}}}"));
                return;
            }
            Story::Body if !hidden => {}
            _ => return,
        }
        let Some(part) = self.doc.parts.get(&id) else { return };
        let endnote = kind == NoteKind::Endnote;
        if let Some(written) = self.notes_written.get_mut(usize::from(endnote)) {
            *written = true;
        }
        let mark = if custom.is_empty() { "\\chftn".to_string() } else { format!(" {}", esc(custom)) };
        out.push_str(&format!("{{\\super{mark}}}{{\\footnote{} ", if endnote { "\\ftnalt" } else { "" }));
        self.apart(&part.blocks, Story::Note(id), out);
        out.push('}');
    }

    fn comment(&mut self, id: u32, out: &mut String) {
        let Some(c) = self.doc.comments.get(&id) else { return };
        let Some(part) = self.doc.parts.get(&c.part) else { return };
        out.push_str(&format!(
            "{{\\*\\atnid {}}}{{\\*\\atnauthor {}}}\\chatn{{\\*\\annotation{{\\*\\atnref {id}}}",
            esc(&c.initials),
            esc(&c.author)
        ));
        if let Some(d) = date_words(&c.date) {
            out.push_str(&format!("{{\\*\\atndate {d}}}"));
        }
        out.push('\n');
        self.apart(&part.blocks, Story::Comment, out);
        out.push('}');
    }

    // ----- Blocks and tables

    /// `bl` with its last paragraph ended by `last`, in a table's cell when `nest` is over 0.
    fn blocks(&mut self, bl: &Blocks, nest: usize, last: &str, out: &mut String) {
        let fields = std::mem::replace(&mut self.fields, Self::plan(bl));
        let open = std::mem::take(&mut self.open);
        let n = bl.len();
        let mut ended = false;
        for (i, b) in bl.iter().enumerate() {
            match &**b {
                Block::Para(p) => {
                    ended = i + 1 == n;
                    let end = if ended { last } else { "\\par" };
                    let breaks = p.section.is_some() && nest == 0 && self.story == Story::Body;
                    match if breaks { self.sections.pop() } else { None } {
                        Some(next) => {
                            self.para(p, nest, "\\sect", out);
                            self.section(next, out);
                            // A body that ends on the break keeps its last section: an empty
                            // paragraph holds it.
                            if ended {
                                out.push_str("\\pard\\plain \\par\n");
                            }
                        }
                        None => self.para(p, nest, end, out),
                    }
                }
                Block::Table(t) if nest < MAX_NEST => {
                    ended = false;
                    self.table(t, nest + 1, out);
                }
                Block::Table(t) => {
                    ended = false;
                    for c in t.rows.iter().flat_map(|r| r.cells.iter()) {
                        self.flat(&c.blocks, nest, 0, out);
                    }
                }
            }
        }
        if !ended && (nest > 0 || n == 0) {
            let words = self.para_ctl(&ParaProps::default(), nest, &[], false);
            out.push_str(&format!("{words} {last}\n"));
        }
        self.fields = fields;
        self.open = open;
    }

    /// The paragraphs of tables too deep to be written as tables.
    fn flat(&mut self, bl: &Blocks, nest: usize, depth: usize, out: &mut String) {
        for b in bl.iter() {
            match &**b {
                Block::Para(p) => self.para(p, nest, "\\par", out),
                Block::Table(t) if depth < craft_wordmodel::table::MAX_TABLE_DEPTH => {
                    for c in t.rows.iter().flat_map(|r| r.cells.iter()) {
                        self.flat(&c.blocks, nest, depth + 1, out);
                    }
                }
                Block::Table(_) => {}
            }
        }
    }

    fn table(&mut self, t: &'_ Table, nest: usize, out: &mut String) {
        let style = t.props.style.as_deref().and_then(|id| self.doc.styles.table_style(id));
        let ncols =
            t.rows.iter().map(|r| r.first_grid() + r.cells.iter().map(|c| c.span()).sum::<usize>() + r.grid_after()).max().unwrap_or(0).max(t.grid.len()).max(1);
        // A grid that leaves a column out gives all of them an equal share.
        let known = t.grid.len() == ncols && t.grid.iter().all(|w| w.is_finite() && *w > 0.0);
        let grid: Vec<f32> = if known { t.grid.clone() } else { vec![self.width / ncols as f32; ncols] };
        let before = |g: usize| grid.iter().take(g).sum::<f32>();
        let left = t.props.indent.unwrap_or(0.0) - model::table_outdent(self.doc, t, nest - 1);
        let margins = t.props.cell_margins.unwrap_or([0.0, 5.4, 0.0, 5.4]);
        let (cell_end, nested) = if nest > 1 { ("\\nestcell", true) } else { ("\\cell", false) };
        for (ri, r) in t.rows.iter().enumerate() {
            let own = r.props.exceptions.as_deref();
            let margins = own.and_then(|e| e.cell_margins).unwrap_or(margins);
            let left = own.and_then(|e| e.indent).unwrap_or(left);
            let mut def = format!("\\trowd\\trgaph{}", (twips(margins[1]) + twips(margins[3])) / 2);
            match own.and_then(|e| e.align).or(t.props.align) {
                Some(Align::Center) => def.push_str("\\trqc"),
                Some(Align::Right) => def.push_str("\\trqr"),
                _ => {}
            }
            def.push_str(&format!("\\trleft{}", twips(left + before(r.first_grid()))));
            if t.props.bidi_visual {
                def.push_str("\\rtlrow\\taprtl");
            }
            if r.props.header {
                def.push_str("\\trhdr");
            }
            if r.props.cant_split {
                def.push_str("\\trkeep");
            }
            match (r.props.height, r.props.height_rule) {
                (Some(h), HeightRule::Exact) => def.push_str(&format!("\\trrh{}", -twips(h))),
                (Some(h), _) if twips(h) > 0 => def.push_str(&format!("\\trrh{}", twips(h))),
                _ => {}
            }
            if !t.props.fixed {
                def.push_str("\\trautofit1");
            }
            match (t.props.width_pct, t.props.width) {
                (Some(p), _) => def.push_str(&format!("\\trftsWidth2\\trwWidth{}", units(p, 50.0).max(0))),
                (None, Some(w)) if twips(w) > 0 => def.push_str(&format!("\\trftsWidth3\\trwWidth{}", twips(w))),
                _ => {}
            }
            for (side, v) in [("t", margins[0]), ("l", margins[1]), ("b", margins[2]), ("r", margins[3])] {
                def.push_str(&format!("\\trpadd{side}{}\\trpaddf{side}3", twips(v).max(0)));
            }
            if let Some(gap) = r.props.cell_spacing.or(t.props.cell_spacing).filter(|s| s.kind == CellSpacingKind::Dxa) {
                for side in ["t", "l", "b", "r"] {
                    def.push_str(&format!("\\trspd{side}{}\\trspdf{side}3", gap.width.min(1584 * 20)));
                }
            }
            if let Some(f) = &t.props.float {
                def.push_str(&Self::float_words(f));
            }
            let mut text = String::new();
            let mut g = r.first_grid();
            let mut edge = 0i64;
            for (ci, c) in r.cells.iter().enumerate() {
                let look = model::cell_look(self.doc, t, style.as_ref(), (ri, ci), ncols);
                g += c.span();
                match c.props.vmerge {
                    VMerge::Restart => def.push_str("\\clvmgf"),
                    VMerge::Continue => def.push_str("\\clvmrg"),
                    VMerge::None => {}
                }
                match look.as_ref().and_then(|l| l.v_align) {
                    Some(VAlign::Top) => def.push_str("\\clvertalt"),
                    Some(VAlign::Center) => def.push_str("\\clvertalc"),
                    Some(VAlign::Bottom) => def.push_str("\\clvertalb"),
                    None => {}
                }
                if let Some(b) = look.as_ref().map(|l| l.borders) {
                    for (word, side) in [("\\clbrdrt", b.top), ("\\clbrdrl", b.left), ("\\clbrdrb", b.bottom), ("\\clbrdrr", b.right)] {
                        // A drawn line of width 0 (a DOCX table border without `w:sz`) at the
                        // thinnest line: RTF has no border that is drawn and takes no room.
                        if let Some(x) = side.filter(Border::is_drawn) {
                            def.push_str(word);
                            def.push_str(&self.border_words(x.as_drawn(), false));
                        }
                    }
                }
                if let Some(x) = look.as_ref().and_then(|l| l.fill) {
                    def.push_str(&format!("\\clcbpat{}", self.t.color(x)));
                }
                def.push_str(match c.props.text_direction {
                    TextDirection::Horizontal => "",
                    TextDirection::Down => "\\cltxtbrl",
                    TextDirection::Up => "\\cltxbtlr",
                    TextDirection::DownLeftToRight => "\\cltxlrtbv",
                });
                for (on, word) in [(c.props.no_wrap, "\\clNoWrap"), (c.props.fit_text == Some(true), "\\clFitText"), (c.props.hide_mark, "\\clhidemark")] {
                    if on {
                        def.push_str(word);
                    }
                }
                if c.props.margins.is_some() || c.props.partial_margins.is_some() {
                    let m = c.props.resolved_margins(margins);
                    // Word's own files have a cell's left margin in `\clpadt` and its top one in
                    // `\clpadl`, the other way round from what the words say.
                    for (side, v) in [("t", m[1]), ("l", m[0]), ("b", m[2]), ("r", m[3])] {
                        def.push_str(&format!("\\clpad{side}{}\\clpadf{side}3", twips(v).max(0)));
                    }
                }
                // Each edge to the right of the last, or Word takes the file as damaged.
                edge = twips(left + before(g)).max(if ci == 0 { twips(left) + 1 } else { edge + 1 });
                def.push_str(&format!("\\cellx{edge}"));
                match &look {
                    Some(l) if c.props.vmerge != VMerge::Continue => self.blocks(&l.blocks, nest, cell_end, &mut text),
                    _ if !c.blocks.is_empty() => self.blocks(&c.blocks, nest, cell_end, &mut text),
                    _ => text.push_str(&format!("\\pard\\plain\\intbl{} {cell_end}\n", if nested { format!("\\itap{nest}") } else { String::new() })),
                }
            }
            if r.cells.is_empty() {
                continue;
            }
            if nested {
                out.push_str(&text);
                out.push_str(&format!("{{\\*\\nesttableprops{def}\\nestrow}}{{\\nonesttables\\par}}\n"));
            } else {
                out.push_str(&def);
                out.push('\n');
                out.push_str(&text);
                out.push_str("\\row\n");
            }
        }
    }

    fn float_words(f: &TableFloat) -> String {
        let mut o = String::from(match f.h_rel {
            Anchor::Page => "\\tphpg",
            Anchor::Margin => "\\tphmrg",
            _ => "\\tphcol",
        });
        o.push_str(match f.v_rel {
            Anchor::Page => "\\tpvpg",
            Anchor::Margin => "\\tpvmrg",
            _ => "\\tpvpara",
        });
        let place = |axis: &str, at: f32, align: Option<FloatAlign>, names: [&str; 5]| match align {
            Some(a) => {
                let i = match a {
                    FloatAlign::Start => 0,
                    FloatAlign::Center => 1,
                    FloatAlign::End => 2,
                    FloatAlign::Inside => 3,
                    FloatAlign::Outside => 4,
                };
                format!("\\tpos{axis}{}", names.get(i).copied().unwrap_or("c"))
            }
            None if at < 0.0 => format!("\\tposneg{axis}{}", twips(at)),
            None => format!("\\tpos{axis}{}", twips(at)),
        };
        o.push_str(&place("x", f.x, f.h_align, ["l", "c", "r", "i", "o"]));
        o.push_str(&place("y", f.y, f.v_align, ["t", "c", "b", "in", "outv"]));
        for (side, v) in ["Left", "Top", "Right", "Bottom"].into_iter().zip(f.dist_from_text()) {
            o.push_str(&format!("\\tdfrmtxt{side}{}", twips(v)));
        }
        if !f.overlap {
            o.push_str("\\tabsnoovrlp1");
        }
        o
    }

    // ----- Sections

    /// `\sectd`, a section's formatting and its headers and footers.
    fn section(&mut self, s: &'a SectionProps, out: &mut String) {
        self.width = s.text_width();
        self.here = s;
        let mut o = sect_words(s);
        o.truncate(o.trim_end().len());
        if twips(s.gutter) > 0 {
            o.push_str(&format!("\\guttersxn{}", twips(s.gutter)));
        }
        o.push_str(match s.valign {
            PageVAlign::Top => "",
            PageVAlign::Center => "\\vertalc",
            PageVAlign::Justify => "\\vertalj",
            PageVAlign::Bottom => "\\vertalb",
        });
        if s.rtl {
            o.push_str("\\rtlsect");
        }
        if let Some(l) = &s.line_numbers {
            o.push_str(&format!("\\linemod{}\\linex{}\\linestarts{}", l.count_by.clamp(1, 32_767), twips(l.distance).max(0), l.start.min(32_767)));
            o.push_str(match l.restart {
                LineNumberRestart::Page => "\\lineppage",
                LineNumberRestart::Section => "\\linerestart",
                LineNumberRestart::Continuous => "\\linecont",
            });
        }
        if let Some(b) = &s.page_borders {
            for (word, side) in [("\\pgbrdrt", b.top), ("\\pgbrdrl", b.left), ("\\pgbrdrb", b.bottom), ("\\pgbrdrr", b.right)] {
                if let Some(x) = side.filter(Border::is_drawn) {
                    let shadow = if s.page_border_place.shadow { "\\brdrsh" } else { "" };
                    o.push_str(&format!("{word}{shadow}{}", self.border_words(x.as_drawn(), true)));
                }
            }
            let place = &s.page_border_place;
            let pages = match place.pages {
                PageBorderPages::All => 0,
                PageBorderPages::First => 1,
                PageBorderPages::NotFirst => 2,
            };
            o.push_str(&format!("\\pgbrdropt{}", pages + if place.behind { 8 } else { 0 } + if place.from_text { 0 } else { 32 }));
        }
        o.push_str(&note_words(&s.footnote_pr, "sftn"));
        o.push_str(&note_words(&s.endnote_pr, "saftn"));
        o.push('\n');
        self.header = true;
        let facing = self.doc.settings.even_odd_headers;
        // The watermark goes in every header, and in one of its own where the document has none.
        let mark = self.doc.settings.watermark.as_ref().filter(|w| !w.text.trim().is_empty());
        let first = !std::mem::replace(&mut self.headers_started, true);
        for (word, set) in [("header", &s.headers), ("footer", &s.footers)] {
            let mark = mark.filter(|_| word == "header");
            for (suffix, id) in [(if facing { "r" } else { "" }, set.default), ("l", set.even), ("f", set.first)] {
                let part = id.and_then(|id| self.doc.parts.get(&id));
                if let Some(mark) = mark.filter(|_| part.is_none() && first && suffix != "l" && (suffix != "f" || s.title_page)) {
                    o.push_str(&format!("{{\\{word}{suffix} \\pard\\plain{}\\par}}\n", self.watermark(mark)));
                }
                if let Some(part) = part {
                    o.push_str(&format!("{{\\{word}{suffix} "));
                    if let Some(mark) = mark {
                        o.push_str(&self.watermark(mark));
                    }
                    self.apart(&part.blocks, Story::Apart, &mut o);
                    o.push_str("}\n");
                }
            }
        }
        self.header = false;
        out.push_str(&o);
    }

    /// The section whose text, headers or footers are being written.
    pub(super) fn section_now(&self) -> &'a SectionProps {
        self.here
    }

    pub(super) fn in_header(&self) -> bool {
        self.header
    }

    // ----- The tables at the start of the file

    /// The stylesheet: the styles the text uses and those of the document's own.
    fn stylesheet(&mut self) -> String {
        for st in &self.doc.styles.styles {
            if !st.hidden && !st.builtin && st.kind != StyleKind::Table {
                let _ = self.style(&st.id, st.kind == StyleKind::Character);
            }
        }
        let mut out = String::from("{\\stylesheet");
        // A style adds those it is based on, goes on with and is linked to, at the end.
        let mut i = 0;
        while let Some((id, kind)) = self.styles.get(i).cloned() {
            i += 1;
            let n = i - 1;
            let Some(st) = self.doc.styles.get(&id) else { continue };
            let character = kind == StyleKind::Character;
            let mut ties = String::new();
            if let Some(b) = st.based_on.as_deref().filter(|b| *b != id).and_then(|b| self.style(b, character)) {
                ties.push_str(&format!("\\sbasedon{b}"));
            }
            if !character {
                let next = st.next.as_deref().and_then(|x| self.style(x, false)).unwrap_or(n);
                ties.push_str(&format!("\\snext{next}"));
            }
            if let Some(l) = st.linked.as_deref().and_then(|l| self.style(l, !character)) {
                ties.push_str(&format!("\\slink{l}"));
            }
            if st.quick {
                ties.push_str("\\sqformat");
            }
            let name = esc(&style_name(&st.name).replace(';', ","));
            if character {
                let props = CharProps { style: Some(id.clone()), ..CharProps::default() };
                let own = self.doc.styles.resolve_char(None, &props);
                let bare = self.doc.styles.resolve_char(None, &CharProps::default());
                let bare = self.char_words(&bare);
                let own: String = self.char_words(&own).into_iter().filter(|w| !bare.contains(w)).map(|w| w.1).collect();
                out.push_str(&format!("\n{{\\*\\cs{n}\\additive{own}{ties} {name};}}"));
            } else {
                let rp = self.resolved(&ParaProps { style: Some(id.clone()), ..ParaProps::default() });
                let words = format!("{}{}", self.para_words(&rp, None), self.list_words(&rp));
                let chr = self.doc.styles.resolve_char(Some(&id), &CharProps::default());
                let chr = Self::stated(&self.char_words(&chr));
                out.push_str(&format!("\n{{\\s{n}{words}{chr}{ties} {name};}}"));
            }
        }
        out.push_str("}\n");
        out
    }

    fn list_level(&mut self, l: &Level) -> String {
        let code = format_code(l.format);
        let jc = match l.align {
            Align::Center => 1,
            Align::Right => 2,
            _ => 0,
        };
        let follow = match l.suffix {
            LevelSuffix::Tab => 0,
            LevelSuffix::Space => 1,
            LevelSuffix::Nothing => 2,
        };
        let mut o = format!(
            "{{\\listlevel\\levelnfc{code}\\levelnfcn{code}\\leveljc{jc}\\leveljcn{jc}\\levelfollow{follow}\\levelstartat{}\\levelspace0\\levelindent0",
            l.start.min(32_767)
        );
        if l.legal {
            o.push_str("\\levellegal1");
        }
        if !l.restart {
            o.push_str("\\levelnorestart1");
        }
        // The text's length, then the text with each `%n` as the number of its level, and where
        // those are in it.
        let (mut text, mut places, mut len) = (String::new(), String::new(), 0usize);
        let mut chars = l.text.chars().peekable();
        while let Some(c) = chars.next() {
            if len >= 250 {
                break;
            }
            match chars.peek().and_then(|d| d.to_digit(10)).filter(|d| c == '%' && *d > 0) {
                Some(d) => {
                    chars.next();
                    len += 1;
                    text.push_str(&format!("\\'{:02x}", d - 1));
                    places.push_str(&format!("\\'{len:02x}"));
                }
                None => {
                    len += c.len_utf16();
                    text.push_str(&esc(&c.to_string()));
                }
            }
        }
        o.push_str(&format!("{{\\leveltext\\'{len:02x}{text};}}{{\\levelnumbers{places};}}"));
        if !l.chr.is_empty() {
            // Only what the level says of its number: the rest is the paragraph's.
            let bare = self.doc.styles.resolve_char(None, &CharProps::default());
            let bare = self.char_words(&bare);
            let own = self.doc.styles.resolve_char(None, &l.chr);
            let own: String = self.char_words(&own).into_iter().filter(|w| !bare.contains(w)).map(|w| w.1).collect();
            o.push_str(&own);
        }
        if let Some(v) = l.hang() {
            o.push_str(&format!("\\fi{}", -twips(v)));
        }
        if let Some(v) = l.left() {
            o.push_str(&format!("\\li{0}\\lin{0}", twips(v)));
        }
        if let Some(v) = l.tab {
            o.push_str(&format!("\\jclisttab\\tx{}", twips(v)));
        }
        o.push('}');
        o
    }

    fn list_tables(&mut self) -> String {
        let doc = self.doc;
        let mut abstracts: Vec<u32> = Vec::new();
        let (mut lists, mut overrides) = (String::new(), String::new());
        for (i, num) in self.nums.clone().into_iter().enumerate() {
            let (Some(n), Some(a)) = (doc.numbering.num(num), doc.numbering.abstract_of(num)) else { continue };
            let id = match abstracts.iter().position(|x| *x == a.id) {
                Some(i) => i + 1,
                None => {
                    abstracts.push(a.id);
                    let id = abstracts.len();
                    lists.push_str(&format!("\n{{\\list\\listtemplateid{id}"));
                    for l in 0..9 {
                        lists.push_str(&match a.levels.get(l) {
                            Some(level) => self.list_level(level),
                            None => self.list_level(&Level { format: NumFormat::None, text: String::new(), ..Level::default() }),
                        });
                    }
                    lists.push_str(&format!("{{\\listname {};}}\\listid{id}}}", esc(&a.name.as_deref().unwrap_or("").replace(';', ","))));
                    id
                }
            };
            // A level's own start or definition comes after those of the levels above it.
            let own = |l: u8| {
                let start = n.start_overrides.iter().find(|(k, _)| *k == l).map(|(_, s)| *s);
                (start, n.level_overrides.iter().find(|(k, _)| *k == l).map(|(_, d)| d))
            };
            let count = (0..9u8).rev().find(|l| own(*l) != (None, None)).map_or(0, |l| l + 1);
            overrides.push_str(&format!("{{\\listoverride\\listid{id}\\listoverridecount{count}"));
            for l in 0..count {
                let (start, level) = own(l);
                overrides.push_str("{\\lfolevel");
                if let Some(s) = start {
                    overrides.push_str("\\listoverridestartat");
                    if level.is_none() {
                        overrides.push_str(&format!("\\levelstartat{}", s.min(32_767)));
                    }
                }
                if let Some(level) = level {
                    overrides.push_str("\\listoverrideformat");
                    let level = Level { start: start.unwrap_or(level.start), ..level.clone() };
                    overrides.push_str(&self.list_level(&level));
                }
                overrides.push('}');
            }
            overrides.push_str(&format!("\\ls{}}}", i + 1));
        }
        if overrides.is_empty() {
            return String::new();
        }
        format!("{{\\*\\listtable{lists}}}\n{{\\*\\listoverridetable{overrides}}}\n")
    }

    /// The document's own settings and its first section's page.
    fn document_words(&self, s: &SectionProps) -> String {
        let set = &self.doc.settings;
        let mut o = String::new();
        if twips(set.default_tab) > 0 && twips(set.default_tab) != 720 {
            o.push_str(&format!("\\deftab{}", twips(set.default_tab)));
        }
        for (on, word) in [
            (set.even_odd_headers, "\\facingp"),
            (set.mirror_margins, "\\margmirror"),
            (set.auto_hyphenation, "\\hyphauto1"),
            (set.track_changes, "\\revisions"),
        ] {
            if on {
                o.push_str(word);
            }
        }
        for (endnote, written) in self.notes_written.into_iter().enumerate() {
            // Endnotes always say their numbers: without them RTF's are 1, 2, 3, not the model's i, ii.
            let (n, format, written, p) = match endnote {
                0 => (&set.footnote_pr, set.footnote_format, written || set.footnote_format != NumFormat::Decimal, "ftn"),
                _ => (&set.endnote_pr, set.endnote_format, true, "aftn"),
            };
            if written || *n != NoteProps::default() {
                o.push_str(&note_words(&NoteProps { num_fmt: n.num_fmt.or(Some(format)), ..*n }, p));
            }
        }
        // RTF 1.9.1 document properties: mixed notes require `\fet2` as well as `\ftnalt` in each
        // endnote.
        if self.notes_written == [true; 2] {
            o.push_str("\\fet2");
        }
        let landscape = if s.landscape { "\\landscape" } else { "" };
        o.push_str(&format!(
            "\\paperw{}\\paperh{}\\margl{}\\margr{}\\margt{}\\margb{}{landscape}\\viewkind4\n",
            twips(s.page_w),
            twips(s.page_h),
            twips(s.margin_left),
            twips(s.margin_right),
            twips(s.margin_top),
            twips(s.margin_bottom)
        ));
        o
    }
}

/// The options of the notes `n` after `p` (`ftn`, or `aftn` for endnotes; a section's with an `s`).
fn note_words(n: &NoteProps, p: &str) -> String {
    let mut o = String::new();
    let document = !p.starts_with('s');
    match n.pos {
        Some(NotePos::PageBottom) => o.push_str(&format!("\\{p}bj")),
        Some(NotePos::BeneathText) => o.push_str(&format!("\\{p}tj")),
        Some(NotePos::SectEnd) if document => o.push_str(if p == "ftn" { "\\endnotes" } else { "\\aendnotes" }),
        Some(NotePos::DocEnd) if document => o.push_str(if p == "ftn" { "\\enddoc" } else { "\\aenddoc" }),
        _ => {}
    }
    if let Some(f) = n.num_fmt {
        o.push_str(&format!("\\{p}{}", super::more::note_format(f)));
    }
    if let Some(start) = n.num_start.filter(|s| *s != 1 || !document) {
        o.push_str(&format!("\\{p}start{start}"));
    }
    match n.num_restart {
        Some(NoteRestart::EachSect) => o.push_str(&format!("\\{p}restart")),
        Some(NoteRestart::EachPage) => o.push_str(&format!("\\{p}rstpg")),
        Some(NoteRestart::Continuous) if !document => o.push_str(&format!("\\{p}rstcont")),
        _ => {}
    }
    o
}

/// The name Word's own RTF files give a style: its built-in headings start in lower case.
fn style_name(name: &str) -> String {
    match name.strip_prefix("Heading ") {
        Some(n) if n.len() == 1 => format!("heading {n}"),
        _ => name.to_string(),
    }
}

/// The application [`export`] names in the `\generator` group.
pub const GENERATOR: &str = "WordCraft";

/// Longest application name [`export_with_generator`] writes, characters.
const MAX_GENERATOR: usize = 255;

/// RTF text of a document, naming [`GENERATOR`] as the application that wrote it.
pub fn export(doc: &Document) -> String {
    export_with_generator(doc, GENERATOR)
}

/// [`export`], naming `generator` as the application that wrote it (`{\*\generator …;}`), for an
/// app that embeds the writer under its own name. Control characters are dropped and the name is
/// cut at [`MAX_GENERATOR`] characters; a blank name leaves the group out.
pub fn export_with_generator(doc: &Document, generator: &str) -> String {
    let mut s = Saver::new(doc);
    // Every section starts with its own `\sectd`; `\sect` breaks only where there are several.
    let sections: Vec<&SectionProps> = doc.sections().into_iter().map(|(_, s)| s).collect();
    let mut body = String::new();
    s.sections = sections.iter().skip(1).rev().copied().collect();
    if let Some(first) = sections.first() {
        s.section(first, &mut body);
    }
    s.blocks(&doc.body, 0, "\\par", &mut body);

    let styles = s.stylesheet();
    let lists = s.list_tables();
    let mut out = String::from("{\\rtf1\\ansi\\ansicpg1252\\deff0");
    out.push_str(&format!("\\deflang{}\\uc1\\widowctrl\n{{\\fonttbl", s.lang));
    for (i, f) in s.t.fonts.items.iter().enumerate() {
        let fam = if model::is_mono(f) { "\\fmodern" } else { "\\fswiss" };
        let set = if symbol_fonts::is_symbol_font(f) { 2 } else { 0 };
        out.push_str(&format!("{{\\f{i}{fam}\\fcharset{set} {};}}", esc_font(f)));
    }
    out.push_str("}\n{\\colortbl;");
    for c in &s.t.colors.items {
        out.push_str(&format!("\\red{}\\green{}\\blue{};", c.0, c.1, c.2));
    }
    out.push('}');
    let name: String = generator.chars().filter(|c| !c.is_control()).take(MAX_GENERATOR).collect();
    if !name.trim().is_empty() {
        out.push_str(&format!("\n{{\\*\\generator {};}}", esc_font(name.trim())));
    }
    out.push('\n');
    out.push_str(&styles);
    out.push_str(&lists);
    if let Some(authors) = &s.authors {
        out.push_str("{\\*\\revtbl {Unknown;}");
        for a in &authors.items {
            out.push_str(&format!("{{{};}}", esc(&a.replace(';', ","))));
        }
        out.push_str("}\n");
    }
    out.push_str("{\\info");
    let c = &doc.core;
    for (k, v) in [
        ("title", &c.title),
        ("author", &c.creator),
        ("subject", &c.subject),
        ("keywords", &c.keywords),
        ("doccomm", &c.description),
        ("category", &c.category),
        ("operator", &c.last_modified_by),
    ] {
        if !v.is_empty() {
            out.push_str(&format!("{{\\{k} {}}}", esc(v)));
        }
    }
    for (k, v) in [("creatim", &c.created), ("revtim", &c.modified)] {
        if let Some(d) = date_words(v) {
            out.push_str(&format!("{{\\{k}{d}}}"));
        }
    }
    let [info, rest] = super::more::write_properties(doc);
    out.push_str(&info);
    out.push_str("}\n");
    out.push_str(&rest);
    out.push_str(&s.document_words(&doc.last_section));
    if let Some(c) = doc.settings.page_color {
        out.push_str(&super::save_shape::background(c));
    }
    out.push_str(&body);
    out.push_str("}\n");
    out
}
