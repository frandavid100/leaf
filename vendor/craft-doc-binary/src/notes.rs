//! Footnotes, endnotes and bookmarks: `PlcffndRef`/`PlcffndTxt`, `PlcfendRef`/`PlcfendTxt`,
//! and `SttbfBkmk` + `Plcfbkf`/`Plcfbkl` ([MS-DOC] §2.9).

/// Cap on notes and bookmarks per document.
const MAX: usize = 10_000;

/// Parse the note reference/story PLCs. `ref_pair`/`txt_pair` are the FIB pair indices
/// (`(2, 3)` for footnotes, `(46, 47)` for endnotes); story ranges are relative to the
/// note subdocument.
///
/// The story CPs of a well-formed PLC ascend, so the stories are disjoint. A hostile table
/// that steps back would make many notes read the same text again (each one materialised
/// as its own part), so a story starting before the end of the last one kept is dropped:
/// every subdocument CP becomes at most one note.
pub(crate) fn parse_notes(table: &[u8], fib: &crate::fib::Fib, ref_pair: usize, txt_pair: usize) -> Vec<(u32, (u32, u32))> {
    stories(table, fib, (ref_pair, 2), txt_pair).into_iter().map(|(_, cp, ab)| (cp, ab)).collect()
}

/// Those of any kind of note, whose references have `size` bytes of data each, with the place of
/// each in the reference PLC.
fn stories(table: &[u8], fib: &crate::fib::Fib, (ref_pair, size): (usize, usize), txt_pair: usize) -> Vec<(usize, u32, (u32, u32))> {
    let refs = fib.pair(ref_pair).and_then(|(fc, lcb)| plc_of(table, fc, lcb, size)).unwrap_or_default();
    let txts = fib.pair(txt_pair).and_then(|(fc, lcb)| plc_of(table, fc, lcb, 0)).unwrap_or_default();
    if txts.len() < 2 {
        return Vec::new();
    }
    let mut out = Vec::new();
    let mut kept_to = 0u32;
    // The reference PLC's aFtnIdx order matches the story order; pair them by index.
    // The last CP of it is the limit of the PLC, not a reference.
    for (i, &cp) in refs.iter().enumerate().take(refs.len().saturating_sub(1)) {
        if let (Some(&a), Some(&b)) = (txts.get(i), txts.get(i + 1))
            && b > a
            && a >= kept_to
        {
            out.push((i, cp, (a, b)));
            kept_to = b;
        }
    }
    out
}

/// How many comments the document has (`PlcfandRef`), read or not.
pub(crate) fn comments(table: &[u8], fib: &crate::fib::Fib) -> usize {
    let refs = fib.pair(crate::fib::pair::PLCF_AND_REF).and_then(|(fc, lcb)| plc_of(table, fc, lcb, ATRD_PRE10));
    refs.map_or(0, |cps| cps.len().saturating_sub(1))
}

/// The CPs of a PLC (the trailing element is a limit and is kept so callers can pair
/// range ends) plus the data-element size check. Returns the CPs only.
fn plc_of(table: &[u8], fc: u32, lcb: u32, data_size: usize) -> Option<Vec<u32>> {
    if lcb == 0 {
        return None;
    }
    let plc = table.get(fc as usize..(fc as usize).saturating_add(lcb as usize))?;
    if plc.len() < 4 {
        return None;
    }
    // aCP has one more element than aData: len = 4 * (n + 1) + data_size * n.
    let n = (plc.len() - 4) / (4 + data_size);
    if n == 0 || n > MAX {
        return None;
    }
    let mut cps = Vec::with_capacity(n.min(MAX));
    for i in 0..=n.min(MAX) {
        match plc.get(i * 4..i * 4 + 4) {
            Some(b) => cps.push(u32::from_le_bytes([b[0], b[1], b[2], b[3]])),
            None => break,
        }
    }
    Some(cps)
}

/// The bytes of an `ATRDPre10` (a comment's data in `PlcfandRef`) and of an `ATRDPost10` (its
/// date and thread in `AtrdExtra`).
const ATRD_PRE10: usize = 30;
const ATRD_POST10: usize = 18;

/// A comment: where its mark is, what it is on, its text in the comment subdocument, who wrote
/// it and when ([MS-DOC] §2.9.6, §2.9.5).
pub(crate) struct Comment {
    /// The text it is on, and where its mark is when it has none.
    pub(crate) on: (u32, u32),
    pub(crate) story: (u32, u32),
    pub(crate) author: String,
    pub(crate) initials: String,
    pub(crate) dttm: u32,
    /// The comment this one answers, by its place in the returned list.
    pub(crate) parent: Option<usize>,
}

/// The document's comments, in the order of their marks.
pub(crate) fn parse_comments(table: &[u8], fib: &crate::fib::Fib) -> Vec<Comment> {
    use crate::fib::pair;
    let bytes = |i: usize| fib.pair(i).and_then(|(fc, lcb)| table.get(fc as usize..(fc as usize).saturating_add(lcb as usize))).unwrap_or_default();
    let found = stories(table, fib, (pair::PLCF_AND_REF, ATRD_PRE10), pair::PLCF_AND_TXT);
    if found.is_empty() {
        return Vec::new();
    }
    let u16_at = |b: &[u8], at: usize| b.get(at..).and_then(|b| b.first_chunk()).map(|b| u16::from_le_bytes(*b));
    let u32_at = |b: &[u8], at: usize| b.get(at..).and_then(|b| b.first_chunk()).map(|b| u32::from_le_bytes(*b));
    let utf16 = |b: &[u8]| -> String {
        char::decode_utf16(b.as_chunks::<2>().0.iter().map(|c| u16::from_le_bytes(*c))).map(|c| c.unwrap_or('\u{FFFD}')).collect()
    };
    // `GrpXstAtnOwners`: the authors, each with its length before it.
    let mut authors = Vec::new();
    let mut rest = bytes(pair::GRP_XST_ATN_OWNERS);
    while let Some(len) = u16_at(rest, 0).filter(|_| authors.len() < MAX) {
        let end = 2 + usize::from(len) * 2;
        let Some(name) = rest.get(2..end) else { break };
        authors.push(utf16(name).chars().take(255).collect::<String>());
        rest = rest.get(end..).unwrap_or_default();
    }
    // The ranges: bookmarks named by a tag, which the comment gives.
    let starts = fib.pair(pair::PLCF_ATN_BKF).and_then(|(fc, lcb)| plc_of(table, fc, lcb, 4)).unwrap_or_default();
    let ends = fib.pair(pair::PLCF_ATN_BKL).and_then(|(fc, lcb)| plc_of(table, fc, lcb, 0)).unwrap_or_default();
    // Each entry of the `SttbfAtnBkmk` is an empty name (2 bytes) and 10 more: 2, the tag, 4.
    let tags = bytes(pair::STTBF_ATN_BKMK);
    let ranges: std::collections::HashMap<u32, (u32, u32)> = (0..starts.len().saturating_sub(1))
        .filter_map(|i| {
            let tag = u32_at(tags, 6 + i * 12 + 4)?;
            // Where its end is: the number that follows the starts.
            let end = u16_at(bytes(pair::PLCF_ATN_BKF), starts.len() * 4 + i * 4)?;
            Some((tag, (*starts.get(i)?, *ends.get(usize::from(end))?)))
        })
        .collect();
    let refs = bytes(pair::PLCF_AND_REF);
    let count = refs.len().saturating_sub(4) / (4 + ATRD_PRE10);
    let extra = bytes(pair::ATRD_EXTRA);
    let places: Vec<usize> = found.iter().map(|(i, _, _)| *i).collect();
    found
        .iter()
        .map(|&(i, cp, story)| {
            let data = refs.get((count + 1) * 4 + i * ATRD_PRE10..).unwrap_or_default();
            let initials = usize::from(u16_at(data, 0).unwrap_or(0)).min(9);
            let author = u16_at(data, 20).and_then(|a| authors.get(usize::from(a))).cloned().unwrap_or_default();
            let more = extra.get(i * ATRD_POST10..).filter(|b| b.len() >= ATRD_POST10).unwrap_or_default();
            // How deep it is in its thread, and how far before it the one it answers is.
            let parent = u32_at(more, 6)
                .filter(|depth| *depth > 0)
                .and_then(|_| u32_at(more, 10))
                .and_then(|far| i.checked_add_signed(far as i32 as isize))
                .filter(|p| *p < i)
                .and_then(|p| places.binary_search(&p).ok());
            let on = u32_at(data, 26).and_then(|tag| ranges.get(&tag)).copied().filter(|(a, b)| a <= b && *b <= cp);
            Comment {
                on: on.unwrap_or((cp, cp)),
                story,
                author,
                initials: utf16(data.get(2..2 + initials * 2).unwrap_or_default()),
                dttm: u32_at(more, 0).unwrap_or(0),
                parent,
            }
        })
        .collect()
}

/// A bookmark boundary to insert while walking.
pub(crate) enum Mark {
    Start(String),
    End(String),
}

/// Parse `SttbfBkmk` + `Plcfbkf` + `Plcfbkl` into (cp, event) pairs sorted for a sequential
/// walk. Hidden bookmarks (leading `_`) are kept: the engine can decide.
pub(crate) fn parse_bookmarks(table: &[u8], fib: &crate::fib::Fib) -> Vec<(u32, Mark)> {
    let names = fib.pair(crate::fib::pair::STTBF_BKMK).and_then(|(fc, lcb)| sttb_strings(table, fc, lcb)).unwrap_or_default();
    let starts = fib.pair(crate::fib::pair::PLCF_BKF).and_then(|(fc, lcb)| plc_of(table, fc, lcb, 4)).unwrap_or_default();
    let ends = fib.pair(crate::fib::pair::PLCF_BKL).and_then(|(fc, lcb)| plc_of(table, fc, lcb, 0)).unwrap_or_default();
    let n = starts.len().saturating_sub(1).min(ends.len().saturating_sub(1)).min(names.len()).min(MAX);
    // The ends are sorted too: which one is a bookmark's is in the number (`FBKF.ibkl`) after the
    // starts. Where two have the same one the numbers say nothing, and the order is kept.
    let after = fib.pair(crate::fib::pair::PLCF_BKF).and_then(|(fc, _)| table.get(fc as usize + starts.len() * 4..)).unwrap_or_default();
    let mut numbers: Vec<usize> = after.as_chunks::<4>().0.iter().take(n).map(|b| usize::from(u16::from_le_bytes([b[0], b[1]]))).collect();
    let mut sorted = numbers.clone();
    sorted.sort_unstable();
    sorted.dedup();
    if sorted.len() < n || sorted.last().is_some_and(|l| *l >= ends.len() - 1) {
        numbers = (0..n).collect();
    }
    let mut out = Vec::with_capacity(n * 2);
    for i in 0..n {
        let (Some(&a), Some(&b)) = (starts.get(i), numbers.get(i).and_then(|e| ends.get(*e))) else { break };
        if b < a {
            continue;
        }
        if let Some(name) = names.get(i) {
            if name.is_empty() {
                continue;
            }
            out.push((a, Mark::Start(name.clone())));
            out.push((b, Mark::End(name.clone())));
        }
    }
    out.sort_by_key(|(cp, m)| (*cp, matches!(m, Mark::End(_))));
    out
}

/// Strings of an STTB: extended (fExtend = 0xFFFF, 2-byte length and UTF-16 chars) or not
/// (1-byte length and Windows-1252 chars). `cbExtra` bytes after each string are skipped.
/// Names are kept to 40 characters, but the reader always advances by the stored length.
fn sttb_strings(table: &[u8], fc: u32, lcb: u32) -> Option<Vec<String>> {
    sttb_strings_max(table, fc, lcb, 40)
}

/// [`sttb_strings`] keeping up to `max` characters of each string.
pub(crate) fn sttb_strings_max(table: &[u8], fc: u32, lcb: u32, max: usize) -> Option<Vec<String>> {
    let b = table.get(fc as usize..(fc as usize).saturating_add(lcb as usize))?;
    let extended = b.get(0..2)? == [0xFF, 0xFF];
    let head = if extended { 2 } else { 0 };
    let h = b.get(head..head + 4)?;
    let c_data = u16::from_le_bytes([h[0], h[1]]) as usize;
    let cb_extra = u16::from_le_bytes([h[2], h[3]]) as usize;
    if c_data > MAX {
        return None;
    }
    let mut at = head + 4;
    let mut out = Vec::with_capacity(c_data);
    for _ in 0..c_data {
        let (cch, unit) = if extended {
            match b.get(at..at + 2) {
                Some(x) => (u16::from_le_bytes([x[0], x[1]]) as usize, 2),
                None => break,
            }
        } else {
            match b.get(at) {
                Some(&x) => (x as usize, 1),
                None => break,
            }
        };
        at += unit;
        let Some(chars) = b.get(at..at + cch * unit) else { break };
        at += cch * unit;
        // The string's extra data must be there too, or the table is cut short.
        if b.get(at..at + cb_extra).is_none() {
            break;
        }
        at += cb_extra;
        let s: String = if extended {
            // UTF-16: a surrogate pair is one character; a lone surrogate becomes U+FFFD.
            char::decode_utf16(chars.as_chunks::<2>().0.iter().map(|c| u16::from_le_bytes(*c))).take(max).map(|c| c.unwrap_or('\u{FFFD}')).collect()
        } else {
            chars.iter().take(max).map(|&c| craft_codepage::cp1252(c)).collect()
        };
        out.push(s);
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::sttb_strings;

    fn ext_sttb(names: &[&str], extra: &[u8]) -> Vec<u8> {
        let mut b = vec![0xFF, 0xFF];
        b.extend_from_slice(&(names.len() as u16).to_le_bytes());
        b.extend_from_slice(&(extra.len() as u16).to_le_bytes());
        for n in names {
            let units: Vec<u16> = n.encode_utf16().collect();
            b.extend_from_slice(&(units.len() as u16).to_le_bytes());
            for u in units {
                b.extend_from_slice(&u.to_le_bytes());
            }
            b.extend_from_slice(extra);
        }
        b
    }

    /// A character outside the BMP (a surrogate pair) stays one character; a lone surrogate
    /// is U+FFFD. The limit counts characters, not UTF-16 units.
    #[test]
    fn extended_strings_decode_surrogate_pairs() {
        let mut b = ext_sttb(&["Ada \u{1F600}"], &[]);
        let lone = [0x00u8, 0xD8];
        b[2] = 2;
        b.extend_from_slice(&2u16.to_le_bytes());
        b.extend_from_slice(&lone);
        b.extend_from_slice(&u16::from(b'x').to_le_bytes());
        let got = super::sttb_strings_max(&b, 0, b.len() as u32, 5).unwrap();
        assert_eq!(got, vec!["Ada \u{1F600}".to_string(), "\u{FFFD}x".to_string()]);
    }

    #[test]
    fn long_bookmark_name_does_not_desync_table() {
        let long = "A".repeat(50);
        let b = ext_sttb(&[&long, "bm2"], &[]);
        let got = sttb_strings(&b, 0, b.len() as u32).unwrap();
        assert_eq!(got, vec!["A".repeat(40), "bm2".to_string()]);
    }

    #[test]
    fn sttb_extra_data_is_skipped() {
        let b = ext_sttb(&["first", "bm2"], &[1, 2, 3, 4]);
        let got = sttb_strings(&b, 0, b.len() as u32).unwrap();
        assert_eq!(got, vec!["first".to_string(), "bm2".to_string()]);
    }

    #[test]
    fn a_name_without_its_extra_data_is_dropped() {
        let mut b = ext_sttb(&["first", "bm2"], &[1, 2, 3, 4]);
        b.truncate(b.len() - 2);
        let got = sttb_strings(&b, 0, b.len() as u32).unwrap();
        assert_eq!(got, vec!["first".to_string()]);
    }

    #[test]
    fn non_extended_sttb_reads_byte_strings() {
        let mut b = Vec::new();
        b.extend_from_slice(&2u16.to_le_bytes());
        b.extend_from_slice(&2u16.to_le_bytes());
        for n in ["one", "caf\u{e9}"] {
            let bytes: Vec<u8> = n.chars().map(|c| c as u8).collect();
            b.push(bytes.len() as u8);
            b.extend_from_slice(&bytes);
            b.extend_from_slice(&[9, 9]);
        }
        let got = sttb_strings(&b, 0, b.len() as u32).unwrap();
        assert_eq!(got, vec!["one".to_string(), "caf\u{e9}".to_string()]);
    }
}
