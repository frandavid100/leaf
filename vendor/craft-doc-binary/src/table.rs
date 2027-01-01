//! Tables: the table sprms (sgc 5) carried by a row-end (TTP) mark's grpprl, and the
//! assembly of cell-ended paragraphs into [`Table`] blocks ([MS-DOC] §2.6.3, §2.4.3).

use std::sync::Arc;

use craft_wordmodel::Rgb;
use craft_wordmodel::para::{Anchor, FloatAlign, Paragraph};
use craft_wordmodel::props::{
    Align, Border, Borders, CellProps, CellSpacing, CellSpacingKind, HeightRule, PropChange, RowProps, TableFloat, TableProps, TextDirection, VAlign, VMerge,
};
use craft_wordmodel::table::{Cell, Row, Table};
use craft_wordmodel::{Block, Blocks, para_block};

use crate::fmt::{self, shd_rgb, shd80_rgb};
use crate::rmark::{self, PropRMark, Revisions};
use crate::sprm::{self, Prl};

// Paragraph sprms for table membership.
const P_IN_TABLE: u16 = 0x2416;
const P_TTP: u16 = 0x2417;
/// `sprmPItap`: table depth, 1 for a table in the text.
const P_ITAP: u16 = 0x6649;
const P_INNER_TABLE_CELL: u16 = 0x244B;
const P_INNER_TTP: u16 = 0x244C;

// Table sprms ([MS-DOC] §2.6.3).
const T_JC: u16 = 0x5400;
const T_ISTD: u16 = 0x563A;
const T_JC_90: u16 = 0x548A;
const T_DXA_LEFT: u16 = 0x9601;
const T_DXA_GAP_HALF: u16 = 0x9602;
const T_TABLE_HEADER: u16 = 0x3404;
const T_TABLE_BORDERS_80: u16 = 0xD605;
/// The same six borders with full colours, after the `80` ones in files newer than Word 97.
const T_TABLE_BORDERS: u16 = 0xD613;
const T_ROW_HEIGHT: u16 = 0x9407;
const T_DEF_TABLE: u16 = 0xD608;
/// The full colours of each cell's top, left, bottom and right border.
const T_BRC_CV: [u16; 4] = [0xD61A, 0xD61B, 0xD61C, 0xD61D];
/// A border for some sides of some cells: `Brc80`, and with a full colour.
const T_SET_BRC_80: u16 = 0xD620;
const T_SET_BRC: u16 = 0xD62F;
const T_DEF_TABLE_SHD_80: u16 = 0xD609;
/// `sprmTDefTableShd` / `Shd2nd` / `Shd3rd`: 10-byte `Shd`s for cells 0-21, 22-43, 44-62.
const T_DEF_TABLE_SHD: u16 = 0xD612;
const T_DEF_TABLE_SHD_2ND: u16 = 0xD616;
const T_DEF_TABLE_SHD_3RD: u16 = 0xD60C;
/// `sprmTDefTableShdRaw` / `Raw2nd` / `Raw3rd`: the same `Shd` arrays over the same cell
/// ranges, which Word 2007+ writes next to the above.
const T_DEF_TABLE_SHD_RAW: u16 = 0xD670;
const T_DEF_TABLE_SHD_RAW_2ND: u16 = 0xD671;
const T_DEF_TABLE_SHD_RAW_3RD: u16 = 0xD672;
const T_MERGE: u16 = 0x5624;
/// `sprmTDelete`, `sprmTInsert` and `sprmTDxaCol`: a row's cells removed, added and resized.
const T_DELETE: u16 = 0x5622;
const T_INSERT: u16 = 0x7621;
const T_DXA_COL: u16 = 0x7623;
const T_VERT_MERGE: u16 = 0xD62B;
const T_VERT_ALIGN: u16 = 0xD62C;
const T_SET_SHD: u16 = 0xD62D;
const T_CANT_SPLIT: u16 = 0x3466;
const T_CELL_WIDTH: u16 = 0xD635;
const T_CELL_SPACING: u16 = 0xD633;
const T_TEXT_FLOW: u16 = 0x7629;
/// sprmTFAutofit: the columns fit what the cells hold. A table without it has fixed ones.
pub(crate) const T_AUTOFIT: u16 = 0x3615;
/// sprmTTableWidth: the table's preferred width.
pub(crate) const T_TABLE_WIDTH: u16 = 0xF614;
const T_FIT_TEXT: u16 = 0xF636;
const T_NO_WRAP: u16 = 0xD639;
const T_HIDE_MARK: u16 = 0xD642;
/// `sprmTCellPadding` and `sprmTCellPaddingDefault`: the cell margins of some cells and of all.
const T_CELL_PADDING: u16 = 0xD632;
const T_CELL_PADDING_DEFAULT: u16 = 0xD634;

// A floating table: what its place is measured from, its place, and how far the text stays.
const T_PC: u16 = 0x360D;
const T_DXA_ABS: u16 = 0x940E;
const T_DYA_ABS: u16 = 0x940F;
const T_DXA_FROM_TEXT: u16 = 0x9410;
const T_DYA_FROM_TEXT: u16 = 0x9411;
const T_DXA_FROM_TEXT_RIGHT: u16 = 0x941E;
const T_DYA_FROM_TEXT_BOTTOM: u16 = 0x941F;
const T_NO_ALLOW_OVERLAP: u16 = 0x3465;

/// Most grid columns we build from a `sprmTDefTable` (the model's own cap is 63; one more
/// edge is fine but merged rows can sum spans slightly over, so clamp when assembling).
const MAX_COLS: usize = 63;

/// What a paragraph mark says about its table context, from its PAPX.
#[derive(Clone, Default)]
pub(crate) struct RowInfo {
    pub(crate) in_table: bool,
    pub(crate) ttp: bool,
    /// The mark itself was 0x07 (a cell end), set by the walker.
    pub(crate) cell_mark: bool,
    /// `sprmPFInnerTableCell` and `sprmPFInnerTtp`: a paragraph mark that ends a cell or a row of
    /// a table inside another.
    pub(crate) inner_cell: bool,
    pub(crate) inner_ttp: bool,
    /// Table depth from `sprmPItap`: 1 for a table in the text.
    pub(crate) depth: u32,
    /// Cell-edge positions (points) from `sprmTDefTable` — [MS-DOC] defines them per row,
    /// so each row keeps its own; ascending in well-formed rows, the first edge usually 0
    /// (the row origin). Rows without a `sprmTDefTable` keep this empty.
    pub(crate) edges: Vec<f32>,
    height: Option<f32>,
    height_rule: HeightRule,
    header: bool,
    pub(crate) cant_split: bool,
    align: Option<Align>,
    /// Where the row's first text stands (points from the margin), as the model's indent says in
    /// these files: its first edge and its first cell's left margin.
    indent: Option<f32>,
    /// The margins (top, left, bottom, right) of every cell, and the sides some cells change.
    margins: Option<[f32; 4]>,
    paddings: Vec<(u8, [Option<f32>; 4])>,
    float: Option<TableFloat>,
    borders: Option<Borders>,
    /// The sides some cells draw otherwise than the table's borders say.
    cell_borders: Vec<(u8, Borders)>,
    /// The row takes a table style, whose borders this reader does not know.
    styled: bool,
    /// Horizontal merges: (itcFirst, itcLim) cell-index ranges.
    merges: Vec<(u8, u8)>,
    /// Per-cell overrides keyed by (pre-merge) cell index.
    vmerge: Vec<(u8, VMerge)>,
    /// Later entries win: the `Shd` arrays override the `Shd80` fallback before them, and an
    /// automatic `Shd` (`None`) clears it.
    shading: Vec<(u8, Option<Rgb>)>,
    widths: Vec<(u8, f32)>,
    width_pcts: Vec<(u8, f32)>,
    valign: Vec<(u8, VAlign)>,
    /// Each cell's [`LOOK_BITS`].
    looks: Vec<(u8, u16)>,
    /// The table's columns fit what its cells hold.
    autofit: bool,
    /// The table's preferred width, in points or as a percentage.
    table_width: Option<f32>,
    table_width_pct: Option<f32>,
    /// The space between cells, in twips.
    spacing: Option<u32>,
    fmt_rev: Option<u32>,
    old: Option<Box<RowInfo>>,
}

/// Read the table context out of a paragraph mark's PAPX grpprl.
impl RowInfo {
    /// Take what the row's TC80s say where no sprm said otherwise.
    fn start_from(&mut self, tc_flags: Vec<TcFlags>) {
        // The TC80s are each cell's starting point; an explicit `sprmTVertMerge` or
        // `sprmTVertAlign` for the cell overrides them wherever it stands in the grpprl. Word
        // writes the modifiers after the `sprmTDefTable`; letting them win when a file puts one
        // before it too is a robustness choice, not an observed Word behaviour.
        for f in tc_flags {
            if let Some(m) = f.vmerge
                && !self.vmerge.iter().any(|(k, _)| *k == f.cell)
            {
                self.vmerge.push((f.cell, m));
            }
            if let Some(v) = f.valign
                && !self.valign.iter().any(|(k, _)| *k == f.cell)
            {
                self.valign.push((f.cell, v));
            }
        }
    }

    /// Sets the `bits` of a `TCGRF` in the cells `first..lim`.
    fn change_looks(&mut self, first: u8, lim: u8, bits: u16, value: u16) {
        for cell in first..lim.min(MAX_COLS as u8) {
            match self.looks.iter_mut().find(|(k, _)| *k == cell) {
                Some((_, look)) => *look = *look & !bits | value & bits,
                None => self.looks.push((cell, value & bits)),
            }
        }
    }

    /// Give the row the cell widths (points) that its sprms changed or, in a row without a
    /// `sprmTDefTable`, made. Such a row starts where `sprmTDxaLeft` puts its text, less the gap.
    fn resize(&mut self, columns: Option<Vec<f32>>, dxa_left: Option<i16>, gap_half: Option<i16>) {
        let Some(columns) = columns else { return };
        let left = f32::from(dxa_left.unwrap_or(0)) - f32::from(gap_half.unwrap_or(0));
        let mut edge = self.edges.first().copied().unwrap_or(left / 20.0);
        self.edges = vec![edge];
        for width in columns {
            edge += width;
            self.edges.push(edge);
        }
    }

    /// Take the row's cell margins and, from them, its indent. Half the gap between cells is the
    /// left and right margin, unless a `sprmTCellPaddingDefault` says other.
    fn place(&mut self, padding: [Option<f32>; 4], dxa_left: Option<i16>, gap_half: Option<i16>) {
        let gap = f32::from(gap_half.unwrap_or(0).max(0)) / 20.0;
        let margins = [padding[0].unwrap_or(0.0), padding[1].unwrap_or(gap), padding[2].unwrap_or(0.0), padding[3].unwrap_or(gap)];
        let known = gap_half.is_some() || padding.iter().any(Option::is_some) || !self.edges.is_empty();
        self.margins = known.then_some(margins);
        let edge = match dxa_left {
            Some(l) => f32::from(l) / 20.0 - gap,
            None => match self.edges.first() {
                Some(e) => *e,
                None => return,
            },
        };
        let own = self.paddings.iter().find(|(k, _)| *k == 0).and_then(|(_, p)| p[1]);
        self.indent = Some((edge + own.unwrap_or(margins[1])).clamp(-1584.0, 1584.0));
    }

    /// Does the mark belong to a table: inside one, ending a row, or ending a cell?
    pub(crate) fn is_table(&self) -> bool {
        self.in_table || self.ttp || self.cell_mark
    }

    /// The row height from `sprmTDyaRowHeight`, for tests.
    #[cfg(test)]
    pub(crate) fn height(&self) -> Option<f32> {
        self.height
    }

    /// The fill cell `i` ends up with (the last shading entry for it wins), for tests.
    #[cfg(test)]
    pub(crate) fn shading_of(&self, i: u8) -> Option<Rgb> {
        self.shading.iter().rfind(|(k, _)| *k == i).and_then(|(_, s)| *s)
    }

    /// The width cell `i` ends up with, for tests.
    #[cfg(test)]
    pub(crate) fn width_of(&self, i: u8) -> Option<f32> {
        self.widths.iter().rfind(|(k, _)| *k == i).map(|(_, w)| *w)
    }

    /// The vertical merge cell `i` ends up with, for tests.
    #[cfg(test)]
    pub(crate) fn vmerge_of(&self, i: u8) -> Option<VMerge> {
        self.vmerge.iter().find(|(k, _)| *k == i).map(|(_, m)| *m)
    }

    /// The vertical alignment cell `i` ends up with, for tests.
    #[cfg(test)]
    pub(crate) fn valign_of(&self, i: u8) -> Option<VAlign> {
        self.valign.iter().rfind(|(k, _)| *k == i).map(|(_, v)| *v)
    }

    /// The borders cell `i` has of its own, for tests.
    #[cfg(test)]
    pub(crate) fn borders_of(&self, i: u8) -> Option<Borders> {
        self.cell_borders.iter().find(|(k, _)| *k == i).map(|(_, b)| *b)
    }

    /// How many per-cell overrides the row keeps, for tests.
    #[cfg(test)]
    pub(crate) fn overrides(&self) -> usize {
        self.vmerge.len() + self.cell_borders.len() + self.shading.len() + self.widths.len() + self.width_pcts.len() + self.valign.len() + self.looks.len() + self.merges.len()
    }

    /// The width percentage cell `i` ends up with, for tests.
    #[cfg(test)]
    pub(crate) fn width_pct_of(&self, i: u8) -> Option<f32> {
        self.width_pcts.iter().rfind(|(k, _)| *k == i).map(|(_, w)| *w)
    }
}

/// Set cell `c`'s override to `v`, replacing an earlier one: one slot per cell, however often
/// a PAPX repeats the sprm, so a shared PAPX can't pile up copies on every paragraph mark.
fn set<T>(slots: &mut Vec<(u8, T)>, c: u8, v: T) {
    match slots.iter_mut().find(|(k, _)| *k == c) {
        Some(slot) => slot.1 = v,
        None => slots.push((c, v)),
    }
}

#[cfg(test)]
pub(crate) fn decode(papx: &[u8]) -> RowInfo {
    decode_with_revs(papx, None)
}

pub(crate) fn decode_with_revs(papx: &[u8], revs: Option<&Revisions>) -> RowInfo {
    let mut r = RowInfo::default();
    let mut gap_half: Option<i16> = None;
    let mut dxa_left: Option<i16> = None;
    let mut old_snap: Option<Box<RowInfo>> = None;
    let mut prop_rmark = PropRMark::default();
    let mut tc_flags: Vec<TcFlags> = Vec::new();
    let mut columns: Option<Vec<f32>> = None;
    let mut padding: [Option<f32>; 4] = [None; 4];
    let mut floats = false;
    for prl in sprm::iter(papx) {
        // The membership sprms are paragraph sprms (sgc 1); the rest here are table sprms
        // (sgc 5), so match opcodes directly.
        match prl.op {
            rmark::T_WALL => {
                old_snap = if rmark::wall_on(prl.operand) {
                    let mut snap = r.clone();
                    snap.place(padding, dxa_left, gap_half);
                    Some(Box::new(snap))
                } else {
                    None
                };
            }
            rmark::T_PROP_RMARK => prop_rmark.apply(prl.operand),
            P_IN_TABLE => r.in_table = prl.operand.first().copied().unwrap_or(0) != 0,
            P_TTP => r.ttp = prl.operand.first().copied().unwrap_or(0) != 0,
            P_INNER_TABLE_CELL => r.inner_cell = prl.operand.first().copied().unwrap_or(0) != 0,
            P_INNER_TTP => r.inner_ttp = prl.operand.first().copied().unwrap_or(0) != 0,
            P_ITAP => r.depth = i32_of(&prl).unwrap_or(0).max(0) as u32,
            T_DEF_TABLE => {
                r.edges = def_table_edges(prl.operand);
                tc_flags = def_table_cell_flags(prl.operand);
                r.looks = tc_flags.iter().filter(|f| f.look != 0).map(|f| (f.cell, f.look)).collect();
                r.cell_borders = def_table_cell_borders(prl.operand);
                columns = None;
            }
            T_INSERT | T_DELETE | T_DXA_COL => {
                let columns = columns.get_or_insert_with(|| r.edges.windows(2).map(|w| w[1] - w[0]).collect());
                change_columns(columns, &prl);
            }
            T_AUTOFIT => r.autofit = prl.operand.first() == Some(&1),
            T_TABLE_WIDTH => {
                if let [fts, w0, w1, ..] = *prl.operand {
                    let width = f32::from(u16::from_le_bytes([w0, w1]));
                    r.table_width = (fts == 3 && width > 0.0).then_some((width / 20.0).min(1584.0));
                    r.table_width_pct = (fts == 2 && width > 0.0).then_some((width / 50.0).min(600.0));
                }
            }
            T_TABLE_HEADER => r.header = prl.operand.first().copied().unwrap_or(0) != 0,
            // Word 97's own mark for it (0x3403), alone, doesn't keep a row whole: Word splits it.
            T_CANT_SPLIT => r.cant_split = prl.operand.first().copied().unwrap_or(0) != 0,
            T_ROW_HEIGHT => {
                if let Some(v) = s16(&prl) {
                    if v < 0 {
                        r.height_rule = HeightRule::Exact;
                        r.height = Some((-(v as f32) / 20.0).clamp(0.0, 1584.0));
                    } else {
                        r.height_rule = HeightRule::AtLeast;
                        r.height = Some((v as f32 / 20.0).clamp(0.0, 1584.0));
                    }
                }
            }
            T_JC | T_JC_90 => {
                r.align = match u16_of(&prl).unwrap_or(0) {
                    1 => Some(Align::Center),
                    2 => Some(Align::Right),
                    _ => Some(Align::Left),
                };
            }
            T_DXA_LEFT => dxa_left = s16(&prl),
            T_DXA_GAP_HALF => gap_half = s16(&prl),
            T_PC
            | T_DXA_ABS
            | T_DYA_ABS
            | T_DXA_FROM_TEXT
            | T_DYA_FROM_TEXT
            | T_DXA_FROM_TEXT_RIGHT
            | T_DYA_FROM_TEXT_BOTTOM
            | T_NO_ALLOW_OVERLAP => {
                change_float(&mut r.float, &prl);
                floats |= matches!(prl.op, T_PC | T_DXA_ABS | T_DYA_ABS) && r.float.is_some();
            }
            T_CELL_PADDING_DEFAULT => {
                if let Some((_, p)) = cell_padding(prl.operand) {
                    merge_padding(&mut padding, p);
                }
            }
            T_CELL_PADDING => {
                if let Some((cells, p)) = cell_padding(prl.operand) {
                    for c in cells {
                        let mut own = r.paddings.iter().find(|(k, _)| *k == c).map_or([None; 4], |(_, p)| *p);
                        merge_padding(&mut own, p);
                        set(&mut r.paddings, c, own);
                    }
                }
            }
            T_TABLE_BORDERS_80 => r.borders = table_borders(prl.operand),
            T_TABLE_BORDERS => r.borders = table_borders_full(prl.operand).or(r.borders),
            T_SET_BRC_80 | T_SET_BRC => set_cell_borders(&mut r.cell_borders, &prl),
            T_ISTD => r.styled = true,
            op if T_BRC_CV.contains(&op) => {
                let side = usize::from(op - T_BRC_CV[0]);
                let colors = prl.operand.get(1..).unwrap_or(&[]).as_chunks::<4>().0;
                for (c, b) in &mut r.cell_borders {
                    if let Some(&[red, green, blue, 0]) = colors.get(usize::from(*c))
                        && let Some(b) = border_side(b, side)
                        && b.is_drawn()
                    {
                        b.color = Some(Rgb(red, green, blue));
                    }
                }
            }
            T_MERGE => {
                // Rows apply only the first MAX_COLS merges.
                if let [a, b, ..] = prl.operand
                    && b > a
                    && r.merges.len() < MAX_COLS
                {
                    r.merges.push((*a, *b));
                }
            }
            T_VERT_MERGE => {
                // cb, itc, flag: 1 = continues the merge from above, 3 = restarts it.
                if let [_, itc, flag, ..] = prl.operand {
                    let m = match flag {
                        3 => VMerge::Restart,
                        1 => VMerge::Continue,
                        _ => VMerge::None,
                    };
                    // The first override for a cell wins.
                    if m != VMerge::None && !r.vmerge.iter().any(|(k, _)| k == itc) {
                        r.vmerge.push((*itc, m));
                    }
                }
            }
            T_SET_SHD => {
                if let Some(rgb) = prl.operand.get(3..).and_then(shd_rgb)
                    && let [a, b, ..] = prl.operand.get(1..3).unwrap_or(&[])
                {
                    for c in *a..(*b).min(MAX_COLS as u8) {
                        set(&mut r.shading, c, Some(rgb));
                    }
                }
            }
            T_DEF_TABLE_SHD_80 => {
                let cells = prl.operand.get(1..).unwrap_or(&[]);
                for (i, b) in cells.as_chunks::<2>().0.iter().take(MAX_COLS).enumerate() {
                    if let Some(rgb) = shd80_rgb(b) {
                        set(&mut r.shading, i as u8, Some(rgb));
                    }
                }
            }
            T_DEF_TABLE_SHD | T_DEF_TABLE_SHD_RAW | T_DEF_TABLE_SHD_2ND | T_DEF_TABLE_SHD_RAW_2ND | T_DEF_TABLE_SHD_3RD | T_DEF_TABLE_SHD_RAW_3RD => {
                // Each array covers its own cell range (0-21, 22-43, 44-62); extra entries
                // are ignored so an over-long array can't override the next range.
                let (first, lim) = match prl.op {
                    T_DEF_TABLE_SHD_2ND | T_DEF_TABLE_SHD_RAW_2ND => (22, 44),
                    T_DEF_TABLE_SHD_3RD | T_DEF_TABLE_SHD_RAW_3RD => (44, MAX_COLS),
                    _ => (0, 22),
                };
                let cells = prl.operand.get(1..).unwrap_or(&[]);
                let raw = matches!(prl.op, T_DEF_TABLE_SHD_RAW | T_DEF_TABLE_SHD_RAW_2ND | T_DEF_TABLE_SHD_RAW_3RD);
                for (i, b) in cells.as_chunks::<10>().0.iter().take(lim - first).enumerate() {
                    // In the Raw arrays a nil Shd (ipat 0xFFFF) means "as the table style
                    // shades it", so it leaves any earlier fill alone.
                    if raw && b.get(8..10) == Some(&[0xFF, 0xFF]) {
                        continue;
                    }
                    set(&mut r.shading, (first + i) as u8, shd_rgb(b));
                }
            }
            T_CELL_WIDTH => {
                // Operand: cb (1 byte), itcFirst (1 byte), itcLim (1 byte), ftsWidth (1 byte), wWidth (2 bytes).
                // [MS-DOC] §2.9.290 sprmTCellWidth (0xD635).
                // ftsWidth: 3 = twips (dxa), 2 = percentage (50ths of a percent).
                if let [_, a, b, fts, w0, w1, ..] = prl.operand {
                    if *fts == 3 {
                        let w = (i16::from_le_bytes([*w0, *w1]) as f32 / 20.0).clamp(0.0, 1584.0);
                        for c in *a..(*b).min(MAX_COLS as u8) {
                            set(&mut r.widths, c, w);
                        }
                    } else if *fts == 2 {
                        let pct = (u16::from_le_bytes([*w0, *w1]) as f32 / 50.0).clamp(0.0, 100.0);
                        for c in *a..(*b).min(MAX_COLS as u8) {
                            set(&mut r.width_pcts, c, pct);
                        }
                    }
                }
            }
            T_VERT_ALIGN => {
                if let [_, a, b, va, ..] = prl.operand {
                    let v = match va {
                        1 => VAlign::Center,
                        2 => VAlign::Bottom,
                        _ => VAlign::Top,
                    };
                    for c in *a..(*b).min(MAX_COLS as u8) {
                        set(&mut r.valign, c, v);
                    }
                }
            }
            T_TEXT_FLOW | T_FIT_TEXT => {
                if let [a, b, v, ..] = prl.operand {
                    let (bits, value) = if prl.op == T_FIT_TEXT { (FIT_TEXT, u16::from(*v != 0) * FIT_TEXT) } else { (TEXT_FLOW, u16::from(*v) << 2) };
                    r.change_looks(*a, *b, bits, value);
                }
            }
            T_NO_WRAP | T_HIDE_MARK => {
                if let [_, a, b, v, ..] = prl.operand {
                    let bit = if prl.op == T_NO_WRAP { NO_WRAP } else { HIDE_MARK };
                    r.change_looks(*a, *b, bit, if *v != 0 { bit } else { 0 });
                }
            }
            // One space for the whole table, in twips (`ftsWidth` 3; 0x13 in the same unit).
            T_CELL_SPACING => {
                if let [_, _, _, _, 0x03 | 0x13, w0, w1, ..] = prl.operand {
                    r.spacing = Some(u32::from(u16::from_le_bytes([*w0, *w1]))).filter(|w| (1..=31680).contains(w));
                }
            }
            _ => {}
        }
    }
    r.resize(columns, dxa_left, gap_half);
    r.start_from(tc_flags);
    r.place(padding, dxa_left, gap_half);
    // Distances from the text alone don't make a table float.
    r.float = r.float.filter(|_| floats);
    if r.is_table()
        && let Some(snap) = old_snap
        && let Some(revs) = revs
        && let Some(rev) = prop_rmark.revision(revs)
    {
        r.fmt_rev = Some(rev);
        r.old = Some(snap);
    }
    r
}

/// A finished paragraph plus the bookkeeping the block assembly needs.
pub(crate) struct ParaOut {
    pub(crate) para: Box<Paragraph>,
    /// CP just past the terminating mark.
    pub(crate) end_cp: u32,
    /// Table context from the mark's PAPX; `None` for a paragraph outside a table.
    pub(crate) row: Option<Box<RowInfo>>,
}

/// Tables inside one another, at most; one deeper joins the last.
const MAX_DEPTH: u32 = 16;

/// What a table is put together from: a paragraph, or a table already put together inside a cell.
enum Item {
    Para(Box<ParaOut>),
    Inner(Blocks),
}

/// Group consecutive in-table paragraphs into [`Table`] blocks, the innermost tables first; the
/// rest pass through. A row that never closes ends with the table, so no text is lost.
pub(crate) fn assemble(paras: Vec<ParaOut>) -> Blocks {
    let depth = |p: &ParaOut| p.row.as_ref().map_or(0, |r| r.depth.min(MAX_DEPTH));
    let deepest = paras.iter().map(depth).max().unwrap_or(0);
    let mut items: Vec<Item> = paras.into_iter().map(|p| Item::Para(Box::new(p))).collect();
    for level in (2..=deepest).rev() {
        let mut out = Vec::with_capacity(items.len());
        let mut inner: Vec<Item> = Vec::new();
        for item in items {
            match item {
                Item::Para(p) if depth(&p) < level => {
                    if !inner.is_empty() {
                        out.push(Item::Inner(assemble_level(std::mem::take(&mut inner))));
                    }
                    out.push(Item::Para(p));
                }
                Item::Para(mut p) => {
                    // Inside another table a paragraph mark ends the cell or the row, and its sprms
                    // say so.
                    if let Some(row) = p.row.as_mut() {
                        row.cell_mark = row.inner_cell || row.inner_ttp;
                        row.ttp = row.inner_ttp;
                    }
                    inner.push(Item::Para(p));
                }
                Item::Inner(blocks) => inner.push(Item::Inner(blocks)),
            }
        }
        if !inner.is_empty() {
            out.push(Item::Inner(assemble_level(inner)));
        }
        items = out;
    }
    assemble_level(items)
}

/// A cell's own margins: all four, or the sides that differ from the table's.
fn set_margins(props: &mut CellProps, sides: [Option<f32>; 4]) {
    if sides.iter().all(Option::is_some) {
        props.margins = Some(sides.map(Option::unwrap_or_default));
    } else {
        props.partial_margins = Some(sides);
    }
}

/// Put together the tables of one level, those inside their cells being ready.
fn assemble_level(items: Vec<Item>) -> Blocks {
    let mut out: Blocks = Vec::new();
    let mut rows: Vec<Row> = Vec::new();
    let mut cells: Vec<Cell> = Vec::new();
    let mut cell: Blocks = Vec::new();
    let mut grid: Vec<f32> = Vec::new();
    // Each row's own cell edges, parallel to `rows` (a row without a `sprmTDefTable` has none).
    let mut row_edges: Vec<Vec<f32>> = Vec::new();
    let mut props = TableProps::default();
    let mut tbl_rev: Option<u32> = None;
    let mut old_borders: Option<Option<Borders>> = None;
    let mut old_align: Option<Option<Align>> = None;
    let mut old_indent: Option<Option<f32>> = None;
    let mut open = false;

    /// Close the open cell: its blocks (an empty paragraph when it has none) go onto the row's cells.
    fn flush_cell(cells: &mut Vec<Cell>, cell: &mut Blocks) {
        let mut blocks = std::mem::take(cell);
        if blocks.is_empty() {
            blocks.push(para_block(Paragraph::new()));
        }
        cells.push(Cell { props: CellProps { span: 1, ..Default::default() }, blocks, controls: Default::default() });
    }
    fn apply_cell_props(props: &mut CellProps, i: u8, info: &RowInfo) {
        if let Some((_, m)) = info.vmerge.iter().find(|(k, _)| *k == i) {
            props.vmerge = *m;
        }
        if let Some((_, w)) = info.widths.iter().rfind(|(k, _)| *k == i) {
            props.width = Some(*w);
        }
        if let Some((_, pct)) = info.width_pcts.iter().rfind(|(k, _)| *k == i) {
            props.width_pct = Some(*pct);
        }
        if let Some((_, s)) = info.shading.iter().rfind(|(k, _)| *k == i) {
            props.shading = *s;
        }
        if let Some((_, b)) = info.cell_borders.iter().find(|(k, _)| *k == i) {
            props.borders = Some(*b);
        }
        if let Some((_, v)) = info.valign.iter().rfind(|(k, _)| *k == i) {
            props.valign = Some(*v);
        }
        if let Some((_, look)) = info.looks.iter().find(|(k, _)| *k == i) {
            props.text_direction = match (look & TEXT_FLOW) >> 2 {
                1 | 5 => TextDirection::Down,
                3 => TextDirection::Up,
                _ => TextDirection::Horizontal,
            };
            props.fit_text = (look & FIT_TEXT != 0).then_some(true);
            props.no_wrap = look & NO_WRAP != 0;
            props.hide_mark = look & HIDE_MARK != 0;
        }
        if let Some((_, sides)) = info.paddings.iter().find(|(k, _)| *k == i) {
            set_margins(props, *sides);
        }
    }
    fn row_props_of(info: &RowInfo) -> RowProps {
        RowProps { height: info.height, height_rule: info.height_rule, header: info.header, cant_split: info.cant_split, ..Default::default() }
    }
    fn finalize_table_change(
        props: &mut TableProps,
        tbl_rev: Option<u32>,
        old_borders: Option<Option<Borders>>,
        old_align: Option<Option<Align>>,
        old_indent: Option<Option<f32>>,
    ) {
        if let Some(rev) = tbl_rev {
            let mut old_tp = props.clone();
            old_tp.fmt_change = None;
            if let Some(b) = old_borders {
                old_tp.borders = b;
            }
            if let Some(a) = old_align {
                old_tp.align = a;
            }
            if let Some(ind) = old_indent {
                old_tp.indent = ind;
            }
            props.fmt_change = PropChange::boxed(rev, old_tp);
        }
    }
    fn build_row(mut cells: Vec<Cell>, info: &RowInfo) -> Row {
        // Per-cell overrides first (sprm cell indices count pre-merge cells), then merges.
        for (i, c) in cells.iter_mut().enumerate() {
            let idx = i as u8;
            apply_cell_props(&mut c.props, idx, info);
            if let (Some(rev), Some(old_info)) = (info.fmt_rev, info.old.as_deref()) {
                let mut old_props = CellProps { span: 1, ..Default::default() };
                apply_cell_props(&mut old_props, idx, old_info);
                if let Some(&(a, b)) = old_info.merges.iter().take(MAX_COLS).find(|&&(a, b)| a == idx && b > a) {
                    old_props.span = (u32::from(b - a)).min(63);
                }
                let mut new_compare = c.props.clone();
                if let Some(&(a, b)) = info.merges.iter().take(MAX_COLS).find(|&&(a, b)| a == idx && b > a) {
                    new_compare.span = (u32::from(b - a)).min(63);
                }
                let old_override = old_props.width.is_some();
                let new_override = new_compare.width.is_some();
                let old_resolved = old_props.width.or_else(|| edge_width(&old_info.edges, i));
                let new_resolved = new_compare.width.or_else(|| edge_width(&info.edges, i));
                let width_differs = old_override != new_override || old_resolved != new_resolved;
                if width_differs {
                    old_props.width = old_resolved;
                    if !old_override && !new_override {
                        new_compare.width = new_resolved;
                    }
                }
                if width_differs || old_props != new_compare {
                    c.props.fmt_change = PropChange::boxed(rev, old_props);
                }
            }
            // A cell with no width of its own is as wide as the row's `sprmTDefTable` edges make it,
            // the width Word's own docx export writes on every cell. Without one, a table that asks
            // for no width anywhere is laid out by its content alone and shrinks.
            if c.props.width.is_none() && c.props.width_pct.is_none() {
                c.props.width = edge_width(&info.edges, i);
            }
        }
        // Rightmost merge first: a merge drains only the cells after its first one, so the original
        // indices of the merges to its left stay valid.
        let mut merges: Vec<(u8, u8)> = info.merges.iter().take(MAX_COLS).copied().collect();
        merges.sort_by_key(|m| std::cmp::Reverse(m.0));
        for &(a, b) in &merges {
            let a = a as usize;
            let b = (b as usize).min(cells.len());
            if a < b && b <= cells.len() && b - a > 1 {
                // A merged cell is as wide as the cells it spans together.
                // When one of them has only a percentage width, the row's outer edges give the sum.
                let merged_width =
                    cells.get(a..b).and_then(|s| s.iter().map(|c| c.props.width).sum::<Option<f32>>()).or_else(|| edge_span(&info.edges, a, b));
                let removed: Vec<Cell> = cells.drain(a + 1..b).collect();
                if let Some(first) = cells.get_mut(a) {
                    first.props.span = ((b - a) as u32).min(63);
                    if merged_width.is_some() {
                        first.props.width = merged_width;
                    }
                    for c in removed {
                        first.blocks.extend(c.blocks.into_iter().filter(|x| x.as_para().is_none_or(|p| !p.is_empty())));
                    }
                    if first.blocks.len() > 1 && first.blocks.first().and_then(|x| x.as_para()).is_some_and(Paragraph::is_empty) {
                        first.blocks.remove(0);
                    }
                }
            }
        }
        let mut row_props = row_props_of(info);
        if let (Some(rev), Some(old_info)) = (info.fmt_rev, info.old.as_deref()) {
            let old_rp = row_props_of(old_info);
            if old_rp != row_props {
                row_props.fmt_change = PropChange::boxed(rev, old_rp);
            }
        }
        Row { props: row_props, cells, controls: Default::default() }
    }
    /// Close the open table: the pending cell and row first, then the rows go out as a [`Table`]
    /// block. The rows come with each one's own `sprmTDefTable` edges.
    fn flush_table(
        out: &mut Blocks,
        (rows, row_edges): (&mut Vec<Row>, &mut Vec<Vec<f32>>),
        cells: &mut Vec<Cell>,
        cell: &mut Blocks,
        grid: &[f32],
        props: &TableProps,
    ) {
        if !cells.is_empty() || !cell.is_empty() {
            flush_cell(cells, cell);
            // A stray trailing row (no TTP of its own): size its cells from the grid.
            let mut stray = build_row(std::mem::take(cells), &RowInfo::default());
            for (i, c) in stray.cells.iter_mut().enumerate() {
                if c.props.width.is_none() && c.props.span == 1 {
                    c.props.width = grid.get(i).copied();
                }
            }
            rows.push(stray);
            row_edges.push(Vec::new());
        }
        if rows.is_empty() {
            return;
        }
        for row in rows.iter_mut() {
            let own = row.props.exceptions.as_ref().and_then(|x| x.borders);
            if own == props.borders || props.borders.is_none() && own.is_some_and(|b| !b.any_drawn()) {
                row.props.exceptions = None;
            }
        }
        let aligned = align_rows(rows, row_edges);
        let mut props = props.clone();
        // The indent is the first row's; the grid starts at the row furthest out.
        if let (true, Some(indent), Some(edges)) = (aligned.is_some(), props.indent.as_mut(), row_edges.first()) {
            let first = |e: &Vec<f32>| e.first().copied();
            let out = row_edges.iter().filter_map(first).fold(f32::INFINITY, f32::min);
            *indent += first(edges).map_or(0.0, |own| out - own).clamp(-1584.0, 0.0);
        }
        let mut table = Table { props, grid: aligned.unwrap_or_else(|| grid.to_vec()), rows: std::mem::take(rows), controls: Default::default() };
        // The edges are those of the last layout, autofit included.
        table.mark_laid(|_| true);
        out.push(Arc::new(Block::Table(table)));
        rows.clear();
        row_edges.clear();
    }

    for item in items {
        let p = match item {
            Item::Para(p) => *p,
            Item::Inner(blocks) => {
                open = true;
                cell.extend(blocks);
                continue;
            }
        };
        let Some(info) = p.row else {
            if open {
                finalize_table_change(&mut props, tbl_rev.take(), old_borders.take(), old_align.take(), old_indent.take());
                flush_table(&mut out, (&mut rows, &mut row_edges), &mut cells, &mut cell, &grid, &props);
                grid.clear();
                // Table props are per-table (first row carrying the sprm wins within the
                // table): reset the accumulator so one table's borders, align, indent and
                // cell margins never leak into the next (the repro's first table wrote
                // Word's default 108-twip gap, and every later table — including the
                // change history with its own 40-twip gap — inherited 5.4 pt margins).
                props = TableProps::default();
                open = false;
            }
            out.push(para_block(*p.para));
            continue;
        };
        if !open {
            open = true;
        }
        if grid.is_empty() {
            // Column widths from the table's first `sprmTDefTable`.
            grid = info.edges.windows(2).take(MAX_COLS).map(|w| (w[1] - w[0]).max(0.0)).collect();
        }
        if info.borders.is_some() && props.borders.is_none() {
            props.borders = info.borders;
            if let (Some(rev), Some(old_info)) = (info.fmt_rev, info.old.as_deref())
                && old_info.borders != info.borders
                && *tbl_rev.get_or_insert(rev) == rev
            {
                old_borders.get_or_insert(old_info.borders);
            }
        }
        if info.align.is_some() && props.align.is_none() {
            props.align = info.align;
            if let (Some(rev), Some(old_info)) = (info.fmt_rev, info.old.as_deref())
                && old_info.align != info.align
                && *tbl_rev.get_or_insert(rev) == rev
            {
                old_align.get_or_insert(old_info.align);
            }
        }
        if info.indent.is_some() && props.indent.is_none() {
            props.indent = info.indent;
            if let (Some(rev), Some(old_info)) = (info.fmt_rev, info.old.as_deref())
                && old_info.indent != info.indent
                && *tbl_rev.get_or_insert(rev) == rev
            {
                old_indent.get_or_insert(old_info.indent);
            }
        }
        if info.ttp && props.cell_margins.is_none() {
            props.cell_margins = info.margins;
            props.cell_spacing = info.spacing.map(|width| CellSpacing { width, kind: CellSpacingKind::Dxa });
            props.float = info.float;
            (props.fixed, props.width, props.width_pct) = (!info.autofit, info.table_width, info.table_width_pct);
        }
        if info.cell_mark {
            // A row-end (TTP) mark terminates the row. Word writes rows as N content
            // cells each ended by their own cell mark, followed by an empty row-end mark
            // that carries the row's TDefTable (the 3GPP change history: 8 content marks
            // + an empty TTP whose TDefTable defines itcMac = 8). When that mark ends no
            // content of its own and the TDefTable already has a column per flushed cell,
            // it is a pure row terminator, not the end of a phantom (N+1)th cell — such a
            // cell has no column (width None) and shifts every real cell's span one grid
            // column over. A TTP mark with content, or one short of the TDefTable's
            // columns, still ends a real cell (rows without a TDefTable keep today's
            // shape: the count is unknowable, so the mark always flushes).
            let row_end_only = info.ttp && p.para.text.is_empty() && cell.is_empty() && !info.edges.is_empty() && cells.len() + 1 >= info.edges.len();
            // ...but a row-end mark with no cells before it still makes a (one-cell) row.
            let row_end_only = row_end_only && !cells.is_empty();
            // The mark ends the cell's last paragraph, which stays also when it is empty: a line of
            // its own size below the text, or all an empty cell has.
            if !row_end_only {
                cell.push(para_block(*p.para));
                flush_cell(&mut cells, &mut cell);
            }
            if info.ttp {
                let mut row = build_row(std::mem::take(&mut cells), &info);
                // Word repeats a floating table's place in its paragraphs: they aren't in frames.
                if info.float.is_some() {
                    for c in &mut row.cells {
                        for b in &mut c.blocks {
                            if b.as_para().is_some_and(|p| p.props.frame.is_some())
                                && let Block::Para(p) = Arc::make_mut(b)
                            {
                                p.props.frame = None;
                            }
                        }
                    }
                }
                // A row may have other margins than the table's.
                if let Some(own) = info.margins.filter(|m| props.cell_margins != Some(*m)) {
                    for c in &mut row.cells {
                        if c.props.margins.is_none() {
                            let sides = c.props.partial_margins.take().unwrap_or_default();
                            c.props.margins = Some(std::array::from_fn(|i| sides[i].unwrap_or(own[i])));
                        }
                    }
                }
                // Every row states its borders; `flush_table` keeps those that aren't the table's.
                // A row without any draws none, unless its table style gives them.
                let none = Borders::all(Border::default());
                if let Some(own) = info.borders.or((!info.styled).then_some(none)) {
                    row.props.exceptions = Some(Box::new(TableProps { borders: Some(own), ..Default::default() }));
                }
                rows.push(row);
                row_edges.push(info.edges.clone());
            }
        } else {
            cell.push(para_block(*p.para));
        }
    }
    if open {
        finalize_table_change(&mut props, tbl_rev, old_borders, old_align, old_indent);
        flush_table(&mut out, (&mut rows, &mut row_edges), &mut cells, &mut cell, &grid, &props);
    }
    out
}

/// Apply one of a floating table's sprms. One that says nothing doesn't make the table float.
fn change_float(float: &mut Option<TableFloat>, prl: &Prl) {
    let Some(&first) = prl.operand.first() else { return };
    let value = s16(prl).unwrap_or(i16::from(first));
    if float.is_none() && value == 0 {
        return;
    }
    let float = float.get_or_insert_with(|| TableFloat {
        h_rel: Anchor::Column,
        v_rel: Anchor::Margin,
        x: 0.0,
        y: 0.0,
        h_align: Some(FloatAlign::Start),
        v_align: None,
        dist: [0.0; 4],
        overlap: true,
    });
    let side = |name: &str| match name {
        "center" => FloatAlign::Center,
        "right" | "bottom" => FloatAlign::End,
        "inside" => FloatAlign::Inside,
        "outside" => FloatAlign::Outside,
        _ => FloatAlign::Start,
    };
    let points = (f32::from(value) / 20.0).max(0.0);
    match prl.op {
        T_PC => {
            let rel = |name: &str, text: Anchor| match name {
                "margin" => Anchor::Margin,
                "page" => Anchor::Page,
                _ => text,
            };
            let (across, down) = fmt::anchors(first);
            (float.h_rel, float.v_rel) = (rel(across, Anchor::Column), rel(down, Anchor::Paragraph));
        }
        T_DXA_ABS => match fmt::place_across(value) {
            Ok(x) => (float.x, float.h_align) = (x, None),
            Err(name) => (float.x, float.h_align) = (0.0, Some(side(name))),
        },
        T_DYA_ABS => match fmt::place_down(value) {
            Ok(y) => (float.y, float.v_align) = (y, None),
            Err(name) => (float.y, float.v_align) = (0.0, Some(side(name))),
        },
        T_DXA_FROM_TEXT => float.dist[0] = points,
        T_DYA_FROM_TEXT => float.dist[1] = points,
        T_DXA_FROM_TEXT_RIGHT => float.dist[2] = points,
        T_DYA_FROM_TEXT_BOTTOM => float.dist[3] = points,
        _ => float.overlap = value == 0,
    }
}

/// The cells and the sides (top, left, bottom, right; points) a cell padding operand
/// (`CSSAOperand`) sets: size, first cell, cell after the last, sides, unit, width.
fn cell_padding(operand: &[u8]) -> Option<(std::ops::Range<u8>, [Option<f32>; 4])> {
    let [_, first, lim, sides, unit, a, b, ..] = *operand else { return None };
    let width = match unit {
        0 => 0.0,
        3 => (f32::from(u16::from_le_bytes([a, b])) / 20.0).min(1584.0),
        _ => return None,
    };
    let side = |bit: u8| (sides & bit != 0).then_some(width);
    Some((first..lim.min(MAX_COLS as u8), [side(1), side(2), side(4), side(8)]))
}

/// Set the sides `new` names in `old`.
fn merge_padding(old: &mut [Option<f32>; 4], new: [Option<f32>; 4]) {
    for (o, n) in old.iter_mut().zip(new) {
        *o = n.or(*o);
    }
}

/// Apply a `sprmTInsert`, `sprmTDelete` or `sprmTDxaCol` to a row's column widths (points). Word
/// can store a row as these alone, with no `sprmTDefTable`. At most [`MAX_COLS`] are kept.
fn change_columns(columns: &mut Vec<f32>, prl: &Prl) {
    let [first, second, rest @ ..] = prl.operand else { return };
    let (first, second) = (usize::from(*first), usize::from(*second));
    let width = match rest {
        [a, b, ..] => (f32::from(i16::from_le_bytes([*a, *b])) / 20.0).max(0.0),
        _ => 0.0,
    };
    let lim = second.min(columns.len());
    match prl.op {
        // The first new cell and how many: a first cell past the row's end fills the gap too.
        T_INSERT => {
            let at = first.min(columns.len());
            let count = (first - at + second).min(MAX_COLS.saturating_sub(columns.len()));
            columns.splice(at..at, std::iter::repeat_n(width, count));
        }
        // The others name the first cell and the one after the last.
        T_DELETE if first < lim => drop(columns.drain(first..lim)),
        T_DXA_COL if first < lim => columns[first..lim].fill(width),
        _ => {}
    }
}

/// Cell-edge positions (points) from a `sprmTDefTable` operand: cb u16, itcMac u8, then
/// itcMac+1 twip boundaries followed by the TC80s (skipped). Edges are returned as stored:
/// per-row, in operand order; sorting and capping happen when the table grid is assembled.
fn def_table_edges(operand: &[u8]) -> Vec<f32> {
    let itc = operand.get(2).copied().unwrap_or(0) as usize;
    if itc == 0 {
        return Vec::new();
    }
    // itcMac is a u8, so this allocation stays tiny; the loop stops at the operand's end.
    let mut edges = Vec::with_capacity((itc + 1).min(256));
    for i in 0..=itc {
        match operand.get(3 + i * 2..3 + i * 2 + 2) {
            Some(b) => edges.push(i16::from_le_bytes([b[0], b[1]]) as f32 / 20.0),
            None => break,
        }
    }
    edges
}

/// The width between `sprmTDefTable` edges `a` and `b`, when they give a usable one.
fn edge_span(edges: &[f32], a: usize, b: usize) -> Option<f32> {
    let w = edges.get(b)? - edges.get(a)?;
    (w.is_finite() && w > 0.0).then_some(w)
}

/// The width of cell `i` between its `sprmTDefTable` edges, when they give a usable one.
fn edge_width(edges: &[f32], i: usize) -> Option<f32> {
    edge_span(edges, i, i + 1)
}

/// How far (points) two rows' cell edges may differ and still be the same column boundary: the
/// first that tells each row's own edges apart and leaves a grid of at most [`MAX_COLS`] columns.
const EDGE_TOLS: [f32; 6] = [0.5, 0.15, 0.02, 1.0, 2.0, 4.0];

/// The boundaries of the columns of a grid with every row's edges, those within `tol` of each
/// other as one, and the boundaries each row's edges are. `None` when two of a row are the same.
fn grid_bounds(row_edges: &[Vec<f32>], tol: f32) -> Option<(Vec<f32>, Vec<Vec<usize>>)> {
    let mut all: Vec<f32> = row_edges.iter().flatten().copied().collect();
    all.sort_by(f32::total_cmp);
    let mut bounds: Vec<f32> = Vec::new();
    for e in all {
        if bounds.last().is_none_or(|&l| e - l > tol) {
            bounds.push(e);
        }
    }
    if bounds.len() > MAX_COLS + 1 {
        return None;
    }
    let col_of = |e: f32| bounds.iter().position(|f| (f - e).abs() <= tol);
    let cols_of_row = row_edges.iter().map(|edges| edges.iter().map(|&e| col_of(e)).collect::<Option<Vec<usize>>>());
    let cols_of_row = cols_of_row.collect::<Option<Vec<_>>>()?;
    cols_of_row.iter().all(|cols| cols.windows(2).all(|w| w[0] < w[1])).then_some((bounds, cols_of_row))
}

/// Put what the cells past the row's last edge hold in the last cell that has its place: Word has
/// no columns for them, and they are empty but for text that a damaged row would lose.
fn join_cells_past_the_edge(row: &mut Row, edges: &[f32]) {
    let mut columns = 0;
    let fitting = row.cells.iter().take_while(|c| {
        columns += c.props.span.max(1) as usize;
        columns < edges.len()
    });
    let fitting = fitting.count();
    if fitting == 0 || fitting == row.cells.len() {
        return;
    }
    let rest = row.cells.split_off(fitting);
    let text = rest.into_iter().filter(|c| !c.blocks.iter().all(is_empty)).flat_map(|c| c.blocks);
    if let Some(last) = row.cells.last_mut() {
        last.blocks.extend(text);
    }
}

/// Join the cells that have no width with the next one that has: Word shows their text there.
fn join_cells_without_width(row: &mut Row, edges: &mut Vec<f32>) {
    if row.cells.len() + 1 != edges.len() || row.cells.iter().any(|c| c.props.span > 1) {
        return;
    }
    let mut at = 0;
    while at + 1 < row.cells.len() {
        if edges.get(at + 1) > edges.get(at) {
            at += 1;
            continue;
        }
        edges.remove(at);
        let joined = row.cells.remove(at).blocks;
        if joined.iter().all(is_empty) {
            continue;
        }
        if let Some(next) = row.cells.get_mut(at) {
            let own = std::mem::replace(&mut next.blocks, joined);
            if !own.iter().all(is_empty) {
                next.blocks.extend(own);
            }
        }
    }
}

fn is_empty(b: &Arc<Block>) -> bool {
    b.as_para().is_some_and(|p| p.text.trim().is_empty() && p.objects.is_empty())
}

/// A row of a .doc table carries its own cell edges, while the model's rows share one grid. The
/// grid is every row's edges together (two wide cells under a row of four narrow ones, or rows
/// whose edges only partly coincide), and each cell spans the grid columns its own edges cover.
/// `None` when the rows agree (the first row's grid then stands), or when a row has no usable edges
/// or its cells can't be mapped onto the grid: the grid and spans then stay as they were.
fn align_rows(rows: &mut [Row], row_edges: &[Vec<f32>]) -> Option<Vec<f32>> {
    if rows.is_empty() || rows.len() != row_edges.len() {
        return None;
    }
    if row_edges.iter().any(|e| e.len() < 2 || e.iter().any(|x| !x.is_finite()) || e.windows(2).any(|w| w[0] > w[1])) {
        return None;
    }
    let mut row_edges = row_edges.to_vec();
    for (row, edges) in rows.iter_mut().zip(&mut row_edges) {
        join_cells_without_width(row, edges);
    }
    let (bounds, cols_of_row) = EDGE_TOLS.iter().find_map(|&tol| grid_bounds(&row_edges, tol))?;
    for (row, edges) in rows.iter_mut().zip(&row_edges) {
        join_cells_past_the_edge(row, edges);
    }
    if cols_of_row.iter().all(|c| c.len() == bounds.len()) {
        return None;
    }
    // Work out every row's spans before changing any, so a row that can't be mapped leaves all as they were.
    let mut plans: Vec<(Vec<u32>, u32, u32)> = Vec::with_capacity(rows.len());
    for (row, cols) in rows.iter().zip(&cols_of_row) {
        let mut at = 0usize;
        let mut spans = Vec::with_capacity(row.cells.len());
        for c in &row.cells {
            let span = c.props.span.max(1) as usize;
            let (Some(&l), Some(&r)) = (cols.get(at), cols.get(at + span)) else { return None };
            spans.push(((r - l) as u32).min(63));
            at += span;
        }
        let first = cols.first().copied().unwrap_or(0);
        let last = cols.get(at).copied().unwrap_or(first);
        plans.push((spans, first as u32, (bounds.len() - 1).saturating_sub(last) as u32));
    }
    for (row, (spans, before, after)) in rows.iter_mut().zip(plans) {
        for (c, s) in row.cells.iter_mut().zip(spans) {
            c.props.span = s;
        }
        row.props.grid_before = before;
        row.props.grid_after = after;
    }
    Some(bounds.windows(2).map(|w| w[1] - w[0]).collect())
}

/// What one cell's `TC80` in a `sprmTDefTable` says about its vertical merge and alignment.
struct TcFlags {
    cell: u8,
    vmerge: Option<VMerge>,
    valign: Option<VAlign>,
    look: u16,
}

/// The bits of a `TCGRF` that turn a cell's text, fit it in, keep it in one line and hide its mark.
const LOOK_BITS: u16 = TEXT_FLOW | FIT_TEXT | NO_WRAP | HIDE_MARK;
const TEXT_FLOW: u16 = 7 << 2;
const FIT_TEXT: u16 = 1 << 12;
const NO_WRAP: u16 = 1 << 13;
const HIDE_MARK: u16 = 1 << 14;

/// Bytes in one `TC80`: `TCGRF` (u16), `wWidth` (u16), then four `Brc80MayBeNil`s.
const TC80_LEN: usize = 20;

/// The vertical merge and alignment in the `TCGRF` of each `TC80` that follows the edges of a
/// `sprmTDefTable` operand ([MS-DOC] `TC80`, `TCGRF`): bits 5-6 are `vertMerge` (1 = continues
/// the merge from the cell above, 3 = starts one) and bits 7-8 `vertAlign` (1 = centre,
/// 2 = bottom). Current Word (checked with Microsoft 365) writes a cell's vertical merge and alignment only here,
/// with no `sprmTVertMerge` or `sprmTVertAlign`. A top-aligned or unmerged cell gives `None`,
/// as do cells whose TC80 the operand does not hold (Word may write fewer TC80s than cells;
/// the Word 6.0/95 translation writes none).
fn def_table_cell_flags(operand: &[u8]) -> Vec<TcFlags> {
    let itc = operand.get(2).copied().unwrap_or(0) as usize;
    // cb (2 bytes), itcMac (1), then itcMac + 1 edges of 2 bytes each.
    let first = 3 + (itc + 1) * 2;
    let mut out = Vec::new();
    for i in 0..itc.min(MAX_COLS) {
        let at = first + i * TC80_LEN;
        // Only a complete TC80 counts: a cut-off one is the end of the array.
        let Some(&[lo, hi, ..]) = operand.get(at..at + TC80_LEN) else { break };
        let rgf = u16::from_le_bytes([lo, hi]);
        let vmerge = match (rgf >> 5) & 3 {
            3 => Some(VMerge::Restart),
            1 => Some(VMerge::Continue),
            _ => None,
        };
        let valign = match (rgf >> 7) & 3 {
            1 => Some(VAlign::Center),
            2 => Some(VAlign::Bottom),
            _ => None,
        };
        let look = rgf & LOOK_BITS;
        if vmerge.is_some() || valign.is_some() || look != 0 {
            out.push(TcFlags { cell: i as u8, vmerge, valign, look });
        }
    }
    out
}

/// Table borders from `sprmTTableBorders80`: cb (0x18) then six Brc80s in the order top,
/// left, bottom, right, inside-horizontal, inside-vertical, read as paragraph borders are.
fn table_borders(operand: &[u8]) -> Option<Borders> {
    let b = |i: usize| operand.get(1 + i * 4..1 + i * 4 + 4).and_then(fmt::brc80);
    Some(Borders { top: b(0), left: b(1), bottom: b(2), right: b(3), between: b(4), inside_v: b(5) })
}

/// Table borders from `sprmTTableBorders`: cb (0x30) then the same six as `Brc`s.
fn table_borders_full(operand: &[u8]) -> Option<Borders> {
    let sides = operand.get(1..49)?.as_chunks::<8>().0;
    let b = |i: usize| sides.get(i).map(fmt::brc_full);
    Some(Borders { top: b(0), left: b(1), bottom: b(2), right: b(3), between: b(4), inside_v: b(5) })
}

/// The top, left, bottom or right border of `b`, in the order DOC files name them.
fn border_side(b: &mut Borders, side: usize) -> Option<&mut Border> {
    match side {
        0 => b.top.as_mut(),
        1 => b.left.as_mut(),
        2 => b.bottom.as_mut(),
        _ => b.right.as_mut(),
    }
}

/// The borders in the `TC80`s of a `sprmTDefTable` operand, top, left, bottom and right
/// (`Brc80MayBeNil`, [MS-DOC] §2.9.18). A side with no border type takes the table's border, and
/// one with all its bits set draws none; cells that take all four from the table are left out.
fn def_table_cell_borders(operand: &[u8]) -> Vec<(u8, Borders)> {
    let itc = usize::from(operand.get(2).copied().unwrap_or(0));
    let cells = operand.get(3 + (itc + 1) * 2..).unwrap_or(&[]).as_chunks::<TC80_LEN>().0;
    let mut out = Vec::new();
    for (i, tc) in cells.iter().take(itc.min(MAX_COLS)).enumerate() {
        let b = |side: usize| tc.get(4 + side * 4..8 + side * 4).filter(|b| b.get(1) != Some(&0)).and_then(fmt::brc80);
        let own = Borders { top: b(0), left: b(1), bottom: b(2), right: b(3), between: None, inside_v: None };
        if own != Borders::default() {
            out.push((i as u8, own));
        }
    }
    out
}

/// Apply `sprmTSetBrc80` or `sprmTSetBrc`: cb, the first cell and the one after the last, the
/// sides (1 top, 2 left, 4 bottom, 8 right), and their border.
fn set_cell_borders(cells: &mut Vec<(u8, Borders)>, prl: &Prl) {
    let [_, first, lim, sides, brc @ ..] = prl.operand else { return };
    let border = if prl.op == T_SET_BRC { brc.first_chunk::<8>().map(fmt::brc_full) } else { fmt::brc80(brc) };
    let Some(border) = border else { return };
    for c in *first..(*lim).min(MAX_COLS as u8) {
        let mut own = cells.iter().find(|(k, _)| *k == c).map_or_else(Borders::default, |(_, b)| *b);
        for (bit, slot) in [(1, &mut own.top), (2, &mut own.left), (4, &mut own.bottom), (8, &mut own.right)] {
            if sides & bit != 0 {
                *slot = Some(border);
            }
        }
        set(cells, c, own);
    }
}

fn u16_of(p: &Prl) -> Option<u16> {
    match p.operand {
        [b0, b1, ..] => Some(u16::from_le_bytes([*b0, *b1])),
        _ => None,
    }
}

fn s16(p: &Prl) -> Option<i16> {
    u16_of(p).map(|v| v as i16)
}

fn i32_of(p: &Prl) -> Option<i32> {
    match p.operand {
        [b0, b1, b2, b3, ..] => Some(i32::from_le_bytes([*b0, *b1, *b2, *b3])),
        _ => None,
    }
}

#[cfg(test)]
mod align_tests {
    use super::*;

    /// `n` two-cell rows, each with its own middle edge, `step` points apart.
    fn rows(n: usize, step: f32) -> (Vec<Row>, Vec<Vec<f32>>) {
        let cell = || Cell { props: CellProps { span: 1, ..Default::default() }, blocks: Vec::new(), controls: Default::default() };
        let rows = (0..n).map(|_| Row { props: Default::default(), cells: vec![cell(), cell()], controls: Default::default() }).collect();
        let edges = (0..n).map(|i| vec![0.0, 10.0 + step * i as f32, 600.0]).collect();
        (rows, edges)
    }

    /// Rows with different edges share a grid of every edge together, which `MAX_COLS` bounds: past it
    /// the grid and every row's spans stay as they were.
    #[test]
    fn a_grid_wider_than_the_column_cap_is_declined() {
        let (mut within, edges) = rows(20, 2.0);
        assert_eq!(align_rows(&mut within, &edges).map(|g| g.len()), Some(21), "20 middle edges and the two outer ones: 21 columns");
        let (mut too_wide, edges) = rows(MAX_COLS, 8.0);
        assert!(align_rows(&mut too_wide, &edges).is_none());
        assert!(too_wide.iter().all(|r| r.cells.iter().all(|c| c.props.span == 1) && r.props.grid_before == 0 && r.props.grid_after == 0));
    }
    /// Edges a few points apart are one boundary when the grid would otherwise have too many.
    #[test]
    fn close_edges_join_to_keep_a_grid_within_the_cap() {
        let (mut close, edges) = rows(MAX_COLS, 2.0);
        let grid = align_rows(&mut close, &edges).expect("a shared grid");
        assert!(grid.len() <= MAX_COLS);
        assert!(close.iter().all(|r| r.cells.iter().map(|c| c.props.span).sum::<u32>() as usize == grid.len()));
    }

    /// A cell past the row's last edge goes, and what it holds stays in the last cell; the other
    /// rows keep their columns. A cell without a width joins the next.
    #[test]
    fn damaged_rows_leave_the_table_aligned() {
        let (mut t, mut edges) = rows(3, 50.0);
        let mut extra = t[1].cells[0].clone();
        extra.blocks = vec![Arc::new(Block::Para(Paragraph::with_text("kept", Default::default())))];
        t[1].cells.push(extra);
        edges[2] = vec![0.0, 0.0, 600.0];
        t[2].cells[0].blocks = t[1].cells[2].blocks.clone();
        let grid = align_rows(&mut t, &edges).expect("a shared grid");
        assert_eq!(t.iter().map(|r| r.cells.len()).collect::<Vec<_>>(), [2, 2, 1]);
        assert!(t.iter().all(|r| r.cells.iter().map(|c| c.props.span).sum::<u32>() as usize == grid.len()));
        for cell in [&t[1].cells[1], &t[2].cells[0]] {
            assert_eq!(cell.blocks.iter().filter_map(|b| b.as_para()).map(|p| p.text.as_str()).collect::<Vec<_>>(), ["kept"]);
        }
    }
}
