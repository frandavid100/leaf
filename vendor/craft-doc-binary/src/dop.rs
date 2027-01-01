//! The document's own settings, from the document properties (`Dop`, [MS-DOC] §2.7).

use craft_wordmodel::Settings;
use craft_wordmodel::section::{NotePos, NoteProps, NoteRestart, NumFormat};

/// Bytes of the `DopBase` that every version writes.
const BASE_LEN: usize = 84;
/// Bytes of the `Dop2000`, the first with the newer compatibility options (`Copts`).
const DOP_2000_LEN: usize = 544;
/// Where the second half of the `Dop2000`'s `Copts` starts.
const COPTS_2: usize = 512;

/// The byte of the `Dop2003` whose last bit is `fDispBkSpSaved`.
const SHOW_BACKGROUND: usize = 598;

/// Where the `Dop97` has the number formats of footnotes and of endnotes.
const NOTE_FORMATS: usize = 492;

/// Where footnotes go (`fpc`): an endnote's place is the document's alone.
pub(crate) fn footnote_place(fpc: u8) -> NotePos {
    if fpc == 2 { NotePos::BeneathText } else { NotePos::PageBottom }
}

/// Where the numbers of notes start again (`rncFtn`, `rncEdn`).
pub(crate) fn note_restart(rnc: u8) -> NoteRestart {
    match rnc {
        1 => NoteRestart::EachSect,
        2 => NoteRestart::EachPage,
        _ => NoteRestart::Continuous,
    }
}

/// The document's notes: their place, number format, first number and where they start again.
fn notes(dop: &[u8], base: &[u8], settings: &mut Settings) {
    let props = |at: usize, pos: NotePos| {
        let v = u16::from_le_bytes([base[at], base[at + 1]]);
        let (restart, start) = (note_restart((v & 3) as u8), u32::from(v >> 2));
        // What is as Word has it in a new document stays unsaid.
        NoteProps {
            pos: (!matches!(pos, NotePos::PageBottom | NotePos::DocEnd)).then_some(pos),
            num_fmt: None,
            num_start: (start > 1).then_some(start),
            num_restart: (restart != NoteRestart::Continuous).then_some(restart),
        }
    };
    settings.footnote_pr = props(2, footnote_place(base[0] >> 5 & 3));
    settings.endnote_pr = props(52, if base[54] & 3 == 0 { NotePos::SectEnd } else { NotePos::DocEnd });
    let format = |at: usize, default: NumFormat| match dop.get(at..at + 2) {
        Some(&[nfc, 0]) => crate::list::num_format(nfc),
        _ => default,
    };
    settings.footnote_format = format(NOTE_FORMATS, NumFormat::Decimal);
    settings.endnote_format = format(NOTE_FORMATS + 2, NumFormat::LowerRoman);
}

/// Whether the document shows the colour behind its pages: only in the web view before Word 2003.
pub(crate) fn shows_background(dop: &[u8]) -> bool {
    dop.get(SHOW_BACKGROUND).is_some_and(|b| b & 0x80 != 0)
}

/// Take from `dop` the settings that change how the document looks, and whether changes are
/// being tracked. One cut short says nothing.
pub(crate) fn read(dop: &[u8], settings: &mut Settings) {
    let Some(base) = dop.get(..BASE_LEN) else { return };
    let bit = |byte: usize, bit: u8| base[byte] >> bit & 1 == 1;
    let twips = |at: usize| f32::from(u16::from_le_bytes([base[at], base[at + 1]])) / 20.0;
    notes(dop, base, settings);
    settings.even_odd_headers = bit(0, 0);
    settings.hyphenate_caps = bit(5, 3);
    settings.auto_hyphenation = bit(5, 4);
    settings.track_changes = bit(5, 7);
    settings.mirror_margins = bit(6, 5);
    // Word never lays text out with stops at no distance from each other.
    if twips(10) > 0.0 {
        settings.default_tab = twips(10);
    }
    if twips(14) > 0.0 {
        settings.hyphenation_zone = twips(14);
    }
    settings.consecutive_hyphen_limit = u32::from(u16::from_le_bytes([base[16], base[17]]));
    // Word 97 always adds the space after a paragraph to the space before the next.
    let newer = dop.get(COPTS_2).copied().filter(|_| dop.len() >= DOP_2000_LEN);
    settings.sum_paragraph_spacing = newer.is_none_or(|c| c & 4 != 0);
    settings.adjust_line_height_in_table = newer.is_some_and(|c| c & 8 == 0);
}
