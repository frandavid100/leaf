//! The fields of older Word forms (`FORMTEXT`, `FORMCHECKBOX`, `FORMDROPDOWN`): their definition
//! and state, an `FFData` in the Data stream ([MS-DOC] §2.9.78), as the `w:ffData` the model keeps.

use std::fmt::Write;

/// Bytes of the `NilPICFAndBinData` header before its data.
const HEADER: usize = 0x44;
/// Most entries of a drop-down, and the longest text in a definition (Word's own limits).
const MAX_ENTRIES: usize = 25;
const MAX_TEXT: usize = 255;
/// An `iRes` that says nothing: the default counts.
const UNDEFINED: u16 = 25;

/// A definition read piece by piece from its start.
struct Cursor<'a> {
    left: &'a [u8],
    /// Texts of one byte per character, counted in a byte: Word 97's.
    narrow: bool,
}

impl Cursor<'_> {
    fn u16(&mut self) -> Option<u16> {
        let (head, rest) = self.left.split_first_chunk::<2>()?;
        self.left = rest;
        Some(u16::from_le_bytes(*head))
    }

    /// A counted text, cut at [`MAX_TEXT`].
    fn xst(&mut self) -> Option<String> {
        if self.narrow {
            let (len, rest) = self.left.split_first()?;
            let (text, rest) = rest.split_at_checked(usize::from(*len))?;
            self.left = rest;
            return Some(text.iter().map(|b| craft_codepage::cp1252(*b)).collect());
        }
        let units = usize::from(self.u16()?);
        let (text, rest) = self.left.split_at_checked(units * 2)?;
        self.left = rest;
        let units = text.as_chunks::<2>().0.iter().take(MAX_TEXT).map(|b| u16::from_le_bytes(*b));
        Some(char::decode_utf16(units).filter_map(Result::ok).collect())
    }

    /// The same with the zero that ends an `Xstz`.
    fn xstz(&mut self) -> Option<String> {
        let text = self.xst()?;
        if self.narrow {
            let (end, rest) = self.left.split_first()?;
            self.left = rest;
            return (*end == 0).then_some(text);
        }
        self.u16()?;
        Some(text)
    }
}

/// The `w:ffData` of the form field whose data is at `fc` of the Data stream, or `None` when there
/// is none there.
pub(crate) fn ff_data(data: &[u8], fc: u32) -> Option<String> {
    let at = data.get(usize::try_from(fc).ok()?..)?;
    let size = usize::try_from(u32::from_le_bytes(*at.first_chunk()?)).ok()?;
    if at.get(4..6)? != (HEADER as u16).to_le_bytes() {
        return None;
    }
    let body = at.get(HEADER..size.min(at.len()))?;
    // Word 97 writes no version, its texts in bytes, and the default and the text of every field
    // (as real files have them).
    let (version, unicode) = body.split_first_chunk::<4>()?;
    let narrow = *version != [0xFF; 4];
    let mut c = Cursor { left: if narrow { body } else { unicode }, narrow };
    let bits = c.u16()?;
    let (kind, state) = (bits & 3, bits >> 2 & 0x1F);
    let flag = |bit: u16| bits >> bit & 1 != 0;
    let max_len = c.u16()?;
    let half_points = c.u16()?;
    // Word 97's drop-downs haven't been seen.
    if narrow && kind > 1 {
        return None;
    }
    let old_default = if narrow { c.u16()? } else { 0 };
    let name = c.xstz()?;
    let text = if kind == 0 || narrow { c.xstz()? } else { String::new() };
    let default = match kind {
        0 => 0,
        _ if narrow => old_default,
        _ => c.u16()?,
    };
    let format = c.xstz()?;
    let help = c.xstz()?;
    let status = c.xstz()?;
    let (entry, exit) = (c.xstz()?, c.xstz()?);

    let mut x = String::from("<w:ffData>");
    val(&mut x, "w:name", &name);
    val(&mut x, "w:enabled", if flag(9) { "0" } else { "1" });
    val(&mut x, "w:calcOnExit", if flag(14) { "1" } else { "0" });
    for (tag, macro_name) in [("w:entryMacro", entry), ("w:exitMacro", exit)] {
        if !macro_name.is_empty() {
            val(&mut x, tag, &macro_name);
        }
    }
    for (tag, own, said) in [("w:helpText", flag(7), help), ("w:statusText", flag(8), status)] {
        if !said.is_empty() {
            let _ = write!(x, "<{tag} w:type=\"{}\" w:val=\"{}\"/>", if own { "text" } else { "autoText" }, escape(&said));
        }
    }
    match kind {
        0 => {
            x.push_str("<w:textInput>");
            let of = ["", "number", "date", "currentDate", "currentTime", "calculated"];
            if let Some(t) = of.get(usize::from(bits >> 11 & 7)).filter(|t| !t.is_empty()) {
                val(&mut x, "w:type", t);
            }
            if !text.is_empty() {
                val(&mut x, "w:default", &text);
            }
            if max_len > 0 {
                val(&mut x, "w:maxLength", &max_len.to_string());
            }
            if !format.is_empty() {
                val(&mut x, "w:format", &format);
            }
            x.push_str("</w:textInput>");
        }
        1 => {
            x.push_str("<w:checkBox>");
            // `iSize`: real files have other sizes than Word's default 10 pt only with it set.
            if flag(10) {
                val(&mut x, "w:size", &half_points.clamp(2, 3168).to_string());
            } else {
                x.push_str("<w:sizeAuto/>");
            }
            val(&mut x, "w:default", if default == 1 { "1" } else { "0" });
            if state != UNDEFINED {
                val(&mut x, "w:checked", if state == 1 { "1" } else { "0" });
            }
            x.push_str("</w:checkBox>");
        }
        2 => {
            x.push_str("<w:ddList>");
            if state != UNDEFINED {
                val(&mut x, "w:result", &state.to_string());
            }
            val(&mut x, "w:default", &default.to_string());
            // An STTB of Unicode strings with no extra data.
            if c.u16() == Some(0xFFFF) {
                let entries = c.u16().unwrap_or(0);
                c.u16();
                for _ in 0..usize::from(entries).min(MAX_ENTRIES) {
                    let Some(entry) = c.xst() else { break };
                    val(&mut x, "w:listEntry", &entry);
                }
            }
            x.push_str("</w:ddList>");
        }
        _ => return None,
    }
    x.push_str("</w:ffData>");
    Some(x)
}

/// `<tag w:val="text"/>`.
fn val(x: &mut String, tag: &str, text: &str) {
    let _ = write!(x, "<{tag} w:val=\"{}\"/>", escape(text));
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

#[cfg(test)]
pub(crate) mod tests {
    use craft_wordmodel::legacy_form::LegacyForm;

    fn xst(s: &str) -> Vec<u8> {
        let units: Vec<u16> = s.encode_utf16().collect();
        [vec![units.len() as u16], units].concat().iter().flat_map(|u| u.to_le_bytes()).collect()
    }

    /// A form field's data as Word stores it: `bits`, what follows the name, and the entries.
    pub(crate) fn nil_picf(bits: u16, half_points: u16, name: &str, after: &[u8], entries: &[&str]) -> Vec<u8> {
        let xstz = |s: &str| [xst(s), vec![0, 0]].concat();
        let mut body =
            [vec![0xFF; 4], bits.to_le_bytes().to_vec(), vec![0, 0], half_points.to_le_bytes().to_vec(), xstz(name), after.to_vec()].concat();
        for s in ["", "Help & \"more\"", "", "", ""] {
            body.extend(xstz(s));
        }
        if bits & 3 == 2 {
            body.extend([0xFFFF, entries.len() as u16, 0].iter().flat_map(|u: &u16| u.to_le_bytes()));
            entries.iter().for_each(|e| body.extend(xst(e)));
        }
        let mut out = ((super::HEADER + body.len()) as u32).to_le_bytes().to_vec();
        out.extend([0x44, 0]);
        out.resize(super::HEADER, 0);
        out.extend(body);
        out
    }

    /// Each kind gives the definition the model reads: a box that is ticked, or follows its
    /// default when nobody touched it, and a list's entries with the one chosen.
    #[test]
    fn form_fields_keep_their_state() {
        let form = |bits, size, after: &[u8], entries: &[&str]| {
            super::ff_data(&nil_picf(bits, size, "F1", after, entries), 0).and_then(|x| LegacyForm::parse(&x))
        };
        let name = || "F1".to_string();
        assert_eq!(form(1 | 1 << 2, 20, &[0, 0], &[]), Some(LegacyForm::CheckBox { name: name(), checked: true, size: None }));
        assert_eq!(form(1 | 25 << 2 | 1 << 10, 24, &[1, 0], &[]), Some(LegacyForm::CheckBox { name: name(), checked: true, size: Some(12.0) }));
        assert_eq!(form(1 | 1 << 10, 24, &[1, 0], &[]), Some(LegacyForm::CheckBox { name: name(), checked: false, size: Some(12.0) }));
        let list = form(2 | 1 << 2 | 1 << 15, 0, &[0, 0], &["One", "Two <2>"]).expect("a list");
        assert_eq!(list.shown_text(), Some("Two <2>"));
        assert!(matches!(form(0, 0, &[xst("Write here"), vec![0, 0]].concat(), &[]), Some(LegacyForm::Text { .. })));
    }

    /// Word 97's own way: no version, texts of one byte a character, the default before the name.
    #[test]
    fn form_fields_of_word_97_are_read() {
        let form = |bits: u16, default: u16, texts: [&str; 7]| {
            let texts = texts.iter().flat_map(|t| [&[t.len() as u8], t.as_bytes(), &[0]].concat()).collect::<Vec<u8>>();
            let body = [[bits, 9, 20, default].iter().flat_map(|u| u.to_le_bytes()).collect(), texts, vec![0]].concat();
            let mut out = ((super::HEADER + body.len()) as u32).to_le_bytes().to_vec();
            out.extend([0x44, 0]);
            out.resize(super::HEADER, 0);
            out.extend(body);
            (0..out.len()).for_each(|end| drop(super::ff_data(&out[..end], 0)));
            super::ff_data(&out, 0)
        };
        let tick = form(1 | 25 << 2, 1, ["Check6", "", "", "", "", "", ""]).and_then(|x| LegacyForm::parse(&x));
        assert_eq!(tick, Some(LegacyForm::CheckBox { name: "Check6".into(), checked: true, size: None }));
        let text = form(1 << 7, 0, ["Code", "caf\x0B", "", "Nine at most", "", "", ""]).expect("a text field");
        assert!(text.contains("\"Code\"") && text.contains("Nine at most") && text.contains("maxLength"), "{text}");
        assert_eq!(form(2, 0, ["List", "", "", "", "", "", ""]), None);
    }

    /// A cut definition, or a place with something else, gives none and doesn't panic.
    #[test]
    fn broken_form_data_is_ignored() {
        let whole = nil_picf(2 | 1 << 15, 0, "F1", &[0, 0], &["One", "Two"]);
        for end in 0..whole.len() {
            let _ = super::ff_data(&whole[..end], 0);
        }
        assert_eq!(super::ff_data(&whole[..0x50], 0), None);
        assert_eq!(super::ff_data(&whole, 3), None);
        assert_eq!(super::ff_data(&whole, u32::MAX), None);
    }
}
