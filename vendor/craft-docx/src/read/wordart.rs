//! WordArt text effects in `w:rPr` ([MS-DOCX] §2.6.1: `w14:textFill`, `w14:textOutline`,
//! `w14:shadow`, `w14:glow`, `w14:reflection`). Lengths are EMUs, angles 60000ths of a degree,
//! percentages 1000ths of a percent.

use craft_wordmodel::effects::{Glow, Shadow};
use craft_wordmodel::para::Paragraph;
use craft_wordmodel::props::{Align, CharProps, LineSpacing, ParaProps, Rgb, TextColor, VAlign};
use craft_wordmodel::styles::StyleSheet;
use craft_wordmodel::wordart::{GradStop, MAX_STOPS, Reflection, TextEffects, TextFill, TextOutline, TextWarp};
use craft_wordmodel::{Document, PartKind, para_block};

use crate::units::{int, measure};
use crate::xml::El;

/// Read one `w14:` run property into `fx`; false when `e` isn't one.
pub(crate) fn read(e: &El, theme: &[Rgb], fx: &mut TextEffects) -> bool {
    match e.name.as_str() {
        "w14:textFill" => fx.fill = fill(e, theme),
        "w14:textOutline" => {
            let (color, transparency) = match e.els().find(|c| matches!(c.name.as_str(), "w14:solidFill" | "w14:gradFill" | "w14:noFill")) {
                Some(f) if f.name == "w14:noFill" => (None, 0.0),
                Some(f) => match fill(f, theme) {
                    Some(TextFill::Solid { color, transparency }) => (Some(color), transparency),
                    Some(t) => (t.main_color(), 0.0),
                    None => (None, 0.0),
                },
                None => (Some(Rgb::BLACK), 0.0),
            };
            fx.outline = Some(TextOutline { color, width: emu(e, "w14:w"), transparency });
        }
        "w14:shadow" => {
            let (color, transparency) = color(e, theme).unwrap_or((Rgb::BLACK, 60.0));
            fx.shadow = Some(
                Shadow {
                    color,
                    transparency,
                    blur: emu(e, "w14:blurRad"),
                    distance: emu(e, "w14:dist"),
                    angle: angle(e, "w14:dir"),
                    rot_with_shape: false,
                }
                .sanitized(),
            );
        }
        "w14:glow" => {
            let (color, transparency) = color(e, theme).unwrap_or((Glow::default().color, 60.0));
            fx.glow = Some(Glow { color, size: emu(e, "w14:rad"), transparency }.sanitized()).filter(|g| g.size > 0.0);
        }
        "w14:reflection" => {
            // Start opacity and the end position of the fade (both 1000ths of a percent).
            let pct = |n: &str, d: f32| e.attr(n).and_then(int).map_or(d, |v| v.clamp(0, 100_000) as f32 / 1000.0);
            fx.reflection = Some(Reflection {
                transparency: 100.0 - pct("w14:stA", 50.0),
                size: pct("w14:endPos", 50.0),
                distance: emu(e, "w14:dist"),
                blur: emu(e, "w14:blurRad"),
            });
        }
        _ => return false,
    }
    true
}

fn emu(e: &El, n: &str) -> f32 {
    e.attr(n).and_then(|v| measure(v, 12_700.0)).filter(|v| v.is_finite()).unwrap_or(0.0).clamp(0.0, 2000.0)
}

fn angle(e: &El, n: &str) -> f32 {
    e.attr(n).and_then(int).map_or(0.0, |v| v.rem_euclid(21_600_000) as f32 / 60_000.0)
}

/// A fill element (`w14:noFill`, `w14:solidFill`, `w14:gradFill`), or the one inside `e`.
fn fill(e: &El, theme: &[Rgb]) -> Option<TextFill> {
    let f = if matches!(e.name.as_str(), "w14:noFill" | "w14:solidFill" | "w14:gradFill") {
        e
    } else {
        e.els().find(|c| matches!(c.name.as_str(), "w14:noFill" | "w14:solidFill" | "w14:gradFill"))?
    };
    match f.name.as_str() {
        "w14:noFill" => Some(TextFill::None),
        "w14:solidFill" => color(f, theme).map(|(color, transparency)| TextFill::Solid { color, transparency }),
        _ => {
            let stops: Vec<GradStop> = f
                .child("w14:gsLst")
                .into_iter()
                .flat_map(|l| l.children("w14:gs"))
                .take(MAX_STOPS)
                .filter_map(|gs| {
                    let (color, transparency) = color(gs, theme)?;
                    let pos = gs.attr("w14:pos").and_then(int).map_or(0.0, |v| v.clamp(0, 100_000) as f32 / 1000.0);
                    Some(GradStop { pos, color, transparency })
                })
                .collect();
            let angle = f.child("w14:lin").map_or(90.0, |l| angle(l, "w14:ang"));
            TextFill::Gradient { stops, angle }.sanitized()
        }
    }
}

/// The colour element inside `e` (`w14:srgbClr`, `w14:schemeClr`) with its modifiers, and its
/// transparency (percent, from `w14:alpha`).
fn color(e: &El, theme: &[Rgb]) -> Option<(Rgb, f32)> {
    let c = e.els().find(|c| matches!(c.name.as_str(), "w14:srgbClr" | "w14:schemeClr"))?;
    let val = c.attr("w14:val")?;
    let mut rgb = if c.name == "w14:srgbClr" { Rgb::parse(val)? } else { super::drawing_color::scheme(val, theme)? };
    let mut transparency = 0.0;
    for m in c.els() {
        let v = m.attr("w14:val").and_then(int).map_or(0.0, |v| (v as f64 / 100_000.0).clamp(-10.0, 10.0));
        match m.name.as_str() {
            "w14:lumMod" => rgb = super::drawing_color::lum(rgb, |l| l * v),
            "w14:lumOff" => rgb = super::drawing_color::lum(rgb, |l| l + v),
            // Unlike DrawingML's `a:alpha`, `w14:alpha` is the transparency.
            "w14:alpha" => transparency = (v.clamp(0.0, 1.0) * 100.0) as f32,
            _ => {}
        }
    }
    Some((rgb, transparency))
}

/// The WordArt of files before Word 2010 (VML, Word 97-2003): a shape whose text is drawn as its
/// outline says.
#[derive(Default)]
pub struct WordArt<'a> {
    pub text: &'a str,
    pub font: Option<String>,
    pub bold: bool,
    pub italic: bool,
    pub color: Option<Rgb>,
    pub outline: Option<TextOutline>,
    pub shadow: Option<Shadow>,
    /// Where its shorter lines go against the longest; in the middle when the file doesn't say.
    pub align: Option<Align>,
}

impl WordArt<'_> {
    /// Add it to `doc` as the text of a `w` × `h` text box (points), whose part this gives. The box
    /// has neither fill nor outline of its own, as the letters are the art.
    pub fn add(self, doc: &mut Document, w: f32, h: f32) -> u32 {
        // The letters fill the box (`fitshape`): its lines sized to its height, or less for its longest
        // line to fit its width even in capitals (an em a letter), as a line that wrapped would be
        // stretched over the box as two.
        let lines = self.text.lines().count().max(1) as f32;
        let longest = self.text.lines().map(|l| l.trim_end().chars().count()).max().unwrap_or(0).max(1) as f32;
        let props = CharProps {
            font: self.font,
            bold: self.bold.then_some(true),
            italic: self.italic.then_some(true),
            size: Some(((h * 0.75 / lines).min(w / longest) * 2.0).floor().clamp(4.0, 400.0) / 2.0),
            // Letters with an outline and no fill colour named have VML's own, white.
            color: self.color.or(self.outline.is_some().then_some(Rgb(0xFF, 0xFF, 0xFF))).map(TextColor::Rgb),
            // The letters have the outline and cast the shadow, as the box has neither.
            text_effects: (self.outline.is_some() || self.shadow.is_some())
                .then(|| Box::new(TextEffects { outline: self.outline, shadow: self.shadow, ..Default::default() })),
            ..CharProps::default()
        };
        let (mut para, chr) = plain_format(&doc.styles, props);
        para.align = Some(self.align.unwrap_or(Align::Center));
        let mut text = Paragraph::with_text(self.text, chr);
        text.props = para;
        let id = doc.add_part(PartKind::TextBox, vec![para_block(text)]);
        if let Some(part) = doc.parts.get_mut(&id) {
            part.body.anchor = VAlign::Center;
            part.body.inset = Some([0; 4]);
        }
        id
    }
}

/// VML's letters aren't a paragraph of the document: what its default style would give them and
/// moves or changes them (an indent narrows their line, and a word cut in two loses its end) is
/// undone. Nothing is added for a default style without any of it.
fn plain_format(styles: &StyleSheet, chr: CharProps) -> (ParaProps, CharProps) {
    let (p, c) = (styles.resolve_para(&ParaProps::default()), styles.resolve_char(None, &CharProps::default()));
    let zero = |v: f32| (v != 0.0).then_some(0.0);
    let single = LineSpacing::Multiple(1.0);
    let para = ParaProps {
        indent_left: zero(p.indent_left),
        indent_right: zero(p.indent_right),
        indent_first: zero(p.indent_first),
        space_before: zero(p.space_before),
        space_after: zero(p.space_after),
        line_spacing: (p.line_spacing != single).then_some(single),
        ..ParaProps::default()
    };
    let off = |own: Option<bool>, style: bool| own.or(style.then_some(false));
    let chr = CharProps {
        bold: off(chr.bold, c.bold),
        italic: off(chr.italic, c.italic),
        caps: off(None, c.caps),
        small_caps: off(None, c.small_caps),
        spacing: zero(c.spacing),
        scale: (c.scale != 100.0).then_some(100.0),
        position: zero(c.position),
        ..chr
    };
    (para, chr)
}

/// How the WordArt shape `spt` (`o:spt`, MSOSPT) bends its text, as a DrawingML warp.
pub fn mso_text_warp(spt: u32) -> Option<TextWarp> {
    TextWarp::new(VML_TEXT_WARPS.get(spt.checked_sub(136)? as usize)?)
}

/// The DrawingML text warps of VML's WordArt shapes, `o:spt` 136 (plain text) to 175 (can down), in
/// order: the same shapes under their DrawingML names (`ST_TextShapeType`).
const VML_TEXT_WARPS: [&str; 40] = [
    "textPlain",
    "textStop",
    "textTriangle",
    "textTriangleInverted",
    "textChevron",
    "textChevronInverted",
    "textRingInside",
    "textRingOutside",
    "textArchUp",
    "textArchDown",
    "textCircle",
    "textButton",
    "textArchUpPour",
    "textArchDownPour",
    "textCirclePour",
    "textButtonPour",
    "textCurveUp",
    "textCurveDown",
    "textCascadeUp",
    "textCascadeDown",
    "textWave1",
    "textWave2",
    "textDoubleWave1",
    "textWave4",
    "textInflate",
    "textDeflate",
    "textInflateBottom",
    "textDeflateBottom",
    "textInflateTop",
    "textDeflateTop",
    "textDeflateInflate",
    "textDeflateInflateDeflate",
    "textFadeRight",
    "textFadeLeft",
    "textFadeUp",
    "textFadeDown",
    "textSlantUp",
    "textSlantDown",
    "textCanUp",
    "textCanDown",
];

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    use craft_wordmodel::Block;

    #[test]
    fn vml_letters_take_nothing_from_the_default_style() {
        let mut doc = Document::default();
        let normal = Arc::make_mut(&mut doc.styles).get_mut("Normal").expect("the default style");
        normal.para.indent_left = Some(54.0);
        normal.para.space_after = Some(12.0);
        normal.chr.spacing = Some(3.0);
        let art = WordArt { text: "Prevent", font: None, bold: false, italic: false, color: None, outline: None, shadow: None, align: None };
        let id = art.add(&mut doc, 200.0, 40.0);
        let Some(Block::Para(p)) = doc.parts[&id].blocks.first().map(|b| &**b) else { panic!("no paragraph") };
        let (para, chr) = (doc.styles.resolve_para(&p.props), doc.styles.resolve_char(None, &p.runs[0].props));
        assert_eq!((para.indent_left, para.space_after, chr.spacing), (0.0, 0.0, 0.0));
        assert_eq!(p.props.indent_right, None, "nothing is written that the style doesn't give");
    }
}
