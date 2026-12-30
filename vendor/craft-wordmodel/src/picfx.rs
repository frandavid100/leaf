//! Picture effects read from a file: brightness, contrast, transparency and soft edges
//! (DrawingML `a:lum` and `a:alphaModFix` inside `a:blip`, ECMA-376 §20.1.8.42 and §20.1.8.4;
//! VML `v:imagedata` `gain` and `blacklevel`, which Word's picture watermark "Washout" sets).
//!
//! Colour corrections use OOXML's thousandths of a percent, so 100 000 is 100 %. A picture's
//! DrawingML soft-edge radius uses EMUs, independent of its shared image pixels.
//!
//! The pixel formula was measured on Word (#1711, #1766): Word bakes the corrected pixels into
//! the picture it embeds in a PDF export, so a synthetic grey and colour ramp exported with
//! 20 `a:lum` combinations and 6 VML `gain`/`blacklevel` pairs gives the curve. Every channel is
//! mapped on its own (no hue or luminance coupling) by one straight line, clamped to 0..=255
//! only at the end:
//!
//! `y = s·(x − 127.5) + 127.5 + 127.5·b·(1 + s)`, with `b = bright / 100 000`, `c = contrast /
//! 100 000`, `s = 1 + c` when `c ≤ 0` and `s = 1 / (1 − c)` when `c > 0`
//!
//! (as if half the brightness shift were applied before the contrast and half after). Measured
//! slope and intercept of Word's output for grey input `x` (PNG pictures, exact to ±1 level):
//! bright 20 000 → 1.00, +51; bright −40 000 → 1.00, −103; contrast 80 000 → 5.00, −510;
//! contrast −80 000 → 0.20, +101.4; (40 000, −40 000) → 0.60, +132.2; (80 000, −80 000) →
//! 0.20, +223.8 (also the #1766 header picture: fitted 0.197..0.201, +223.6..224.0);
//! (−40 000, 40 000) → 1.667, −221.7; (30 000, 60 000) → 2.50, −57.8.
//!
//! VML: `gain` is the slope itself and `blacklevel` half the brightness — Word draws `gain` 0.3,
//! `blacklevel` 0.35 (Washout) as 0.30, +205.3, the same as `a:lum` (70 000, −70 000), and
//! `gain` 1, `blacklevel` 0.2 as the very same picture as `bright="40000"`.

use crate::effects::{Glow, Shadow, ShapeEffects};
use crate::line_dash::LineDash;
use crate::props::Rgb;
use serde::{Deserialize, Serialize};

/// The largest magnitude of a correction (100 %).
pub const FX_MAX: i32 = 100_000;

const MAX_SOFT_EDGE_EMU: i64 = crate::effects::MAX_SOFT_EDGE as i64 * 12_700;

/// Per-picture effects (see the module docs).
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(default)]
pub struct PicFx {
    /// −100 000 (black) ..= 100 000 (white).
    pub bright: i32,
    /// −100 000 (flat grey) ..= 100 000 (hard threshold).
    pub contrast: i32,
    /// 0 (opaque) ..= 100 000 (invisible).
    pub transparency: i32,
    /// Radius of a DrawingML soft edge in EMUs. An absent or zero radius leaves a sharp edge.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub soft_edge_emu: Option<u32>,
    /// The line around the picture's frame (`a:ln` in `pic:spPr`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub outline: Option<PicOutline>,
    /// Colour changes, made before brightness and contrast.
    #[serde(skip_serializing_if = "Recolor::is_none")]
    pub recolor: Recolor,
    /// An outer shadow (`a:outerShdw`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub shadow: Option<PicShadow>,
    /// A glow (`a:glow`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub glow: Option<PicGlow>,
    /// The 3D look (`a:scene3d` and `a:sp3d`: bevels, light, camera) as the file writes it, kept
    /// for saving; the picture is drawn flat.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub look_3d: Option<std::sync::Arc<String>>,
}

/// A picture's outer shadow: a [`Shadow`] in whole EMUs, thousandths of a percent and 60000ths of
/// a degree, so that it can be compared and hashed.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct PicShadow {
    pub color: Rgb,
    pub transparency: i32,
    pub blur: u32,
    pub distance: u32,
    pub angle: i32,
    pub rot_with_shape: bool,
}

/// A picture's glow: a [`Glow`] in whole EMUs and thousandths of a percent.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct PicGlow {
    pub color: Rgb,
    pub size: u32,
    pub transparency: i32,
}

/// Colour changes read from a file that a picture's colours go through before its brightness and
/// contrast: `a:clrChange`, `a:grayscl`, `a:duotone` and `a:biLevel` in `a:blip` (ECMA-376
/// §20.1.8.16, §20.1.8.34, §20.1.8.23, §20.1.8.11), VML `chromakey`, `grayscale` and `bilevel`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(default)]
pub struct Recolor {
    /// Pixels of exactly this colour are see-through (Word's Set Transparent Color).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub clear: Option<Rgb>,
    pub gray: bool,
    /// From the first colour, for black, to the second, for white, by each pixel's lightness.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub duotone: Option<(Rgb, Rgb)>,
    /// White from this lightness up and black below it, thousandths of a percent.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub black_white: Option<i32>,
}

impl Recolor {
    pub fn is_none(&self) -> bool {
        *self == Recolor::default()
    }

    /// A straight (not premultiplied) RGBA pixel with the changes made.
    pub fn pixel(&self, [r, g, b, a]: [u8; 4]) -> [u8; 4] {
        if self.clear == Some(Rgb(r, g, b)) {
            return [r, g, b, 0];
        }
        let light = |r: u8, g: u8, b: u8| (299 * u32::from(r) + 587 * u32::from(g) + 114 * u32::from(b) + 500) / 1000;
        let (mut r, mut g, mut b) = (r, g, b);
        if self.gray {
            let l = light(r, g, b).min(255) as u8;
            (r, g, b) = (l, l, l);
        }
        if let Some((dark, bright)) = self.duotone {
            let l = light(r, g, b).min(255);
            let mix = |d: u8, w: u8| ((u32::from(d) * (255 - l) + u32::from(w) * l + 127) / 255).min(255) as u8;
            (r, g, b) = (mix(dark.0, bright.0), mix(dark.1, bright.1), mix(dark.2, bright.2));
        }
        if let Some(from) = self.black_white {
            let on = i64::from(light(r, g, b)) * i64::from(FX_MAX) >= i64::from(from.clamp(0, FX_MAX)) * 255;
            let v = if on { 255 } else { 0 };
            (r, g, b) = (v, v, v);
        }
        [r, g, b, a]
    }
}

/// EMUs in a point.
const EMU_PER_POINT: f32 = 12_700.0;
/// The widest outline, points.
pub const MAX_OUTLINE: f32 = 100.0;

/// A picture's outline: a line `width` EMUs wide in all, centred on the edge of its frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct PicOutline {
    pub color: Rgb,
    pub width: u32,
    #[serde(default, skip_serializing_if = "OutlineDash::is_solid")]
    pub dash: OutlineDash,
    #[serde(default, skip_serializing_if = "CompoundLine::is_single")]
    pub compound: CompoundLine,
}

impl PicOutline {
    /// An outline `width` points wide (bounded to 0..=[`MAX_OUTLINE`]).
    pub fn new(color: Rgb, width: f32, dash: OutlineDash, compound: CompoundLine) -> PicOutline {
        let width = if width.is_finite() { width.clamp(0.0, MAX_OUTLINE) } else { 0.0 };
        PicOutline { color, width: (width * EMU_PER_POINT).round() as u32, dash, compound }
    }

    /// Its whole width, points.
    pub fn points(&self) -> f32 {
        (self.width as f32 / EMU_PER_POINT).min(MAX_OUTLINE)
    }
}

/// The preset dashes of [`LineDash`](crate::line_dash::LineDash), in a form that can be copied.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum OutlineDash {
    #[default]
    Solid,
    Dot,
    Dash,
    LongDash,
    DashDot,
    LongDashDot,
    LongDashDotDot,
    SystemDash,
    SystemDot,
    SystemDashDot,
    SystemDashDotDot,
}

impl OutlineDash {
    /// `a:prstDash/@val`.
    pub fn ooxml(self) -> &'static str {
        match self {
            Self::Solid => "solid",
            Self::Dot => "dot",
            Self::Dash => "dash",
            Self::LongDash => "lgDash",
            Self::DashDot => "dashDot",
            Self::LongDashDot => "lgDashDot",
            Self::LongDashDotDot => "lgDashDotDot",
            Self::SystemDash => "sysDash",
            Self::SystemDot => "sysDot",
            Self::SystemDashDot => "sysDashDot",
            Self::SystemDashDotDot => "sysDashDotDot",
        }
    }

    /// The preset of a dash read from a file; a custom pattern becomes the plain dash.
    pub fn of(dash: &LineDash) -> Self {
        match dash {
            LineDash::Solid => Self::Solid,
            LineDash::Dot => Self::Dot,
            LineDash::Dash | LineDash::Custom(_) => Self::Dash,
            LineDash::LongDash => Self::LongDash,
            LineDash::DashDot => Self::DashDot,
            LineDash::LongDashDot => Self::LongDashDot,
            LineDash::LongDashDotDot => Self::LongDashDotDot,
            LineDash::SystemDash => Self::SystemDash,
            LineDash::SystemDot => Self::SystemDot,
            LineDash::SystemDashDot => Self::SystemDashDot,
            LineDash::SystemDashDotDot => Self::SystemDashDotDot,
        }
    }

    pub fn is_solid(&self) -> bool {
        *self == Self::Solid
    }
}

/// An outline's compound type (`a:ln/@cmpd`, ECMA-376 §20.1.10.15): one line, or two or three
/// parallel ones sharing its width.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum CompoundLine {
    #[default]
    Single,
    Double,
    /// A thick line outside a thin one.
    ThickThin,
    /// A thin line outside a thick one.
    ThinThick,
    /// A thick line between two thin ones.
    Triple,
}

impl CompoundLine {
    pub fn from_ooxml(value: &str) -> Self {
        match value {
            "dbl" => Self::Double,
            "thickThin" => Self::ThickThin,
            "thinThick" => Self::ThinThick,
            "tri" => Self::Triple,
            _ => Self::Single,
        }
    }

    pub fn ooxml(self) -> &'static str {
        match self {
            Self::Single => "sng",
            Self::Double => "dbl",
            Self::ThickThin => "thickThin",
            Self::ThinThick => "thinThick",
            Self::Triple => "tri",
        }
    }

    pub fn is_single(&self) -> bool {
        *self == Self::Single
    }
}

impl PicFx {
    /// Corrections clamped to their ranges.
    pub fn new(bright: i32, contrast: i32, transparency: i32) -> PicFx {
        PicFx {
            bright: bright.clamp(-FX_MAX, FX_MAX),
            contrast: contrast.clamp(-FX_MAX, FX_MAX),
            transparency: transparency.clamp(0, FX_MAX),
            soft_edge_emu: None,
            outline: None,
            recolor: Recolor::default(),
            shadow: None,
            glow: None,
            look_3d: None,
        }
    }

    /// The same corrections, each clamped to its range (for values that came from anywhere).
    pub fn clamped(&self) -> PicFx {
        PicFx {
            outline: self.outline,
            recolor: self.recolor,
            look_3d: self.look_3d.clone(),
            ..PicFx::new(self.bright, self.contrast, self.transparency)
        }
        .with_effects(self.effects())
    }

    /// Sets and bounds the picture's soft-edge radius without changing its other effects.
    pub fn with_soft_edge_emu(mut self, radius: i64) -> Self {
        self.soft_edge_emu = u32::try_from(radius.clamp(0, MAX_SOFT_EDGE_EMU)).ok().filter(|&value| value != 0);
        self
    }

    /// The shadow, glow and soft edge, as a shape's.
    pub fn effects(&self) -> ShapeEffects {
        let points = |emu: u32| emu as f32 / EMU_PER_POINT;
        let percent = |v: i32| v as f32 / 1000.0;
        ShapeEffects {
            shadow: self.shadow.map(|s| Shadow {
                color: s.color,
                transparency: percent(s.transparency),
                blur: points(s.blur),
                distance: points(s.distance),
                angle: s.angle as f32 / 60_000.0,
                rot_with_shape: s.rot_with_shape,
            }),
            glow: self.glow.map(|g| Glow { color: g.color, size: points(g.size), transparency: percent(g.transparency) }),
            soft_edge: self.soft_edge_emu.map(points),
        }
        .sanitized()
    }

    /// With this shadow, glow and soft edge (bounded) in place of its own.
    pub fn with_effects(self, effects: ShapeEffects) -> PicFx {
        let e = effects.sanitized();
        let emu = |points: f32| (points * EMU_PER_POINT).round() as u32;
        let thousandths = |percent: f32| (percent * 1000.0).round() as i32;
        PicFx {
            shadow: e.shadow.map(|s| PicShadow {
                color: s.color,
                transparency: thousandths(s.transparency),
                blur: emu(s.blur),
                distance: emu(s.distance),
                angle: (s.angle * 60_000.0).round() as i32,
                rot_with_shape: s.rot_with_shape,
            }),
            glow: e.glow.map(|g| PicGlow { color: g.color, size: emu(g.size), transparency: thousandths(g.transparency) }),
            soft_edge_emu: e.soft_edge.map(emu).filter(|&r| r != 0),
            ..self
        }
    }

    /// No correction at all.
    pub fn is_identity(&self) -> bool {
        *self == PicFx::default()
    }

    /// Brightness, contrast or a colour change changes the pixels (transparency alone doesn't).
    pub fn changes_pixels(&self) -> bool {
        let f = self.clamped();
        f.bright != 0 || f.contrast != 0 || !f.recolor.is_none()
    }

    /// The picture's opacity, 0..=1 (1 − transparency).
    pub fn opacity(&self) -> f32 {
        1.0 - self.transparency.clamp(0, FX_MAX) as f32 / FX_MAX as f32
    }

    /// The corrections a VML `v:imagedata` gives with `gain` and `blacklevel` (already parsed to
    /// plain numbers, 1 and 0 when missing): contrast from the slope `gain`, brightness twice the
    /// black level (see the module docs). Non-finite values count as missing.
    pub fn from_vml(gain: f64, blacklevel: f64) -> PicFx {
        let gain = if gain.is_finite() { gain.clamp(0.0, 1.0e6) } else { 1.0 };
        let black = if blacklevel.is_finite() { blacklevel.clamp(-0.5, 0.5) } else { 0.0 };
        // s = 1 + c (c ≤ 0) or 1 / (1 − c) (c > 0).
        let c = if gain <= 1.0 { gain - 1.0 } else { 1.0 - 1.0 / gain };
        let fx = |v: f64| (v * FX_MAX as f64).round().clamp(-(FX_MAX as f64), FX_MAX as f64) as i32;
        PicFx::new(fx(2.0 * black), fx(c), 0)
    }

    /// `gain` and `blacklevel` for VML (the inverse of [`PicFx::from_vml`]).
    pub fn to_vml(&self) -> (f64, f64) {
        (self.slope(), self.clamped().bright as f64 / FX_MAX as f64 / 2.0)
    }

    /// The contrast slope `s` (capped at 255: contrast 100 % is a threshold).
    fn slope(&self) -> f64 {
        let c = self.contrast.clamp(-FX_MAX, FX_MAX) as f64 / FX_MAX as f64;
        if c <= 0.0 { 1.0 + c } else { (1.0 / (1.0 - c).max(1.0 / 255.0)).min(255.0) }
    }

    /// The lookup table every colour channel goes through.
    pub fn table(&self) -> [u8; 256] {
        let s = self.slope();
        let b = self.bright.clamp(-FX_MAX, FX_MAX) as f64 / FX_MAX as f64;
        let mut t = [0u8; 256];
        for (x, slot) in t.iter_mut().enumerate() {
            let y = s * (x as f64 - 127.5) + 127.5 + 127.5 * b * (1.0 + s);
            *slot = if y.is_finite() { y.round().clamp(0.0, 255.0) as u8 } else { 0 };
        }
        t
    }

    /// Apply the colour changes, brightness and contrast to straight (not premultiplied) RGBA8 pixels in place. The
    /// alpha byte is left alone but for a colour made see-through (transparency is drawn as an
    /// opacity, see [`PicFx::opacity`]); a
    /// trailing partial pixel is ignored.
    pub fn apply_rgba(&self, rgba: &mut [u8]) {
        if !self.changes_pixels() {
            return;
        }
        let t = self.table();
        for px in rgba.as_chunks_mut::<4>().0 {
            if !self.recolor.is_none() {
                *px = self.recolor.pixel(*px);
            }
            for c in px.iter_mut().take(3) {
                *c = t.get(usize::from(*c)).copied().unwrap_or(*c);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn effects_survive_clamping_and_are_bounded() {
        let shadow = Shadow { color: Rgb(1, 2, 3), distance: 11.0, blur: 23.0, ..Default::default() };
        let effects = ShapeEffects { shadow: Some(shadow), glow: Some(Glow::default()), soft_edge: Some(9.0) };
        let fx = PicFx::default().with_effects(effects);
        assert_eq!((fx.effects(), fx.clamped()), (effects, fx.clone()));
        assert!(!fx.is_identity() && !fx.changes_pixels());
        let wild = PicFx { soft_edge_emu: Some(u32::MAX), shadow: fx.shadow.map(|s| PicShadow { blur: u32::MAX, angle: i32::MIN, ..s }), ..fx };
        assert_eq!(wild.effects(), wild.effects().sanitized());
        assert_eq!(wild.effects().shadow.map(|s| s.blur), Some(crate::effects::MAX_BLUR));
    }

    /// Word's own output for grey input 0, 128 and 255 (PNG pictures in a PDF export).
    #[test]
    fn matches_word() {
        let cases: [(PicFx, [u8; 3]); 6] = [
            (PicFx::new(40_000, -40_000, 0), [132, 209, 255]),
            (PicFx::new(80_000, -80_000, 0), [224, 249, 255]),
            (PicFx::new(-40_000, 40_000, 0), [0, 0, 203]),
            (PicFx::new(0, 80_000, 0), [0, 130, 255]),
            (PicFx::new(20_000, 0, 0), [51, 179, 255]),
            (PicFx::from_vml(19661.0 / 65536.0, 22938.0 / 65536.0), [205, 244, 255]),
        ];
        for (fx, want) in cases {
            let t = fx.table();
            for (x, w) in [0usize, 128, 255].into_iter().zip(want) {
                let got = t[x];
                assert!(got.abs_diff(w) <= 2, "{fx:?}: {x} → {got}, Word {w}");
            }
        }
    }

    #[test]
    fn channels_apart_alpha_kept() {
        let fx = PicFx::new(80_000, -80_000, 0);
        let mut px = [255, 0, 0, 77, 0, 128, 255, 255];
        fx.apply_rgba(&mut px);
        // Word: red (255, 0, 0) → (255, 224, 224); 128 → 249 (the formula gives 250.0).
        assert_eq!(px, [255, 224, 224, 77, 224, 250, 255, 255]);
        let mut odd = [0u8; 6];
        fx.apply_rgba(&mut odd);
        assert_eq!(odd[4..], [0, 0]);
    }

    #[test]
    fn vml_mapping() {
        // 16.16 fixed point: 19661f and 22938f are 0.3 and 0.35 to within 1e-5.
        let washout = PicFx::from_vml(19661.0 / 65536.0, 22938.0 / 65536.0);
        assert!((washout.bright - 70_000).abs() <= 2 && (washout.contrast + 70_000).abs() <= 2, "{washout:?}");
        assert_eq!(PicFx::from_vml(1.0, 0.2), PicFx::new(40_000, 0, 0));
        assert_eq!(PicFx::from_vml(2.0, 0.0), PicFx::new(0, 50_000, 0));
        assert!(PicFx::from_vml(1.0, 0.0).is_identity());
        for (g, b) in [(f64::NAN, f64::INFINITY), (-1.0e30, 1.0e30), (1.0e300, -7.0), (0.0, 0.0)] {
            let fx = PicFx::from_vml(g, b);
            assert_eq!(fx, fx.clamped(), "{g} {b}");
            let _ = fx.table();
        }
    }

    #[test]
    fn recolor_changes_the_pixels_before_brightness_and_contrast() {
        let with = |recolor: Recolor| PicFx { recolor, ..Default::default() };
        let run = |fx: &PicFx, px: [u8; 4]| {
            let mut px = px;
            fx.apply_rgba(&mut px);
            px
        };
        let (navy, white) = (Rgb(0, 0, 128), Rgb(255, 255, 255));
        let clear = with(Recolor { clear: Some(white), ..Default::default() });
        assert_eq!((run(&clear, [255, 255, 255, 255])[3], run(&clear, [254, 255, 255, 255])), (0, [254, 255, 255, 255]));
        let gray = run(&with(Recolor { gray: true, ..Default::default() }), [255, 0, 0, 9]);
        assert!(gray[0] == gray[1] && gray[1] == gray[2] && gray[3] == 9);
        let duo = with(Recolor { duotone: Some((navy, white)), ..Default::default() });
        assert_eq!((run(&duo, [0, 0, 0, 255]), run(&duo, [255; 4])), ([0, 0, 128, 255], [255; 4]));
        let two = Recolor { black_white: Some(75_000), ..Default::default() };
        assert_eq!((run(&with(two), [180, 180, 180, 255]), run(&with(two), [200, 200, 200, 255])), ([0, 0, 0, 255], [255; 4]));
        // Half the brightness off: the white it made, not the picture's own grey, is darkened.
        let dark = PicFx { recolor: two, ..PicFx::new(-50_000, 0, 0) };
        assert_eq!(run(&dark, [200, 200, 200, 255]), run(&PicFx::new(-50_000, 0, 0), [255; 4]));
        assert!(gray != [255, 0, 0, 9] && dark.changes_pixels() && dark.clamped() == dark);
        for from in [i32::MIN, i32::MAX] {
            let _ = run(&with(Recolor { black_white: Some(from), ..Default::default() }), [1, 2, 3, 4]);
        }
        assert!(!serde_json::to_string(&PicFx::default()).unwrap().contains("recolor"));
    }

    #[test]
    fn hostile_values_clamp() {
        for v in [i32::MIN, -100_001, 0, 100_001, i32::MAX] {
            let fx = PicFx { bright: v, contrast: v, transparency: v, ..Default::default() };
            let _ = fx.table();
            assert!((0.0..=1.0).contains(&fx.opacity()));
            let mut px = [1u8, 2, 3, 4];
            fx.apply_rgba(&mut px);
            assert_eq!(px[3], 4);
        }
        assert_eq!(PicFx::new(0, 0, 25_000).opacity(), 0.75);
        assert!(!PicFx::new(0, 0, 25_000).changes_pixels());
        // Contrast 100 %: a threshold at mid-grey, no NaN.
        let t = PicFx::new(0, FX_MAX, 0).table();
        assert_eq!((t[0], t[127], t[128], t[255]), (0, 0, 255, 255));
    }
}
