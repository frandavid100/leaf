//! The document's own settings, from the document properties (`Dop`, [MS-DOC] §2.7).

use craft_wordmodel::Settings;

/// Bytes of the `DopBase` that every version writes.
const BASE_LEN: usize = 84;
/// Bytes of the `Dop2000`, the first with the newer compatibility options (`Copts`).
const DOP_2000_LEN: usize = 544;
/// Where the second half of the `Dop2000`'s `Copts` starts.
const COPTS_2: usize = 512;

/// Take from `dop` the settings that change how the document looks, and whether changes are
/// being tracked. One cut short says nothing.
pub(crate) fn read(dop: &[u8], settings: &mut Settings) {
    let Some(base) = dop.get(..BASE_LEN) else { return };
    let bit = |byte: usize, bit: u8| base[byte] >> bit & 1 == 1;
    let twips = |at: usize| f32::from(u16::from_le_bytes([base[at], base[at + 1]])) / 20.0;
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
