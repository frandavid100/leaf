//! Sprms → model properties, and style-chain resolution.

use craft_wordmodel::Rgb;
use craft_wordmodel::props::{
    Align, Border, BorderStyle, Borders, CharProps, Highlight, LineSpacing, NumRef, ParaProps, TabAlign, TabLeader, TabStop, TextAlignment, TextColor, TextFrame,
    Underline, VertAlign,
};
use craft_wordmodel::styles::{Style, StyleKind, StyleSheet};

use crate::sprm::{self, Prl, Toggle};

// Character sprms ([MS-DOC] §2.6.1).
const C_BOLD: u16 = 0x0835;
const C_ITALIC: u16 = 0x0836;
const C_STRIKE: u16 = 0x0837;
const C_SMALL_CAPS: u16 = 0x083A;
const C_CAPS: u16 = 0x083B;
const C_HIDDEN: u16 = 0x083C; // sprmCFVanish
const C_KUL: u16 = 0x2A3E; // underline style (Kul)
const C_ICO: u16 = 0x2A42; // palette colour
const C_CR: u16 = 0x6870; // explicit COLORREF
const C_HPS: u16 = 0x4A43; // half-points
const C_HPS_POS: u16 = 0x4845; // raised/lowered by half-points (exact position)
const C_ISS: u16 = 0x2A48; // sprmCIss: 0 baseline, 1 superscript, 2 subscript
const C_DXA_SPACE: u16 = 0x8840; // character spacing, an XAS in twips
const C_CHAR_SCALE: u16 = 0x4852; // horizontal scale, percent
const C_HPS_KERN: u16 = 0x484B; // kerning threshold, half-points; 0 = no kerning
const C_FTC0: u16 = 0x4A4F; // font index (ASCII)
const C_FTC1: u16 = 0x4A50; // East Asian font index (sprmCRgFtc1)
const C_FTC_BI: u16 = 0x4A5E; // complex-script font index (sprmCFtcBi)
const C_HIGHLIGHT: u16 = 0x2A0C;
const C_EMBOSS: u16 = 0x0858;
const C_OUTLINE: u16 = 0x0838;
const C_SHADOW: u16 = 0x0839;
const C_IMPRINT: u16 = 0x0854;
const C_RTL: u16 = 0x085A;
const C_BOLD_BI: u16 = 0x085C;
const C_ITALIC_BI: u16 = 0x085D;
const C_NO_PROOF: u16 = 0x0875;
const C_COMPLEX: u16 = 0x0882;
const C_DSTRIKE: u16 = 0x2A53;
const C_HPS_BI: u16 = 0x4A61;
const C_CV_UL: u16 = 0x6877; // underline colour
// Languages, as Windows names them: of the text, of its East Asian and of its complex-script part.
const C_LID0_80: u16 = 0x486D;
const C_LID1_80: u16 = 0x486E;
const C_LID0: u16 = 0x4873;
const C_LID1: u16 = 0x4874;
const C_LID_BI: u16 = 0x485F;
// Background and border, by palette and exact.
const C_SHD_80: u16 = 0x4866;
const C_SHD: u16 = 0xCA71;
const C_BRC_80: u16 = 0x6865;
const C_BRC: u16 = 0xCA72;
const C_ISTD: u16 = 0x4A30; // character style

// Paragraph sprms ([MS-DOC] §2.6.2).
const P_JC: u16 = 0x2461;
const P_JC80: u16 = 0x2403;
const P_DXA_LEFT: u16 = 0x845E;
const P_DXA_LEFT80: u16 = 0x840F;
const P_DXA_RIGHT: u16 = 0x845D;
const P_DXA_RIGHT80: u16 = 0x840E;
const P_DXA_FIRST: u16 = 0x8460; // sprmPDxaLeft1
const P_DXA_FIRST80: u16 = 0x8411; // sprmPDxaLeft1_80
// Indents in hundredths of a character (sprmPDxcRight, sprmPDxcLeft, sprmPDxcLeft1).
const P_DXC_RIGHT: u16 = 0x4455;
const P_DXC_LEFT: u16 = 0x4456;
const P_DXC_FIRST: u16 = 0x4457;
const P_DYA_BEFORE: u16 = 0xA413;
const P_DYA_AFTER: u16 = 0xA414;
const P_DYA_LINE: u16 = 0x6412;
const P_KEEP: u16 = 0x2405; // keep lines together
const P_KEEP_FOLLOW: u16 = 0x2406; // keep with next
const P_PAGE_BREAK_BEFORE: u16 = 0x2407;
/// The automatic space of web pages, before and after.
const P_BEFORE_AUTO: u16 = 0x245B;
const P_AFTER_AUTO: u16 = 0x245C;
/// No space between paragraphs of the same style.
const P_CONTEXTUAL_SPACING: u16 = 0x246D;
const P_WIDOW_CONTROL: u16 = 0x2431;
const P_NO_LINE_NUMB: u16 = 0x240C;
const P_NO_AUTO_HYPH: u16 = 0x242A;
const P_BIDI: u16 = 0x2441;
const P_MIRROR_INDENTS: u16 = 0x2470;
const P_SHD_80: u16 = 0x442D;
const P_SHD: u16 = 0xC64D;
// A text frame: what its place is measured from, its place, its size, its wrapping and how far
// the text stays.
const P_PC: u16 = 0x261B;
const P_DXA_ABS: u16 = 0x8418;
const P_DYA_ABS: u16 = 0x8419;
const P_DXA_WIDTH: u16 = 0x841A;
const P_W_HEIGHT_ABS: u16 = 0x442B;
const P_WR: u16 = 0x2423;
const P_DXA_FROM_TEXT: u16 = 0x842F;
const P_DYA_FROM_TEXT: u16 = 0x842E;
const P_OUTLVL: u16 = 0x2640;
// Paragraph borders ([MS-DOC] §2.6.2). The 80 forms carry a Brc80 (palette colour), the
// newer ones a BrcOperand: cb(1) + Brc(8, with a full COLORREF).
const P_BRC_TOP80: u16 = 0x6424;
const P_BRC_LEFT80: u16 = 0x6425;
const P_BRC_BOTTOM80: u16 = 0x6426;
const P_BRC_RIGHT80: u16 = 0x6427;
const P_BRC_BETWEEN80: u16 = 0x6428;
const P_BRC_TOP: u16 = 0xC64E;
const P_BRC_LEFT: u16 = 0xC64F;
const P_BRC_BOTTOM: u16 = 0xC650;
const P_BRC_RIGHT: u16 = 0xC651;
const P_BRC_BETWEEN: u16 = 0xC652;

/// Word's 16-colour `Ico` palette ([MS-DOC] §2.9.135), 0 = automatic.
const ICO: [Rgb; 17] = [
    Rgb(0, 0, 0),
    Rgb(0, 0, 0),
    Rgb(0, 0, 255),
    Rgb(0, 255, 255),
    Rgb(0, 255, 0),
    Rgb(255, 0, 255),
    Rgb(255, 0, 0),
    Rgb(255, 255, 0),
    Rgb(255, 255, 255),
    Rgb(0, 0, 128),
    Rgb(0, 128, 128),
    Rgb(0, 128, 0),
    Rgb(128, 0, 128),
    Rgb(128, 0, 0),
    Rgb(128, 128, 0),
    Rgb(128, 128, 128),
    Rgb(192, 192, 192),
];

/// The highlight of each `Ico`, which `sprmCHighlight` takes ([MS-DOC] §2.6.1): the order of [`ICO`],
/// not that of Word's highlighter menu.
pub(crate) const HL: [Highlight; 17] = [
    Highlight::None,
    Highlight::Black,
    Highlight::Blue,
    Highlight::Turquoise,
    Highlight::BrightGreen,
    Highlight::Pink,
    Highlight::Red,
    Highlight::Yellow,
    Highlight::White,
    Highlight::DarkBlue,
    Highlight::Teal,
    Highlight::Green,
    Highlight::Violet,
    Highlight::DarkRed,
    Highlight::DarkYellow,
    Highlight::Gray50,
    Highlight::Gray25,
];

/// The `Ico` palette colour (0 = automatic → `None`).
pub(crate) fn ico(i: u8) -> Option<Rgb> {
    if i == 0 {
        return None;
    }
    ICO.get(i as usize).copied()
}

/// The model border style a `brcType` stands for ([MS-DOC] §2.9.22 BrcType; 0x02, thick, is in
/// the BRC of Microsoft's Word 97-2007 specification); 0x0B-0x13 are the thin/thick compound
/// lines. Types the model doesn't carry (3-D, inset/outset, art borders) draw as single lines.
fn brc_style(t: u8) -> BorderStyle {
    match t {
        0x00 => BorderStyle::None,
        0x02 => BorderStyle::Thick,
        0x03 => BorderStyle::Double,
        0x06 => BorderStyle::Dotted,
        0x07 | 0x16 => BorderStyle::Dashed,
        0x08 | 0x09 => BorderStyle::DotDash,
        0x0A => BorderStyle::Triple,
        0x0B => BorderStyle::ThinThickSmallGap,
        0x0C => BorderStyle::ThickThinSmallGap,
        0x0D => BorderStyle::ThinThickThinSmallGap,
        0x0E => BorderStyle::ThinThickMediumGap,
        0x0F => BorderStyle::ThickThinMediumGap,
        0x10 => BorderStyle::ThinThickThinMediumGap,
        0x11 => BorderStyle::ThinThickLargeGap,
        0x12 => BorderStyle::ThickThinLargeGap,
        0x13 => BorderStyle::ThinThickThinLargeGap,
        0x14 | 0x15 => BorderStyle::Wave,
        _ => BorderStyle::Single,
    }
}

/// The border width in points: `dptLineWidth` in 1/8-point steps from 2 to 96, as DOCX `w:sz`
/// reads (1-point steps for page borders, which never reach a paragraph property).
fn brc_width(t: u8, dpt: u8) -> f32 {
    if t >= 0x40 { f32::from(dpt) } else { (f32::from(dpt.max(2)) / 8.0).min(12.0) }
}

/// One border from a Brc80 operand ([MS-DOC] §2.9.18). All bits set means "no border"; a
/// truncated operand is ignored.
pub(crate) fn brc80(op: &[u8]) -> Option<Border> {
    let [dpt, ty, ico_index, tail, ..] = op else { return None };
    if *ty == 0xFF {
        return Some(Border::default());
    }
    Some(Border { style: brc_style(*ty), width: brc_width(*ty, *dpt), color: ico(*ico_index), space: f32::from(tail & 0x1F) })
}

/// One border from a `BrcOperand` ([MS-DOC] §2.9.21): cb(1, MUST be 8) + Brc(8).
pub(crate) fn brc(op: &[u8]) -> Option<Border> {
    if op.first() != Some(&8) {
        return None;
    }
    op.get(1..)?.first_chunk().map(brc_full)
}

/// One border from a `Brc` ([MS-DOC] §2.9.16): `COLORREF`, width, type and space. A type
/// with all its bits set means "no border": Word may clear some of the `NilBrc`'s other bits.
pub(crate) fn brc_full(b: &[u8; 8]) -> Border {
    let [red, green, blue, auto, width, kind, tail, _] = *b;
    if kind == 0xFF {
        return Border::default();
    }
    // `cvAuto` is 0xFF000000; some writers leave the colour at zero instead.
    let color = (auto == 0 && [red, green, blue] != [0; 3]).then_some(Rgb(red, green, blue));
    Border { style: brc_style(kind), width: brc_width(kind, width), color, space: f32::from(tail & 0x1F) }
}

/// Whether a border operand of either form says that its box casts a shadow (`fShadow`);
/// nothing for a side with no border.
pub(crate) fn brc_shadow(op: &[u8]) -> Option<bool> {
    let (kind, tail) = match op {
        [_, kind, _, tail] => (*kind, *tail),
        [8, _, _, _, _, _, kind, tail, ..] => (*kind, *tail),
        _ => return None,
    };
    (!matches!(kind, 0 | 0xFF)).then_some(tail & 0x20 != 0)
}

/// Put a decoded border on the side its sprm names (`between` = the border between this
/// paragraph and the next).
fn set_border(p: &mut ParaProps, op: u16, b: Border, shadow: Option<bool>) {
    let borders = p.borders.get_or_insert_with(Borders::default);
    let slot = match op {
        P_BRC_TOP80 | P_BRC_TOP => &mut borders.top,
        P_BRC_LEFT80 | P_BRC_LEFT => &mut borders.left,
        P_BRC_BOTTOM80 | P_BRC_BOTTOM => &mut borders.bottom,
        P_BRC_RIGHT80 | P_BRC_RIGHT => &mut borders.right,
        _ => &mut borders.between,
    };
    *slot = Some(b);
    p.box_shadow = shadow.or(p.box_shadow);
}

fn u16_of(p: &Prl) -> Option<u16> {
    match p.operand {
        [b0, b1, ..] => Some(u16::from_le_bytes([*b0, *b1])),
        _ => None,
    }
}

fn s16_of(p: &Prl) -> Option<i16> {
    u16_of(p).map(|v| v as i16)
}

/// A paragraph's yes or no: off is an answer too, against a style that says on.
fn flag(p: &Prl) -> Option<bool> {
    p.operand.first().map(|v| *v != 0)
}

fn set(props: &mut Option<bool>, t: Toggle, base: bool) {
    *props = Some(match t {
        Toggle::On => true,
        Toggle::Off => false,
        Toggle::Invert => !base,
        Toggle::Keep => return,
    });
}

/// Apply a character-property sprm. `base` carries the style-inherited values so toggle
/// operands can invert them; `fonts` maps sprmCRgFtc0 indices to names.
pub(crate) fn apply_char(p: &mut CharProps, prl: &Prl, base: &CharProps, fonts: &[String]) {
    let op = prl.op;
    match op {
        C_BOLD => set(&mut p.bold, sprm::toggle(prl), base.bold.unwrap_or(false)),
        C_ITALIC => set(&mut p.italic, sprm::toggle(prl), base.italic.unwrap_or(false)),
        C_STRIKE => set(&mut p.strike, sprm::toggle(prl), base.strike.unwrap_or(false)),
        C_SMALL_CAPS => set(&mut p.small_caps, sprm::toggle(prl), base.small_caps.unwrap_or(false)),
        C_CAPS => set(&mut p.caps, sprm::toggle(prl), base.caps.unwrap_or(false)),
        C_HIDDEN => set(&mut p.hidden, sprm::toggle(prl), base.hidden.unwrap_or(false)),
        C_KUL => {
            p.underline = match prl.operand.first().copied().unwrap_or(0) {
                0x00 => Some(Underline::None),
                0x01 => Some(Underline::Single),
                0x02 => Some(Underline::Words),
                0x03 => Some(Underline::Double),
                0x04 => Some(Underline::Dotted),
                0x06 => Some(Underline::Thick),
                0x07 => Some(Underline::Dash),
                0x09 => Some(Underline::DotDash),
                0x0A => Some(Underline::DotDotDash),
                0x0B => Some(Underline::Wave),
                0x14 => Some(Underline::Dotted),
                0x17 | 0x37 => Some(Underline::DashHeavy),
                0x18 | 0x27 => Some(Underline::Dash),
                0x19 => Some(Underline::DotDash),
                0x1A => Some(Underline::DotDotDash),
                0x1B => Some(Underline::Wave),
                0x2B => Some(Underline::DoubleWave),
                _ => Some(Underline::Single),
            };
        }
        C_ICO => {
            if let Some(rgb) = ICO.get(prl.operand.first().copied().unwrap_or(0) as usize) {
                p.color = Some(if rgb == &Rgb::BLACK && prl.operand.first() == Some(&0) { TextColor::Auto } else { TextColor::Rgb(*rgb) });
            }
        }
        C_CR => {
            // COLORREF 0x00BBGGRR, stored little-endian: operand bytes are R, G, B.
            if let [r, g, b, ..] = prl.operand
                && let (r, g, b) = (*r, *g, *b)
            {
                p.color = Some(TextColor::Rgb(Rgb(r, g, b)));
            }
        }
        C_HPS => {
            if let Some(hps) = u16_of(prl) {
                p.size = Some((hps as f32 / 2.0).clamp(1.0, 1638.0));
            }
        }
        C_HPS_POS => {
            // An exact raise or lower in half-points: the run's `w:position`, not a
            // superscript — which would lose the amount (#7132). Superscript and subscript
            // come from `iss` below.
            if let Some(pos) = s16_of(prl) {
                p.position = Some((f32::from(pos) / 2.0).clamp(-1584.0, 1584.0));
            }
        }
        C_ISS => match prl.operand.first().copied() {
            Some(1) => p.vert_align = Some(VertAlign::Superscript),
            Some(2) => p.vert_align = Some(VertAlign::Subscript),
            Some(_) => p.vert_align = Some(VertAlign::Baseline),
            None => {}
        },
        C_DXA_SPACE => {
            if let Some(tw) = s16_of(prl).filter(|tw| (-31_680..=31_680).contains(tw)) {
                p.spacing = Some(tw as f32 / 20.0);
            }
        }
        C_CHAR_SCALE => {
            if let Some(pct) = u16_of(prl).filter(|pct| (1..=600).contains(pct)) {
                p.scale = Some(pct as f32);
            }
        }
        C_HPS_KERN => {
            if let Some(hps) = s16_of(prl).filter(|hps| (0..=3276).contains(hps)) {
                p.kern = Some(hps as f32 / 2.0);
            }
        }
        C_FTC0 => {
            if let Some(name) = u16_of(prl).and_then(|i| fonts.get(i as usize)) {
                p.font = Some(name.clone());
            }
        }
        C_FTC1 => {
            if let Some(name) = u16_of(prl).and_then(|i| fonts.get(i as usize)) {
                p.font_ea = Some(name.clone());
            }
        }
        C_FTC_BI => {
            if let Some(name) = u16_of(prl).and_then(|i| fonts.get(i as usize)) {
                p.font_cs = Some(name.clone());
            }
        }
        C_HIGHLIGHT => {
            if let Some(h) = HL.get(prl.operand.first().copied().unwrap_or(0) as usize) {
                p.highlight = Some(*h);
            }
        }
        C_EMBOSS => set(&mut p.emboss, sprm::toggle(prl), base.emboss.unwrap_or(false)),
        C_OUTLINE => set(&mut p.outline, sprm::toggle(prl), base.outline.unwrap_or(false)),
        C_SHADOW => set(&mut p.shadow, sprm::toggle(prl), base.shadow.unwrap_or(false)),
        C_IMPRINT => set(&mut p.engrave, sprm::toggle(prl), base.engrave.unwrap_or(false)),
        C_BOLD_BI => set(&mut p.bold_cs, sprm::toggle(prl), base.bold_cs.unwrap_or(false)),
        C_ITALIC_BI => set(&mut p.italic_cs, sprm::toggle(prl), base.italic_cs.unwrap_or(false)),
        C_NO_PROOF => p.no_proof = flag(prl).or(p.no_proof),
        C_RTL => p.rtl = flag(prl).or(p.rtl),
        C_COMPLEX => p.cs = flag(prl).or(p.cs),
        C_DSTRIKE => p.double_strike = flag(prl).or(p.double_strike),
        C_HPS_BI => {
            if let Some(hps) = u16_of(prl) {
                p.size_cs = Some((f32::from(hps) / 2.0).clamp(1.0, 1638.0));
            }
        }
        C_CV_UL => {
            if let [r, g, b, auto, ..] = *prl.operand {
                p.underline_color = (auto != 0xFF).then_some(Rgb(r, g, b));
            }
        }
        // Word writes "no language" (0x0400) in the older sprm of text it does not proof.
        C_LID0_80 | C_LID0 => p.lang = language(prl).or(p.lang.take()),
        C_LID1_80 | C_LID1 => p.lang_ea = language(prl).or(p.lang_ea.take()),
        C_LID_BI => p.lang_bidi = language(prl).or(p.lang_bidi.take()),
        C_SHD_80 => (p.shading, p.no_shading) = said(shd80_rgb(prl.operand)),
        C_SHD => (p.shading, p.no_shading) = said(prl.operand.get(1..).and_then(shd_rgb)),
        C_BRC_80 => p.border = brc80(prl.operand).filter(|b| b.style != BorderStyle::None),
        C_BRC => p.border = brc(prl.operand).filter(|b| b.style != BorderStyle::None),
        C_ISTD => {} // resolved separately through the style table
        _ => {}
    }
}

/// Custom tab stops from `sprmPChgTabsPapx` / `sprmPChgTabs` ([MS-DOC] PChgTabsPapxOperand,
/// PChgTabsOperand): the stops removed become `Clear` stops (they hide inherited ones) and the
/// stops added carry their alignment and leader (TBD: jc in bits 0–2, tlc in bits 3–5).
fn change_tabs(p: &mut ParaProps, prl: &Prl) {
    let op = prl.operand;
    let i16_at = |i: usize| op.get(i..i + 2).map(|b| f32::from(i16::from_le_bytes([b[0], b[1]])) / 20.0);
    // Both operands start with cb; sprmPChgTabs's removals also carry a "close" distance each.
    let close = prl.op == sprm::P_CHG_TABS;
    let mut at = 1;
    let Some(&del) = op.get(at) else { return };
    let del = usize::from(del.min(64));
    at += 1;
    let mut removed = Vec::with_capacity(del);
    for k in 0..del {
        if let Some(x) = i16_at(at + 2 * k) {
            removed.push(x);
        }
    }
    at += 2 * del * if close { 2 } else { 1 };
    let Some(&add) = op.get(at) else { return };
    let add = usize::from(add.min(64));
    at += 1;
    let mut tabs = p.tabs.take().unwrap_or_default();
    // Removed within 25 twips (1.25 pt), as the format says.
    tabs.retain(|t| !removed.iter().any(|x| (t.pos - x).abs() <= 1.25));
    for x in removed {
        tabs.push(TabStop { pos: x, align: TabAlign::Clear, leader: TabLeader::None });
    }
    for k in 0..add {
        let (Some(pos), Some(&tbd)) = (i16_at(at + 2 * k), op.get(at + 2 * add + k)) else { break };
        let align = match tbd & 7 {
            1 => TabAlign::Center,
            2 => TabAlign::Right,
            3 => TabAlign::Decimal,
            4 => TabAlign::Bar,
            _ => TabAlign::Left,
        };
        let leader = match (tbd >> 3) & 7 {
            1 => TabLeader::Dot,
            2 => TabLeader::Hyphen,
            3 | 4 => TabLeader::Underscore,
            5 => TabLeader::MiddleDot,
            _ => TabLeader::None,
        };
        tabs.retain(|t| (t.pos - pos).abs() > 0.05);
        tabs.push(TabStop { pos, align, leader });
    }
    tabs.sort_by(|a, b| a.pos.total_cmp(&b.pos));
    p.tabs = Some(tabs);
}

/// What a place is measured from across and down, as OOXML names it, from a `PositionCodeOperand`.
pub(crate) fn anchors(pc: u8) -> (&'static str, &'static str) {
    let across = match pc >> 6 {
        1 => "margin",
        2 => "page",
        _ => "text",
    };
    let down = match pc >> 4 & 3 {
        0 => "margin",
        1 => "page",
        _ => "text",
    };
    (across, down)
}

/// A place across (`XAS_plusOne`): an alignment, or points. Word stores one twip more, because
/// 0, -4, -8… are the alignments.
pub(crate) fn place_across(v: i16) -> Result<f32, &'static str> {
    match v {
        0 => Err("left"),
        -4 => Err("center"),
        -8 => Err("right"),
        -12 => Err("inside"),
        -16 => Err("outside"),
        v => Ok((f32::from(v) - 1.0) / 20.0),
    }
}

/// A place down (`YAS_plusOne`), as [`place_across`]; 0 is where the text stands.
pub(crate) fn place_down(v: i16) -> Result<f32, &'static str> {
    match v {
        0 => Ok(0.0),
        -4 => Err("top"),
        -8 => Err("center"),
        -12 => Err("bottom"),
        -16 => Err("inside"),
        -20 => Err("outside"),
        v => Ok((f32::from(v) - 1.0) / 20.0),
    }
}

/// Whether `op` says something of a text frame.
pub(crate) fn is_frame_sprm(op: u16) -> bool {
    matches!(op, P_PC | P_DXA_ABS | P_DYA_ABS | P_DXA_WIDTH | P_W_HEIGHT_ABS | P_WR | P_DXA_FROM_TEXT | P_DYA_FROM_TEXT)
}

/// Apply one of a text frame's sprms. A paragraph is in a frame once one of them says anything.
fn change_frame(p: &mut ParaProps, prl: &Prl) {
    let Some(&first) = prl.operand.first() else { return };
    let value = u16_of(prl).unwrap_or(u16::from(first));
    if value == 0 && p.frame.is_none() {
        return;
    }
    let frame = p.frame.get_or_insert_with(|| TextFrame {
        h_anchor: "text".into(),
        v_anchor: "margin".into(),
        wrap: "auto".into(),
        x_align: Some("left".into()),
        ..Default::default()
    });
    let points = f32::from(value as i16) / 20.0;
    match prl.op {
        P_PC => {
            let (across, down) = anchors(first);
            (frame.h_anchor, frame.v_anchor) = (across.into(), down.into());
        }
        P_DXA_ABS => match place_across(value as i16) {
            Ok(x) => (frame.x, frame.x_align) = (x, None),
            Err(side) => (frame.x, frame.x_align) = (0.0, Some(side.into())),
        },
        P_DYA_ABS => match place_down(value as i16) {
            Ok(y) => (frame.y, frame.y_align) = (y, None),
            Err(side) => (frame.y, frame.y_align) = (0.0, Some(side.into())),
        },
        P_DXA_WIDTH => frame.w = (value != 0).then_some(points.max(0.0)),
        // The high bit asks for at least the height, not exactly it.
        P_W_HEIGHT_ABS => {
            let height = f32::from(value & 0x7FFF) / 20.0;
            frame.h = (height > 0.0).then_some(height);
            frame.h_exact = value & 0x8000 == 0;
        }
        P_WR => {
            frame.wrap = match first {
                1 => "notBeside",
                2 => "around",
                3 => "none",
                4 => "tight",
                5 => "through",
                _ => "auto",
            }
            .into();
        }
        P_DXA_FROM_TEXT => frame.h_space = points.max(0.0),
        _ => frame.v_space = points.max(0.0),
    }
}

/// How much of an area a pattern (`Ipat`, [MS-DOC] 2.9.121) covers in its own colour, in percent.
/// The stripes and crosses give `None`.
fn pattern_cover(ipat: u16) -> Option<f32> {
    const LIGHT: [u8; 12] = [5, 10, 20, 25, 30, 40, 50, 60, 70, 75, 80, 90];
    const FINE: [f32; 28] = [
        2.5, 7.5, 12.5, 15.0, 17.5, 22.5, 27.5, 32.5, 35.0, 37.5, 42.5, 45.0, 47.5, 52.5, 55.0, 57.5, 62.5, 65.0, 67.5, 72.5, 77.5, 82.5, 85.0, 87.5,
        92.5, 95.0, 97.5, 97.0,
    ];
    match ipat {
        1 => Some(100.0),
        2..=13 => LIGHT.get(usize::from(ipat) - 2).map(|v| f32::from(*v)),
        0x23.. => FINE.get(usize::from(ipat) - 0x23).copied(),
        _ => None,
    }
}

/// The flat colour a pattern averages to, as Word draws it: `ink` (black when automatic) over
/// `paper` (white). Clear shows the paper, and so do the stripes and crosses.
fn pattern_colour(ink: Option<Rgb>, paper: Option<Rgb>, ipat: u16) -> Option<Rgb> {
    let Some(cover) = pattern_cover(ipat) else { return paper };
    let (ink, paper) = (ink.unwrap_or(Rgb(0, 0, 0)), paper.unwrap_or(Rgb(255, 255, 255)));
    let mix = |i: u8, p: u8| (f32::from(p) + (cover / 100.0 * (f32::from(i) - f32::from(p))).round()) as u8;
    Some(Rgb(mix(ink.0, paper.0), mix(ink.1, paper.1), mix(ink.2, paper.2)))
}

/// A shading and whether it says there is none, which takes away the style's.
fn said(fill: Option<Rgb>) -> (Option<Rgb>, Option<bool>) {
    (fill, fill.is_none().then_some(true))
}

/// The fill a 10-byte `Shd` draws: cvFore, cvBack (COLORREFs), ipat. Nil (0xFFFF) and automatic
/// colours are no fill.
pub(crate) fn shd_rgb(b: &[u8]) -> Option<Rgb> {
    let cv = |b: &[u8]| -> Option<Rgb> {
        match b {
            [_, _, _, 0xFF] => None, // fAuto
            [r, g, bl, _] => Some(Rgb(*r, *g, *bl)),
            _ => None,
        }
    };
    let ipat = b.get(8..10).map(|x| u16::from_le_bytes([x[0], x[1]]))?;
    pattern_colour(cv(b.get(0..4)?), cv(b.get(4..8)?), ipat).filter(|_| ipat != 0xFFFF)
}

/// The fill a 2-byte `Shd80` draws (icoFore, icoBack, ipat bit-fields), by palette; ico 0 is
/// automatic.
pub(crate) fn shd80_rgb(b: &[u8]) -> Option<Rgb> {
    let v = u16::from_le_bytes([*b.first()?, *b.get(1)?]);
    let (fore, back) = (v & 0x1F, v >> 5 & 0x1F);
    if fore == 0x1F && back == 0x1F {
        return None;
    }
    pattern_colour(ico(fore as u8), ico(back as u8), v >> 10)
}

/// The language a sprm names; `None` for none, and for one we have no name for.
fn language(prl: &Prl) -> Option<String> {
    u16_of(prl).and_then(crate::lang::tag).map(str::to_string)
}

/// Apply a paragraph-property sprm.
pub(crate) fn apply_para(p: &mut ParaProps, prl: &Prl) {
    let tw = |v: i32| (v as f32 / 20.0).clamp(-1000.0, 1000.0);
    let s16 = |prl: &Prl| -> Option<i16> { u16_of(prl).map(|v| v as i16) };
    match prl.op {
        sprm::P_CHG_TABS | sprm::P_CHG_TABS_PAPX => change_tabs(p, prl),
        P_JC | P_JC80 => {
            p.align = match prl.operand.first().copied().unwrap_or(0) {
                1 => Some(Align::Center),
                2 => Some(Align::Right),
                3 => Some(Align::Justify),
                4 => Some(Align::Distribute),
                _ => Some(Align::Left),
            };
        }
        P_DXA_LEFT | P_DXA_LEFT80 => {
            if let Some(v) = s16(prl) {
                p.indent_left = Some(tw(v as i32));
            }
        }
        P_DXA_RIGHT | P_DXA_RIGHT80 => {
            if let Some(v) = s16(prl) {
                p.indent_right = Some(tw(v as i32));
            }
        }
        // A two-byte operand, like the other indents (spra 4).
        P_DXA_FIRST | P_DXA_FIRST80 => {
            if let Some(v) = s16(prl) {
                p.indent_first = Some(tw(v as i32));
            }
        }
        P_DXC_RIGHT | P_DXC_LEFT | P_DXC_FIRST => {
            if let Some(v) = s16(prl) {
                let chars = Some(f32::from(v) / 100.0);
                match prl.op {
                    P_DXC_RIGHT => p.indent_right_chars = chars,
                    P_DXC_LEFT => p.indent_left_chars = chars,
                    _ => p.indent_first_chars = chars,
                }
            }
        }
        P_DYA_BEFORE => {
            if let Some(v) = s16(prl) {
                p.space_before = Some((v as f32 / 20.0).clamp(0.0, 3168.0));
            }
        }
        P_DYA_AFTER => {
            if let Some(v) = s16(prl) {
                p.space_after = Some((v as f32 / 20.0).clamp(0.0, 3168.0));
            }
        }
        // LSPD ([MS-DOC] §2.9.150): a signed dyaLine, then fMultLinespace. In lines (240ths) when
        // fMultLinespace is 1; else twips, at least when positive and exactly when negative.
        P_DYA_LINE => {
            if let Some(v) = s16(prl) {
                let mult = prl.operand.get(2..4).is_some_and(|b| b == [1, 0]);
                let v = f32::from(v);
                p.line_spacing = Some(if mult {
                    LineSpacing::Multiple((v.abs() / 240.0).clamp(0.06, 132.0))
                } else if v < 0.0 {
                    LineSpacing::Exactly((-v / 20.0).clamp(0.7, 1584.0))
                } else {
                    LineSpacing::AtLeast((v / 20.0).clamp(0.0, 1584.0))
                });
            }
        }
        P_KEEP => p.keep_lines = flag(prl).or(p.keep_lines),
        P_KEEP_FOLLOW => p.keep_next = flag(prl).or(p.keep_next),
        P_PAGE_BREAK_BEFORE => p.page_break_before = flag(prl).or(p.page_break_before),
        P_WIDOW_CONTROL => p.widow_control = flag(prl).or(p.widow_control),
        P_BEFORE_AUTO => p.space_before_auto = flag(prl).or(p.space_before_auto),
        P_AFTER_AUTO => p.space_after_auto = flag(prl).or(p.space_after_auto),
        P_CONTEXTUAL_SPACING => p.contextual_spacing = flag(prl).or(p.contextual_spacing),
        P_TEXT_ALIGN => {
            if let Some(a) = u16_of(prl).and_then(|i| TEXT_ALIGN.get(usize::from(i))) {
                p.text_alignment = Some(*a);
            }
        }
        P_NO_LINE_NUMB => p.suppress_line_numbers = flag(prl).or(p.suppress_line_numbers),
        P_NO_AUTO_HYPH => p.suppress_hyphens = flag(prl).or(p.suppress_hyphens),
        P_BIDI => p.bidi = flag(prl).or(p.bidi),
        P_MIRROR_INDENTS => p.mirror_indents = flag(prl).or(p.mirror_indents),
        P_SHD_80 => (p.shading, p.no_shading) = said(shd80_rgb(prl.operand)),
        P_SHD => (p.shading, p.no_shading) = said(prl.operand.get(1..).and_then(shd_rgb)),
        op if is_frame_sprm(op) => change_frame(p, prl),
        P_OUTLVL => {
            if let Some(&l) = prl.operand.first() {
                p.outline_level = Some(l.min(8));
            }
        }
        P_BRC_TOP80 | P_BRC_LEFT80 | P_BRC_BOTTOM80 | P_BRC_RIGHT80 | P_BRC_BETWEEN80 => {
            if let Some(b) = brc80(prl.operand) {
                set_border(p, prl.op, b, brc_shadow(prl.operand));
            }
        }
        P_BRC_TOP | P_BRC_LEFT | P_BRC_BOTTOM | P_BRC_RIGHT | P_BRC_BETWEEN => {
            if let Some(b) = brc(prl.operand) {
                set_border(p, prl.op, b, brc_shadow(prl.operand));
            }
        }
        _ => {}
    }
}

/// Build the model stylesheet: resolve each raw style's chain (base → this) and the ids we
/// reference from paragraphs.
pub(crate) fn stylesheet(raw: &[crate::stsh::RawStyle], fonts: &[String], standard: crate::stsh::StandardFonts) -> StyleSheet {
    let mut sheet = StyleSheet::empty();
    // Word's base character properties: the stylesheet's standard fonts (Aptos in a Word 365
    // file, whose font table still starts with Times New Roman, #5066), else font index 0 of the
    // table; 10 pt ([MS-DOC] sprmCHps).
    let font = |i: Option<u16>| i.and_then(|i| fonts.get(usize::from(i))).cloned();
    sheet.default_chr.font = font(standard.ascii).or_else(|| fonts.first().cloned());
    sheet.default_chr.font_ea = font(standard.east_asian);
    sheet.default_chr.font_cs = font(standard.bidi);
    if sheet.default_chr.size.is_none() {
        sheet.default_chr.size = Some(10.0);
    }
    let ids = style_ids(raw);
    for (istd, (st, id)) in raw.iter().zip(&ids).enumerate() {
        if st.name.is_empty() {
            continue;
        }
        let canonical = style_id(&st.name) == *id;
        let kind = match st.stk {
            2 => StyleKind::Character,
            3 => StyleKind::Table,
            4 => StyleKind::Numbering,
            _ => StyleKind::Paragraph,
        };
        let base = base_of(raw, istd).and_then(|i| ids.get(i)).cloned();
        // Inherit: properties come from the base chain, root first, then our own grpprls.
        let mut chr = CharProps::default();
        let mut para = ParaProps::default();
        for s in style_chain(raw, istd).into_iter().filter_map(|i| raw.get(i)) {
            apply_chain(&mut chr, &s.chpx, fonts);
            apply_chain_para(&mut para, &s.papx);
            let mut list = ListSprms::default();
            sprm::iter(&s.papx).for_each(|prl| list.apply(&prl));
            para.numbering = list.of(Some(&para)).or(para.numbering);
        }
        if para.outline_level.is_none() && kind == StyleKind::Paragraph {
            let h = heading_level(&st.name);
            if h > 0 {
                para.outline_level = Some(h - 1);
            }
        }
        let name = if canonical { display_name(&st.name) } else { st.name.trim().to_string() };
        sheet.styles.push(Style { id: id.clone(), name, kind, based_on: base, chr, para, ..Default::default() });
    }
    sheet
}

/// Most `istdBase` links followed; a longer chain (or a cycle) in a corrupt file stops there.
const MAX_STYLE_DEPTH: usize = 16;

/// The parent of style `istd`: its zero-based `istdBase` ([MS-DOC] §2.9.260), when that names
/// another existing, named style (0x0FFF means none).
fn base_of(raw: &[crate::stsh::RawStyle], istd: usize) -> Option<usize> {
    let b = raw.get(istd)?.istd_base;
    let b = usize::from(b);
    (b != 0x0FFF && b != istd && raw.get(b).is_some_and(|s| !s.name.is_empty())).then_some(b)
}

/// Style `istd` and its ancestors, root first and `istd` last. Cycles and chains deeper than
/// [`MAX_STYLE_DEPTH`] are cut.
fn style_chain(raw: &[crate::stsh::RawStyle], istd: usize) -> Vec<usize> {
    let mut chain = vec![istd];
    let mut cur = istd;
    while chain.len() < MAX_STYLE_DEPTH {
        let Some(b) = base_of(raw, cur) else { break };
        if chain.contains(&b) {
            break;
        }
        chain.push(b);
        cur = b;
    }
    chain.reverse();
    chain
}

/// The id each raw style has in the model: [`style_id`]'s, unless two names differ only in their
/// capitals ("Body Text" and "Body text"). Word's own spelling keeps it then, and the other style
/// gets one of its own, so that neither is taken for the other.
pub(crate) fn style_ids(raw: &[crate::stsh::RawStyle]) -> Vec<String> {
    let mut ids = vec![String::new(); raw.len()];
    let mut taken = std::collections::HashSet::new();
    for own_spelling in [true, false] {
        for (istd, (st, slot)) in raw.iter().zip(&mut ids).enumerate() {
            let name = st.name.trim();
            if name.is_empty() || (display_name(name) == name) != own_spelling {
                continue;
            }
            let free = [style_id(name), name.to_string(), format!("{name} ({istd})")].into_iter().find(|id| !taken.contains(id));
            *slot = free.unwrap_or_default();
            taken.insert(slot.clone());
        }
    }
    ids
}

/// The style-id form of a stored (lower-case) built-in name, matching the docx reader's ids.
pub(crate) fn style_id(name: &str) -> String {
    let lower = name.trim().to_ascii_lowercase();
    match lower.as_str() {
        "normal" => "Normal".into(),
        "title" => "Title".into(),
        "subtitle" => "Subtitle".into(),
        "quote" | "body text" | "body text 2" | "body text 3" | "body text indent" | "body text indent 2" | "body text indent 3" => {
            let mut c = lower.chars();
            match c.next() {
                Some(f) => f.to_uppercase().collect::<String>() + c.as_str(),
                None => String::new(),
            }
        }
        "default paragraph font" => "Default Paragraph Font".into(),
        _ => {
            let mut out = String::with_capacity(name.len());
            let mut up = true;
            for ch in name.trim().chars() {
                if ch == ' ' {
                    up = true;
                    out.push(ch);
                } else if up {
                    out.extend(ch.to_uppercase());
                    up = false;
                } else {
                    out.push(ch);
                }
            }
            out
        }
    }
}

/// "heading 3" → 3; 0 when not a heading.
fn heading_level(name: &str) -> u8 {
    let lower = name.trim().to_ascii_lowercase();
    lower.strip_prefix("heading ").and_then(|d| d.parse().ok()).filter(|&l: &u8| (1..=9).contains(&l)).unwrap_or(0)
}

fn display_name(name: &str) -> String {
    let lower = name.trim().to_ascii_lowercase();
    let h = heading_level(&lower);
    if h > 0 {
        return format!("Heading {h}");
    }
    match lower.as_str() {
        "body text" => "Body Text".into(),
        _ => style_id(name),
    }
}

/// Apply a grpprl of character sprms with a toggle base.
fn apply_chain(chr: &mut CharProps, grpprl: &[u8], fonts: &[String]) {
    let base = chr.clone();
    for prl in sprm::iter(grpprl) {
        if prl.sgc() == 2 {
            apply_char(chr, &prl, &base, fonts);
        }
    }
}

pub(crate) const P_ILVL: u16 = 0x260A;
/// `sprmPWAlignFont`: where the letters of a line stand, in the order of its values.
pub(crate) const P_TEXT_ALIGN: u16 = 0x4439;
pub(crate) const TEXT_ALIGN: [TextAlignment; 5] =
    [TextAlignment::Top, TextAlignment::Center, TextAlignment::Baseline, TextAlignment::Bottom, TextAlignment::Auto];
pub(crate) const P_ILFO: u16 = 0x460B;

/// `sprmPIlfo` operand (a signed 16-bit value, [MS-DOC] §2.6.2) → the num id, if the
/// paragraph is in a list. 0x0001-0x07FE is a 1-based LFO index; 0xF802-0xFFFF (-2046..=-1)
/// is the negation of one and keeps the paragraph's own indents, which we do by leaving the
/// level's indents out of the paragraph (they never enter `ParaProps` anyway). 0 and 0xF801
/// mean "not in a list".
pub(crate) fn num_of(ilfo: i32) -> Option<u32> {
    match ilfo {
        0x0001..=0x07FE | -0x07FE..=-1 => Some(ilfo.unsigned_abs()),
        _ => None,
    }
}

/// What paragraph sprms say of a list: its number (`ilfo`) and the level in it, each on its own.
#[derive(Clone, Copy, Default)]
pub(crate) struct ListSprms {
    ilfo: Option<i32>,
    ilvl: Option<u8>,
}

impl ListSprms {
    pub(crate) fn apply(&mut self, prl: &Prl) {
        match prl.op {
            P_ILVL => self.ilvl = Some(prl.operand.first().copied().unwrap_or(0).min(8)),
            P_ILFO => self.ilfo = s16_of(prl).map(i32::from),
            _ => {}
        }
    }

    /// The list and level, with what they don't say from `style`. Number 0 takes a paragraph out of
    /// its style's list.
    pub(crate) fn of(self, style: Option<&ParaProps>) -> Option<NumRef> {
        let style = style.and_then(|s| s.numbering).filter(|n| n.num != 0);
        let level = self.ilvl.or(style.map(|n| n.level)).unwrap_or(0);
        match (self.ilfo, style) {
            (Some(ilfo), _) if num_of(ilfo).is_some() => num_of(ilfo).map(|num| NumRef { num, level }),
            (Some(_), Some(_)) => Some(NumRef { num: 0, level: 0 }),
            (None, Some(style)) if self.ilvl.is_some_and(|l| l != style.level) => Some(NumRef { num: style.num, level }),
            _ => None,
        }
    }
}

/// Apply a grpprl of paragraph sprms.
fn apply_chain_para(para: &mut ParaProps, grpprl: &[u8]) {
    for prl in sprm::iter(grpprl) {
        if prl.sgc() == 1 {
            apply_para(para, &prl);
        }
    }
}
