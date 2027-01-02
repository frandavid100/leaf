//! Leaf: what a file says beside its text: entries for an index or a table of contents, form
//! fields, the numbering of its notes and the properties of the document; and what of a file is
//! left out of the document read.

use std::fmt::Write;
use std::sync::Arc;

use craft_wordmodel::section::{NoteProps, NotePos, NoteRestart, NumFormat};
use craft_wordmodel::{CustomProp, Document};

use super::reader::Reader;
use super::state::Dest;
use super::{Inline, Rgb, esc};

/// How many of each thing of a file aren't in the document read from it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Unread {
    /// Pictures in a form that isn't read.
    pub pictures: usize,
    pub shapes: usize,
    /// Files in the text or linked to, whose picture stays.
    pub embedded: usize,
    pub equations: usize,
    /// Controls, whose picture stays.
    pub form_fields: usize,
    pub comments: usize,
    pub notes: usize,
}

/// Where the document keeps what an RTF file says of itself and no other format has.
const KEPT: &str = "leaf-rtf-kept";
/// Most characters of one text here, and most of these texts.
const MAX_TEXT: usize = 1 << 16;
const MAX_TEXTS: usize = 10_000;

/// A group read apart from the text.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Kind {
    /// An entry of an index (`\xe`) or of a table of contents (`\tc`).
    Index,
    Contents,
    Form,
    Variable,
    Properties,
}

/// The group being read, its words with their numbers, and its texts by the word they are of.
pub(super) struct Apart {
    depth: usize,
    kind: Kind,
    open: Vec<(usize, String, String)>,
    said: Vec<(String, String, i32)>,
}

impl Apart {
    fn text(&self, word: &str) -> Option<&str> {
        self.said.iter().find(|s| s.0 == word && !s.1.is_empty()).map(|s| s.1.as_str())
    }

    fn number(&self, word: &str) -> Option<i32> {
        self.said.iter().find(|s| s.0 == word).map(|s| s.2)
    }
}

/// What is read apart, once read.
#[derive(Default)]
pub(super) struct More {
    apart: Option<Apart>,
    /// The definitions of form fields, by the place of their instruction in [`Reader::fields`].
    pub(super) forms: std::collections::HashMap<usize, String>,
    properties: Vec<CustomProp>,
    /// The category and who saved it last, and the groups of `\info` the document has no place for.
    pub(super) category: String,
    pub(super) operator: String,
    kept: String,
    /// The footnotes' and the endnotes' options.
    pub(super) notes: [NoteProps; 2],
    pub(super) left: Unread,
}

/// The colour that `percent` hundredths of `ink` over `paper` give.
pub(super) fn shade(paper: Option<Rgb>, (percent, ink): (i32, Option<Rgb>)) -> Option<Rgb> {
    if percent <= 0 {
        return paper;
    }
    let cover = percent.min(10_000) as f32 / 10_000.0;
    let (ink, paper) = (ink.unwrap_or(Rgb(0, 0, 0)), paper.unwrap_or(Rgb(255, 255, 255)));
    let mix = |i: u8, p: u8| (f32::from(p) + (cover * (f32::from(i) - f32::from(p))).round()) as u8;
    Some(Rgb(mix(ink.0, paper.0), mix(ink.1, paper.1), mix(ink.2, paper.2)))
}

/// Sets the option of notes that `w` names, without the `ftn` or `aftn` it starts with.
pub(super) fn note_option(n: &mut NoteProps, w: &str, v: i32) -> bool {
    match w {
        "bj" => n.pos = Some(NotePos::PageBottom),
        "tj" => n.pos = Some(NotePos::BeneathText),
        "start" => n.num_start = Some(v.clamp(1, 16_383) as u32),
        "rstpg" => n.num_restart = Some(NoteRestart::EachPage),
        "restart" => n.num_restart = Some(NoteRestart::EachSect),
        "rstcont" => n.num_restart = Some(NoteRestart::Continuous),
        "nar" => n.num_fmt = Some(NumFormat::Decimal),
        "nalc" => n.num_fmt = Some(NumFormat::LowerLetter),
        "nauc" => n.num_fmt = Some(NumFormat::UpperLetter),
        "nrlc" => n.num_fmt = Some(NumFormat::LowerRoman),
        "nruc" => n.num_fmt = Some(NumFormat::UpperRoman),
        "nchi" => n.num_fmt = Some(NumFormat::Chicago),
        _ => return false,
    }
    true
}

/// The word for the number format of notes, after `\ftn` or `\aftn`.
pub(super) fn note_format(f: NumFormat) -> &'static str {
    match f {
        NumFormat::LowerLetter => "nalc",
        NumFormat::UpperLetter => "nauc",
        NumFormat::LowerRoman => "nrlc",
        NumFormat::UpperRoman => "nruc",
        NumFormat::Chicago => "nchi",
        _ => "nar",
    }
}

/// A text in the quotes of a field's instruction.
fn quoted(text: &str) -> String {
    format!("\"{}\"", text.trim().replace('\\', "\\\\").replace('"', "\\\""))
}

impl Reader {
    /// A word that starts a group read apart, or one in it: true when nobody else has to read it.
    pub(super) fn apart_word(&mut self, w: &str, p: Option<i32>, first_in_group: bool) -> bool {
        if !self.marks_on {
            return false;
        }
        let depth = self.depth();
        if self.st.dest == Dest::Apart {
            let Some(a) = self.more.apart.as_mut() else { return false };
            if super::word::metadata_text_word(w) {
                return false;
            }
            let own = match a.kind {
                Kind::Index => matches!(w, "txe" | "rxe"),
                Kind::Form => matches!(w, "ffname" | "ffdeftext" | "ffformat" | "ffhelptext" | "ffstattext" | "ffentrymcr" | "ffexitmcr" | "ffl"),
                Kind::Properties => matches!(w, "propname" | "staticval" | "linkval"),
                Kind::Contents | Kind::Variable => false,
            };
            if own && first_in_group {
                a.open.push((depth, w.to_string(), String::new()));
            } else if a.said.len() < MAX_TEXTS {
                a.said.push((w.to_string(), String::new(), p.unwrap_or(1)));
            }
            return true;
        }
        let kind = match (w, self.st.dest) {
            ("xe", Dest::Body) => Kind::Index,
            ("tc" | "tcn", Dest::Body) => Kind::Contents,
            ("formfield", Dest::FldInst) => Kind::Form,
            ("docvar", Dest::Body) => Kind::Variable,
            ("userprops", Dest::Body | Dest::InfoRoot) => Kind::Properties,
            _ => return false,
        };
        if !first_in_group || self.more.apart.is_some() || self.overflow > 0 {
            return false;
        }
        let said = if w == "tcn" { vec![(w.to_string(), String::new(), 1)] } else { Vec::new() };
        self.more.apart = Some(Apart { depth, kind, open: vec![(depth, String::new(), String::new())], said });
        self.st.dest = Dest::Apart;
        true
    }

    pub(super) fn apart_text(&mut self, s: &str) {
        if let Some((_, _, text)) = self.more.apart.as_mut().and_then(|a| a.open.last_mut())
            && text.len() + s.len() <= MAX_TEXT
        {
            text.push_str(s);
        }
    }

    /// A group read apart, or one in it, closes.
    pub(super) fn close_apart(&mut self) {
        let depth = self.depth();
        let Some(a) = self.more.apart.as_mut() else { return };
        if a.open.last().is_some_and(|o| o.0 == depth)
            && let Some((_, word, text)) = a.open.pop()
            && a.said.len() < MAX_TEXTS
        {
            a.said.push((word, text.trim_start_matches(' ').to_string(), 1));
        } else if a.kind == Kind::Variable && depth == a.depth + 1 {
            self.apart_text("\u{1}");
        }
        if let Some(a) = self.more.apart.take_if(|a| a.depth == depth) {
            self.finish_apart(&a);
        }
    }

    fn finish_apart(&mut self, a: &Apart) {
        match a.kind {
            Kind::Index | Kind::Contents => {
                let Some(text) = a.text("").filter(|t| !t.trim().is_empty()) else { return };
                let mut instr = format!("{} {}", if a.kind == Kind::Index { "XE" } else { "TC" }, quoted(text));
                let letter = |word: &str| a.number(word).and_then(|n| u8::try_from(n).ok()).filter(u8::is_ascii_alphabetic).map(char::from);
                let mut add = |x: String| instr.push_str(&x);
                if a.kind == Kind::Index {
                    for (word, switch) in [("txe", "\\t"), ("rxe", "\\r")] {
                        if let Some(t) = a.text(word) {
                            add(format!(" {switch} {}", quoted(t)));
                        }
                    }
                    if let Some(c) = letter("xef") {
                        add(format!(" \\f \"{c}\""));
                    }
                    for (word, switch) in [("bxe", " \\b"), ("ixe", " \\i")] {
                        if a.number(word).is_some_and(|n| n != 0) {
                            add(switch.to_string());
                        }
                    }
                } else {
                    if let Some(c) = letter("tcf").filter(|c| *c != 'C') {
                        add(format!(" \\f {c}"));
                    }
                    add(format!(" \\l \"{}\"", a.number("tcl").unwrap_or(1).clamp(1, 9)));
                    if a.number("tcn").is_some() {
                        add(" \\n".to_string());
                    }
                }
                let fmt = self.text_fmt();
                self.para.inlines.push(Inline::Field { instr, result: String::new(), fmt, locked: false });
                self.para_has = true;
            }
            Kind::Form => {
                if let (Some(field), Some(form)) = (self.st.field, form(a)) {
                    self.more.forms.insert(field, form);
                }
            }
            Kind::Variable => {
                let mut of = a.text("").unwrap_or_default().split('\u{1}');
                if let (Some(name), Some(value)) = (of.next(), of.next()) {
                    self.keep(format!("{{\\*\\docvar {{{}}}{{{}}}}}", esc(name), esc(value)));
                }
            }
            Kind::Properties => {
                let mut kind = 30;
                for (word, text, n) in &a.said {
                    match word.as_str() {
                        "propname" => {
                            kind = 30;
                            self.more.properties.push(CustomProp { name: text.trim().to_string(), ..Default::default() });
                        }
                        "proptype" => kind = *n,
                        "staticval" | "linkval" => {
                            let Some(p) = self.more.properties.last_mut() else { continue };
                            if word == "linkval" {
                                p.link_target = Some(text.clone());
                                continue;
                            }
                            p.kind = property_kind(kind, text).to_string();
                            p.value = match p.kind.as_str() {
                                "bool" => (text.trim() != "0").to_string(),
                                _ => text.clone(),
                            };
                        }
                        _ => {}
                    }
                }
                self.more.properties.retain(|p| !p.name.is_empty() && !p.kind.is_empty());
            }
        }
    }

    fn keep(&mut self, group: String) {
        if self.more.kept.len() + group.len() < MAX_TEXT * 16 {
            self.more.kept.push_str(&group);
            self.more.kept.push('\n');
        }
    }

    /// A property of `\info` beyond the usual ones: its number in [`Dest::Info`] and its text.
    pub(super) fn more_info(&mut self, k: u8, text: String) {
        match k {
            6 => self.more.category = text,
            7 => self.more.operator = text,
            8..=10 if !text.is_empty() => {
                let word = ["company", "manager", "hlinkbase"][usize::from(k - 8)];
                self.keep(format!("{{\\{} {}}}", if k == 10 { "*\\hlinkbase" } else { word }, esc(&text)));
            }
            _ => {}
        }
    }

    /// What was read apart, to the document.
    pub(super) fn more_to(&mut self, doc: &mut Document) {
        let m = &mut self.more;
        doc.custom_props.append(&mut m.properties);
        doc.core.category = std::mem::take(&mut m.category);
        doc.core.last_modified_by = std::mem::take(&mut m.operator);
        if !m.kept.is_empty() {
            doc.passthrough.insert(KEPT.into(), Arc::new(std::mem::take(&mut m.kept).into_bytes()));
        }
        let s = &mut doc.settings;
        [s.footnote_pr, s.endnote_pr] = m.notes;
        if let Some(f) = s.footnote_pr.num_fmt.take() {
            s.footnote_format = f;
        }
        // RTF's endnotes are 1, 2, 3 when the file doesn't say.
        s.endnote_format = s.endnote_pr.num_fmt.take().unwrap_or(NumFormat::Decimal);
    }
}

fn property_kind(n: i32, text: &str) -> &'static str {
    match n {
        3 if text.trim().parse::<i32>().is_ok() => "i4",
        5 if text.trim().parse::<f64>().is_ok() => "r8",
        11 => "bool",
        _ => "lpwstr",
    }
}

/// The groups of the file's own that `doc` keeps for RTF (those of `\info`, and the others), and
/// its properties.
pub(super) fn write_properties(doc: &Document) -> [String; 2] {
    let (mut info, mut rest) = (String::new(), String::new());
    let kept = doc.passthrough.get(KEPT).and_then(|k| std::str::from_utf8(k).ok()).unwrap_or_default();
    for group in kept.lines() {
        if group.starts_with("{\\*\\docvar") { &mut rest } else { &mut info }.push_str(group);
    }
    let mut props = String::new();
    for p in doc.custom_props.iter().filter(|p| !p.odf_user_field) {
        let (n, value) = match p.kind.as_str() {
            "i4" | "int" => (3, p.value.clone()),
            "r8" => (5, p.value.clone()),
            "bool" => (11, if matches!(p.value.trim(), "true" | "1") { "1" } else { "0" }.to_string()),
            "raw" => continue,
            _ => (30, p.value.clone()),
        };
        let _ = write!(props, "{{\\propname {}}}\\proptype{n}{{\\staticval {}}}", esc(&p.name), esc(&value));
        if let Some(link) = &p.link_target {
            let _ = write!(props, "{{\\linkval {}}}", esc(link));
        }
    }
    if !props.is_empty() {
        let _ = write!(rest, "{{\\*\\userprops {props}}}");
    }
    if !rest.is_empty() {
        rest.push('\n');
    }
    [info, rest]
}

// ----- Form fields

/// The texts of a form field: RTF's word and the element of a `w:ffData`.
const FORM_TEXTS: [(&str, &str); 2] = [("ffentrymcr", "w:entryMacro"), ("ffexitmcr", "w:exitMacro")];
const TEXT_KINDS: [&str; 6] = ["", "number", "date", "currentDate", "currentTime", "calculated"];

/// The `w:ffData` of the `\formfield` read.
fn form(a: &Apart) -> Option<String> {
    let mut x = String::from("<w:ffData>");
    let mut val = |tag: &str, text: &str| {
        let _ = write!(x, "<{tag} w:val=\"{}\"/>", escape(text));
    };
    let on = |word: &str| a.number(word).is_some_and(|n| n != 0);
    val("w:name", a.text("ffname").unwrap_or_default());
    val("w:enabled", if on("ffprot") { "0" } else { "1" });
    val("w:calcOnExit", if on("ffrecalc") { "1" } else { "0" });
    for (word, tag) in FORM_TEXTS {
        if let Some(t) = a.text(word) {
            val(tag, t);
        }
    }
    for (word, own, tag) in [("ffhelptext", "ffownhelp", "w:helpText"), ("ffstattext", "ffownstat", "w:statusText")] {
        if let Some(t) = a.text(word) {
            let kind = if on(own) { "text" } else { "autoText" };
            let _ = write!(x, "<{tag} w:type=\"{kind}\" w:val=\"{}\"/>", escape(t));
        }
    }
    // 25 says nothing.
    let state = a.number("ffres").filter(|n| *n != 25);
    let default = a.number("ffdefres").unwrap_or(0);
    let mut val = |tag: &str, text: &str| {
        let _ = write!(x, "<{tag} w:val=\"{}\"/>", escape(text));
    };
    let end = match a.number("fftype").unwrap_or(0) {
        0 => {
            val("w:textInput", "");
            if let Some(t) = a.number("fftypetxt").and_then(|n| TEXT_KINDS.get(usize::try_from(n).ok()?)).filter(|t| !t.is_empty()) {
                val("w:type", t);
            }
            if let Some(t) = a.text("ffdeftext") {
                val("w:default", t);
            }
            if let Some(n) = a.number("ffmaxlen").filter(|n| *n > 0) {
                val("w:maxLength", &n.to_string());
            }
            if let Some(t) = a.text("ffformat") {
                val("w:format", t);
            }
            "w:textInput"
        }
        1 => {
            val("w:checkBox", "");
            match a.number("ffhps").filter(|_| on("ffsize")) {
                Some(n) => val("w:size", &n.clamp(2, 3168).to_string()),
                None => val("w:sizeAuto", "1"),
            }
            val("w:default", if default == 1 { "1" } else { "0" });
            if let Some(n) = state {
                val("w:checked", if n == 1 { "1" } else { "0" });
            }
            "w:checkBox"
        }
        2 => {
            val("w:ddList", "");
            if let Some(n) = state {
                val("w:result", &n.to_string());
            }
            val("w:default", &default.to_string());
            for (_, text, _) in a.said.iter().filter(|s| s.0 == "ffl").take(25) {
                val("w:listEntry", text);
            }
            "w:ddList"
        }
        _ => return None,
    };
    // The element that holds the rest opens as the others do, empty.
    let mut x = x.replacen(&format!("<{end} w:val=\"\"/>"), &format!("<{end}>"), 1);
    let _ = write!(x, "</{end}></w:ffData>");
    Some(x)
}

/// The `\formfield` of the `w:ffData` `xml`.
pub(super) fn write_form(xml: &str) -> Option<String> {
    let tags = |tag: &'static str| {
        xml.split('<').skip(1).filter_map(move |t| t.strip_prefix(tag).filter(|rest| rest.starts_with([' ', '/', '>'])))
    };
    let attribute = |t: &str, name: &str| {
        let from = t.find(&format!(" {name}=\""))? + name.len() + 3;
        t.get(from..)?.split('"').next().map(unescape)
    };
    let val = |tag: &'static str| tags(tag).next().map(|t| attribute(t, "w:val").unwrap_or_else(|| "1".into()));
    let on = |v: &str| !matches!(v, "0" | "false" | "off");
    let has = |tag| tags(tag).next().is_some();
    let kind = match () {
        () if has("w:checkBox") => 1,
        () if has("w:ddList") => 2,
        () if has("w:textInput") => 0,
        () => return None,
    };
    let mut o = format!("{{\\*\\formfield{{\\fftype{kind}");
    let mut texts = String::new();
    let mut text = |word: &str, t: &str| {
        if !t.is_empty() {
            let _ = write!(texts, "{{\\*\\{word} {}}}", esc(t));
        }
    };
    text("ffname", &val("w:name").unwrap_or_default());
    if let Some(n) = val(if kind == 1 { "w:checked" } else { "w:result" }).filter(|_| kind > 0) {
        let _ = write!(o, "\\ffres{}", if kind == 1 { u32::from(on(&n)) } else { n.parse().unwrap_or(0) });
    } else if kind > 0 {
        o.push_str("\\ffres25");
    }
    if val("w:enabled").is_some_and(|v| !on(&v)) {
        o.push_str("\\ffprot1");
    }
    if val("w:calcOnExit").is_some_and(|v| on(&v)) {
        o.push_str("\\ffrecalc1");
    }
    for (word, tag) in FORM_TEXTS {
        text(word, &val(tag).unwrap_or_default());
    }
    for (word, own, tag) in [("ffhelptext", "ffownhelp", "w:helpText"), ("ffstattext", "ffownstat", "w:statusText")] {
        let Some(t) = tags(tag).next() else { continue };
        if attribute(t, "w:type").is_none_or(|k| k == "text") {
            let _ = write!(o, "\\{own}1");
        }
        text(word, &attribute(t, "w:val").unwrap_or_default());
    }
    match kind {
        0 => {
            let n = val("w:type").and_then(|t| TEXT_KINDS.iter().position(|k| *k == t)).unwrap_or(0);
            let _ = write!(o, "\\fftypetxt{n}");
            if let Some(n) = val("w:maxLength").and_then(|n| n.parse::<u16>().ok()) {
                let _ = write!(o, "\\ffmaxlen{n}");
            }
            text("ffdeftext", &val("w:default").unwrap_or_default());
            text("ffformat", &val("w:format").unwrap_or_default());
        }
        1 => {
            if let Some(n) = val("w:size").and_then(|n| n.parse::<u16>().ok()) {
                let _ = write!(o, "\\ffsize1\\ffhps{n}");
            }
            let _ = write!(o, "\\ffdefres{}", u32::from(val("w:default").is_some_and(|v| on(&v))));
        }
        _ => {
            let _ = write!(o, "\\ffhaslistbox1\\ffdefres{}", val("w:default").and_then(|n| n.parse::<u16>().ok()).unwrap_or(0));
            for t in tags("w:listEntry") {
                let _ = write!(texts, "{{\\*\\ffl {}}}", esc(&attribute(t, "w:val").unwrap_or_default()));
            }
        }
    }
    Some(format!("{o}{texts}}}}}"))
}

/// `text` for an XML attribute, without the control characters XML can't hold.
fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\t' | '\n' | '\r' => {
                let _ = write!(out, "&#{};", u32::from(c));
            }
            '\u{0}'..='\u{1F}' | '\u{FFFE}' | '\u{FFFF}' => {}
            c => out.push(c),
        }
    }
    out
}

fn unescape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some((before, after)) = rest.split_once('&') {
        out.push_str(before);
        let Some((name, after)) = after.split_once(';').filter(|(n, _)| n.len() < 10) else {
            out.push('&');
            rest = after;
            continue;
        };
        let number = |n: &str| match n.strip_prefix(['x', 'X']) {
            Some(hex) => u32::from_str_radix(hex, 16).ok(),
            None => n.parse().ok(),
        };
        match name {
            "amp" => out.push('&'),
            "lt" => out.push('<'),
            "gt" => out.push('>'),
            "quot" => out.push('"'),
            "apos" => out.push('\''),
            _ => out.extend(name.strip_prefix('#').and_then(number).and_then(char::from_u32)),
        }
        rest = after;
    }
    out.push_str(rest);
    out
}
