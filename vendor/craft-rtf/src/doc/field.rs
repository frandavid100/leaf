//! Page fields kept as fields (#6222). The reader writes a field's result (`\fldrslt`) into the
//! paragraph like any text, which for a page number is the number Word last stored. When the
//! group of a field the layout works out from where it lands closes (`PAGE`, `NUMPAGES`,
//! `SECTIONPAGES`, `SECTION`, `PAGEREF`), a result that is plain text in one formatting, in the
//! paragraph the field started in, is replaced by an [`Inline::Field`] holding the instruction
//! (`\fldinst`) and that result, as for a DOCX field. Any other field, a result over several
//! paragraphs or formats, or one holding pictures or other objects stays what the reader made of
//! it: a field's result is drawn as one piece that does not wrap, so a long `MERGEFIELD` result
//! in a narrow table cell would overflow it. Those stand between an [`Inline::FieldStart`] and an
//! [`Inline::FieldEnd`]. Only `import` keeps fields: `parse`, the flow reader, reads their results
//! as text.

use super::reader::Reader;
use super::state::Dest;
use super::{Document, InlineObject};
use super::{Fmt, Inline};

/// The open fields read so far; deeper nesting keeps its results as text.
const MAX_OPEN: usize = 32;

/// Goes after the instruction of a form field, before the place of its definition.
const FORM_LABEL: &str = "\u{F8F2}f";

/// A field being read in the body text.
pub(super) struct OpenField {
    /// The depth of the `{\field` group.
    depth: usize,
    /// Its instruction, in [`Reader::fields`].
    index: usize,
    /// The paragraph it started in ([`Reader::para_seq`]).
    para: u64,
    /// The paragraph's inlines when it started, and the length of the last one when that was
    /// text: a result in the same formatting runs on in that text.
    start: usize,
    tail_from: Option<usize>,
    /// Its result group was met in the text (not inside another field's instruction).
    result: bool,
    locked: bool,
    /// Its start is in the text already, before its result.
    started: bool,
    /// What its result holds stays as it is: it isn't a field the page works out.
    plain: bool,
    /// Hidden text of its result was left out: the result is not what showed.
    hidden: bool,
    /// Opened in hidden text: a `\plain` inside the group cannot reveal it at the close.
    opened_hidden: bool,
}

impl Reader {
    /// `\field`, after its instruction slot is made: note where its result starts.
    pub(super) fn open_field(&mut self) {
        // A field inside hidden text opens anyway: the hidden text of its result drops with
        // it (the field's own close then refuses to make it, #7116).
        if !self.marks_on || self.st.dest != Dest::Body || self.open_fields.len() >= MAX_OPEN {
            return;
        }
        let Some(index) = self.st.field else { return };
        let tail_from = match self.para.inlines.last() {
            Some(Inline::Text(t, _)) => Some(t.len()),
            _ => None,
        };
        let (depth, para, start) = (self.depth(), self.para_seq, self.para.inlines.len());
        self.open_fields.push(OpenField {
            depth,
            index,
            para,
            start,
            tail_from,
            result: false,
            started: false,
            plain: false,
            locked: false,
            hidden: false,
            opened_hidden: self.st.hidden,
        });
    }

    /// `\fldrslt` and `\fldlock`, read in a field's group.
    pub(super) fn field_word(&mut self, w: &str) {
        let (depth, field, body) = (self.depth(), self.st.field, self.st.dest == Dest::Body);
        let outer = self.open_fields.iter().rev().skip(1).all(|f| f.plain);
        let Some(f) = self.open_fields.last_mut() else { return };
        match w {
            "fldrslt" if body && field == Some(f.index) && depth == f.depth + 1 && !f.result => {
                f.result = true;
                let instr = self.fields.get(f.index).map_or("", |s| s.trim());
                f.plain = outer && !page_dependent(instr);
                f.started = f.plain && !f.opened_hidden && !self.st.hidden && keeps_its_result(instr);
                if f.started {
                    self.para.inlines.push(Inline::FieldStart(match self.more.forms.contains_key(&f.index) {
                        true => format!("{instr} {FORM_LABEL}{}", f.index),
                        false => instr.to_string(),
                    }));
                    self.para_has = true;
                }
            }
            "fldlock" if depth == f.depth => f.locked = true,
            _ => {}
        }
    }

    /// `\chpgn`, the current page number: a `PAGE` field.
    pub(super) fn page_number_symbol(&mut self) {
        if self.st.dest == Dest::Body && self.st.hidden {
            self.hidden_text_dropped();
            return;
        }
        if self.marks_on && self.st.dest == Dest::Body {
            // Tracked like text, so Accept and Reject apply to it.
            let fmt = self.text_fmt();
            self.para.inlines.push(Inline::Field { instr: "PAGE".into(), result: String::new(), fmt, locked: false });
            self.para_has = true;
        }
    }

    /// Whether hidden text here is kept: not in a field the page works out, which would show it.
    pub(super) fn keeps_hidden(&self) -> bool {
        self.st.field.is_none() || (self.marks_on && self.open_fields.iter().all(|f| f.plain && !f.opened_hidden))
    }

    /// Hidden text left out of the body: an open field's result is then not what showed, and the
    /// field is left as read rather than made a field that would show.
    pub(super) fn hidden_text_dropped(&mut self) {
        // An omitted nested result is also omitted from each enclosing result.
        for f in &mut self.open_fields {
            if f.result {
                f.hidden = true;
            }
        }
    }

    /// A group closes: if it is an open field's, make the field.
    pub(super) fn close_field_group(&mut self) {
        if self.open_fields.last().is_none_or(|f| f.depth != self.depth()) {
            return;
        }
        let Some(f) = self.open_fields.pop() else { return };
        if f.started {
            let fmt = self.text_fmt();
            match self.para.inlines.pop_if(|i| matches!(i, Inline::FieldStart(instr) if entry(instr))) {
                Some(Inline::FieldStart(instr)) => {
                    self.para.inlines.push(Inline::Field { instr, result: String::new(), fmt, locked: f.locked });
                }
                _ => self.para.inlines.push(Inline::FieldEnd),
            }
            return;
        }
        if !f.result || f.para != self.para_seq || self.para.inlines.len() == f.start {
            self.symbol(&f);
        }
        // An entry of an index or of a table of contents shows nothing, hidden or not.
        if !f.result && f.para == self.para_seq {
            let instr = self.fields.get(f.index).map_or("", |s| s.trim());
            if keeps_its_result(instr) && !page_dependent(instr) && (!(self.st.hidden || f.opened_hidden) || entry(instr)) {
                let field = Inline::Field { instr: instr.to_string(), result: String::new(), fmt: self.text_fmt(), locked: f.locked };
                self.para.inlines.push(field);
                self.para_has = true;
            }
            return;
        }
        // Hidden at the close — or at the open, which a `\plain` inside the group cannot
        // undo: the whole field sits in hidden text, and stays out with it.
        if !f.result || f.hidden || f.para != self.para_seq || self.st.hidden || f.opened_hidden {
            return;
        }
        let instr = self.fields.get(f.index).map_or("", |s| s.trim());
        if !page_dependent(instr) {
            return;
        }
        let instr = instr.to_string();
        // An empty result has no run to carry the group's revision marks.
        let group = self.text_fmt();
        let Some((result, fmt)) = result_text(&self.para.inlines, &f, &group) else {
            self.enclose(&f, instr);
            return;
        };
        let field = Inline::Field { instr, result, fmt, locked: f.locked };
        let inlines = &mut self.para.inlines;
        inlines.truncate(f.start);
        if let (Some(n), Some(Inline::Text(t, _))) = (f.tail_from, inlines.last_mut()) {
            t.truncate(n);
        }
        inlines.push(field);
        self.para_has = true;
    }
}

impl Reader {
    /// A page field whose result is more than text in one formatting: its start goes before it.
    fn enclose(&mut self, f: &OpenField, instr: String) {
        let inlines = &mut self.para.inlines;
        if inlines.len() < f.start {
            return;
        }
        let mut at = f.start;
        if let (Some(n), Some(Inline::Text(t, fmt))) = (f.tail_from, f.start.checked_sub(1).and_then(|i| inlines.get_mut(i)))
            && let Some(tail) = t.get(n..).filter(|tail| !tail.is_empty()).map(str::to_string)
        {
            let tail = Inline::Text(tail, fmt.clone());
            t.truncate(n);
            inlines.insert(at, tail);
            if n == 0 {
                inlines.remove(at - 1);
                at -= 1;
            }
        }
        inlines.insert(at, Inline::FieldStart(instr));
        inlines.push(Inline::FieldEnd);
    }

    /// `SYMBOL 183 \f "Symbol"`, whose result Word works out and often leaves empty: the
    /// character it shows.
    fn symbol(&mut self, f: &OpenField) {
        let instr = self.fields.get(f.index).cloned().unwrap_or_default();
        let mut words = instr.split_whitespace();
        if f.opened_hidden || self.st.hidden || !words.next().is_some_and(|w| w.eq_ignore_ascii_case("SYMBOL")) {
            return;
        }
        let code = words.next().and_then(|n| match n.strip_prefix("0x").or_else(|| n.strip_prefix("0X")) {
            Some(hex) => u32::from_str_radix(hex, 16).ok(),
            None => n.parse().ok(),
        });
        let Some(code) = code.filter(|c| *c >= 32) else { return };
        let mut fmt = self.text_fmt();
        let (mut wide, mut font) = (false, None);
        while let Some(w) = words.next() {
            match w.to_ascii_lowercase().as_str() {
                "\\u" => wide = true,
                "\\s" => fmt.size = words.next().and_then(|n| n.trim_matches('"').parse::<f32>().ok()).filter(|n| (1.0..=1638.0).contains(n)).or(fmt.size),
                "\\f" => {
                    let rest: Vec<&str> = words.by_ref().collect();
                    let rest = rest.join(" ");
                    let name = rest.strip_prefix('"').map_or_else(|| rest.split(' ').next(), |r| r.split('"').next()).unwrap_or_default().to_string();
                    let after = rest.split_once('"').and_then(|(_, r)| r.split_once('"')).map(|(_, r)| r.to_ascii_lowercase()).unwrap_or_default();
                    wide |= after.contains("\\u");
                    font = super::model::kept_font(&name).filter(|n| !n.is_empty());
                    break;
                }
                _ => {}
            }
        }
        let c = match font.as_deref() {
            _ if wide => char::from_u32(code),
            Some(n) if craft_wordmodel::symbol_fonts::is_symbol_font(n) => char::from_u32(0xF000 | (code & 0xFF)),
            _ => u8::try_from(code).ok().map(|b| crate::codepage::code_page_byte(1252, b)),
        };
        if font.is_some() {
            fmt.font = font;
        }
        if let Some(c) = c.filter(|c| !matches!(*c, super::state::MARK_OPEN | super::state::MARK_CLOSE)) {
            self.para.push_text(c.encode_utf8(&mut [0; 4]), &fmt);
            self.para_has = true;
        }
    }

    /// The file ended in fields: those with their start in the text need their end.
    pub(super) fn end_fields(&mut self) {
        while let Some(f) = self.open_fields.pop() {
            if f.started {
                self.para.inlines.push(Inline::FieldEnd);
            }
        }
    }
}

fn entry(instr: &str) -> bool {
    let name = instr.split_whitespace().next().unwrap_or("");
    ["XE", "TC", "TA", "RD"].iter().any(|n| name.eq_ignore_ascii_case(n))
}

/// Whether a field stays one, around its result: not a link, which its text keeps, nor one that
/// shows a drawing or a file, which says by itself what it is.
fn keeps_its_result(instr: &str) -> bool {
    let name = instr.split_whitespace().next().unwrap_or("").to_ascii_uppercase();
    !matches!(name.as_str(), "" | "HYPERLINK" | "SHAPE" | "EMBED" | "CONTROL" | "SYMBOL")
}

/// A field whose result the layout works out from the page it lands on. `STYLEREF` is not one
/// here: the layout looks its style up by name, and a running head whose style the RTF names
/// differently would show an error instead of Word's text.
fn page_dependent(instr: &str) -> bool {
    let name = instr.split_whitespace().next().unwrap_or("");
    ["PAGE", "NUMPAGES", "SECTIONPAGES", "SECTION", "PAGEREF"].iter().any(|n| name.eq_ignore_ascii_case(n))
}

/// The text the field's result added to the paragraph and its formatting, when that is plain
/// text in one formatting with no tracked change; `None` otherwise. An empty result takes the
/// field group's formatting.
fn result_text(inlines: &[Inline], f: &OpenField, group: &Fmt) -> Option<(String, Fmt)> {
    if inlines.len() < f.start {
        return None;
    }
    let mut runs: Vec<(&str, &Fmt)> = Vec::new();
    if let Some(n) = f.tail_from {
        let Some(Inline::Text(t, fmt)) = f.start.checked_sub(1).and_then(|i| inlines.get(i)) else { return None };
        let tail = t.get(n..)?;
        if !tail.is_empty() {
            runs.push((tail, fmt));
        }
    }
    for i in inlines.get(f.start..)? {
        match i {
            Inline::Text(t, fmt) => runs.push((t, fmt)),
            _ => return None,
        }
    }
    match runs.as_slice() {
        [] => Some((String::new(), group.clone())),
        [(t, fmt)] if fmt.ins.is_none() && fmt.del.is_none() && fmt.fmt_change.is_none() => Some(((*t).to_string(), (*fmt).clone())),
        _ => None,
    }
}

/// Gives the form fields of `doc` their definitions, in place of their labels.
pub(super) fn place_forms(doc: &mut Document, forms: &std::collections::HashMap<usize, String>) {
    if forms.is_empty() {
        return;
    }
    let mut each = |p: &mut craft_wordmodel::Paragraph| {
        for o in &mut p.objects {
            if let InlineObject::FieldStart { instr, form, .. } = o
                && let Some((name, n)) = instr.split_once(FORM_LABEL)
            {
                *form = n.parse().ok().and_then(|n: usize| forms.get(&n)).cloned().unwrap_or_default();
                *instr = name.trim_end().to_string();
            }
        }
    };
    let parts = doc.parts.values_mut().flat_map(|p| p.blocks.iter_mut());
    for b in doc.body.iter_mut().chain(parts) {
        craft_wordmodel::walk::each_para_mut(std::sync::Arc::make_mut(b), 0, &mut each);
    }
}
