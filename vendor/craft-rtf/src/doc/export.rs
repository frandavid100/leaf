//! What the writer's parts share: the font and colour tables, a section's words and the pictures'
//! format.

use super::state::{MAX_COLUMN_TWIPS, MAX_SECTION_COLUMNS};
use super::{Rgb, model};
use crate::write::{Interned, font_key};
pub use crate::{esc, esc_font};

pub(super) struct Tables {
    pub(super) fonts: Interned<String, String>,
    pub(super) colors: Interned<Rgb, Rgb>,
}

impl Tables {
    /// Tables whose font 0 is `base_font`, with no colours yet.
    pub(super) fn new(base_font: String) -> Tables {
        let mut t = Tables { fonts: Interned::new(), colors: Interned::new() };
        t.fonts.insert(font_key(&base_font), || base_font);
        t
    }
    pub(super) fn font(&mut self, name: &str) -> usize {
        self.fonts.insert(font_key(name), || name.to_string())
    }
    /// Colour table index (1-based; 0 is "auto").
    pub(super) fn color(&mut self, c: Rgb) -> usize {
        self.colors.insert(c, || c) + 1
    }
}

/// `\sectd` and a section's formatting, in the words the reader reads back.
pub(super) fn sect_words(s: &craft_wordmodel::SectionProps) -> String {
    use craft_wordmodel::section::{NumFormat, SectionStart};
    let tw = |v: f32| if v.is_finite() { ((v * 20.0).round() as i64).max(0) } else { 0 };
    let mut o = String::from("\\sectd");
    o.push_str(match s.start {
        SectionStart::Continuous => "\\sbknone",
        SectionStart::NextColumn => "\\sbkcol",
        SectionStart::NextPage => "\\sbkpage",
        SectionStart::EvenPage => "\\sbkeven",
        SectionStart::OddPage => "\\sbkodd",
    });
    o.push_str(&format!("\\pgwsxn{}\\pghsxn{}", tw(s.page_w), tw(s.page_h)));
    if s.landscape {
        o.push_str("\\lndscpsxn");
    }
    o.push_str(&format!(
        "\\marglsxn{}\\margrsxn{}\\margtsxn{}\\margbsxn{}\\headery{}\\footery{}",
        tw(s.margin_left),
        tw(s.margin_right),
        tw(s.margin_top),
        tw(s.margin_bottom),
        tw(s.header),
        tw(s.footer)
    ));
    if s.columns.count > 1 {
        o.push_str(&format!("\\cols{}\\colsx{}", s.columns.count, tw(s.columns.space)));
        let columns = &s.columns;
        let count = columns.count as usize;
        if count <= MAX_SECTION_COLUMNS
            && columns.widths.len() == count
            && columns.widths.iter().all(|&(width, gap)| {
                let max = i64::from(MAX_COLUMN_TWIPS);
                (1..=max).contains(&tw(width)) && gap.is_finite() && gap >= 0.0 && tw(gap) <= max
            })
        {
            for (index, &(width, gap)) in columns.widths.iter().enumerate() {
                o.push_str(&format!("\\colno{}\\colw{}\\colsr{}", index + 1, tw(width), tw(gap)));
            }
        }
        if s.columns.separator {
            o.push_str("\\linebetcol");
        }
    }
    if let Some(n) = s.page_num_start {
        o.push_str(&format!("\\pgnrestart\\pgnstarts{n}"));
    }
    match s.page_num_format {
        NumFormat::UpperRoman => o.push_str("\\pgnucrm"),
        NumFormat::LowerRoman => o.push_str("\\pgnlcrm"),
        NumFormat::UpperLetter => o.push_str("\\pgnucltr"),
        NumFormat::LowerLetter => o.push_str("\\pgnlcltr"),
        _ => {}
    }
    if s.title_page {
        o.push_str("\\titlepg");
    }
    o.push('\n');
    o
}

pub(super) const HEAD_SIZES: [f32; 6] = [20.0, 16.0, 14.0, 12.0, 12.0, 11.0];

pub(super) fn rtf_border_style(s: craft_wordmodel::props::BorderStyle) -> &'static str {
    use craft_wordmodel::props::BorderStyle;
    match s {
        BorderStyle::None => "\\brdrnone",
        BorderStyle::Single => "\\brdrs",
        BorderStyle::Double => "\\brdrdb",
        BorderStyle::Dotted => "\\brdrdot",
        BorderStyle::Dashed => "\\brdrdash",
        BorderStyle::Thick => "\\brdrth",
        BorderStyle::Triple => "\\brdrtriple",
        BorderStyle::DotDash => "\\brdrdashd",
        BorderStyle::Wave => "\\brdrwavy",
        BorderStyle::ThinThickSmallGap => "\\brdrtnthsg",
        BorderStyle::ThickThinSmallGap => "\\brdrthtnsg",
        BorderStyle::ThinThickThinSmallGap => "\\brdrtnthtnsg",
        BorderStyle::ThinThickMediumGap => "\\brdrtnthmg",
        BorderStyle::ThickThinMediumGap => "\\brdrthtnmg",
        BorderStyle::ThinThickThinMediumGap => "\\brdrtnthtnmg",
        BorderStyle::ThinThickLargeGap => "\\brdrtnthlg",
        BorderStyle::ThickThinLargeGap => "\\brdrthtnlg",
        BorderStyle::ThinThickThinLargeGap => "\\brdrtnthtnlg",
    }
}

/// Most pixels a picture is decoded with to re-encode it as PNG.
const MAX_PNG_PIXELS: u64 = 100_000_000;
/// Most bytes the decoder may allocate for it.
const MAX_PNG_DECODE_BYTES: u64 = 512 << 20;

/// `data` (a GIF, BMP, TIFF, WebP… picture) as PNG. The decode is bounded, so a tiny file
/// declaring huge dimensions cannot exhaust memory; `None` when it does not decode.
pub(super) fn to_png(data: &[u8]) -> Option<Vec<u8>> {
    let (w, h) = model::image_px(data)?;
    if u64::from(w).saturating_mul(u64::from(h)) > MAX_PNG_PIXELS {
        return None;
    }
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(w);
    limits.max_image_height = Some(h);
    limits.max_alloc = Some(MAX_PNG_DECODE_BYTES);
    let mut reader = image::ImageReader::new(std::io::Cursor::new(data)).with_guessed_format().ok()?;
    reader.limits(limits);
    let dec = reader.decode().ok()?;
    let mut buf = Vec::new();
    dec.write_to(&mut std::io::Cursor::new(&mut buf), image::ImageFormat::Png).ok()?;
    Some(buf)
}
