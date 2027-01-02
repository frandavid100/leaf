//! OfficeArt (Escher) drawing records, as Word 97-2003 stores them ([MS-ODRAW], public Microsoft
//! Open Specifications): the record header, the BLIP store and its pictures, shape containers with
//! their property tables, and the `OfficeArtContent` of the Table stream ([MS-DOC] §2.9.172).
//!
//! Everything here walks hostile bytes: record lengths are clamped to their parent, nesting depth
//! and record counts are capped, and decompressed metafiles are size-limited.

use std::collections::HashMap;
use std::io::Write;

use image::ImageEncoder;

use craft_wordmodel::props::Rgb;

/// Deepest container nesting walked (groups inside groups…).
const MAX_DEPTH: usize = 12;
/// Most records walked in one drawing tree or BLIP store.
const MAX_RECORDS: usize = 200_000;
/// Most BLIP store entries kept.
const MAX_BSE: usize = 10_000;
/// Most drawings (main document, headers) read from `OfficeArtContent`.
const MAX_DRAWINGS: usize = 8;
/// Largest decompressed metafile (bytes).
const MAX_METAFILE: usize = 64 << 20;
/// Largest DIB converted to PNG, per side (pixels).
const MAX_DIB_SIDE: u32 = 16_384;

/// Record types ([MS-ODRAW] §2.2, §2.3).
pub(crate) mod rt {
    pub(crate) const DGG_CONTAINER: u16 = 0xF000;
    pub(crate) const BSTORE_CONTAINER: u16 = 0xF001;
    pub(crate) const DG_CONTAINER: u16 = 0xF002;
    pub(crate) const SPGR_CONTAINER: u16 = 0xF003;
    pub(crate) const SP_CONTAINER: u16 = 0xF004;
    pub(crate) const FBSE: u16 = 0xF007;
    pub(crate) const FSPGR: u16 = 0xF009;
    pub(crate) const FSP: u16 = 0xF00A;
    pub(crate) const FOPT: u16 = 0xF00B;
    pub(crate) const CLIENT_TEXTBOX: u16 = 0xF00D;
    pub(crate) const CHILD_ANCHOR: u16 = 0xF00F;
    pub(crate) const SECONDARY_FOPT: u16 = 0xF121;
    pub(crate) const TERTIARY_FOPT: u16 = 0xF122;
    pub(crate) const BLIP_EMF: u16 = 0xF01A;
    pub(crate) const BLIP_WMF: u16 = 0xF01B;
    pub(crate) const BLIP_PICT: u16 = 0xF01C;
    pub(crate) const BLIP_JPEG: u16 = 0xF01D;
    pub(crate) const BLIP_PNG: u16 = 0xF01E;
    pub(crate) const BLIP_DIB: u16 = 0xF01F;
    pub(crate) const BLIP_TIFF: u16 = 0xF029;
    pub(crate) const BLIP_JPEG_CMYK: u16 = 0xF02A;
}

/// One record: header fields and its body (clamped to what the parent holds).
#[derive(Clone, Copy, Debug)]
pub(crate) struct Rec<'a> {
    pub(crate) inst: u16,
    pub(crate) typ: u16,
    pub(crate) body: &'a [u8],
}

/// The record at the start of `buf` and the bytes it spans (header included). A body longer
/// than `buf` is cut to what is there.
pub(crate) fn record(buf: &[u8]) -> Option<(Rec<'_>, usize)> {
    let h = buf.get(0..8)?;
    let ver_inst = u16::from_le_bytes([h[0], h[1]]);
    let typ = u16::from_le_bytes([h[2], h[3]]);
    let len = u32::from_le_bytes([h[4], h[5], h[6], h[7]]) as usize;
    let rest = buf.get(8..)?;
    let len = len.min(rest.len());
    let body = rest.get(..len)?;
    Some((Rec { inst: ver_inst >> 4, typ, body }, 8 + len))
}

/// The sibling records of a container body, at most `budget` of them (the budget is shared
/// across a whole walk, so a deep or wide tree cannot multiply the work).
pub(crate) fn children<'a>(body: &'a [u8], budget: &mut usize) -> Vec<Rec<'a>> {
    let mut out = Vec::new();
    let mut at = 0usize;
    while *budget > 0 {
        let Some((rec, used)) = body.get(at..).and_then(record) else { break };
        *budget -= 1;
        out.push(rec);
        at = at.saturating_add(used);
    }
    out
}

fn u16_at(b: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_le_bytes(b.get(at..at.checked_add(2)?)?.try_into().ok()?))
}

fn u32_at(b: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(b.get(at..at.checked_add(4)?)?.try_into().ok()?))
}

fn i32_at(b: &[u8], at: usize) -> Option<i32> {
    u32_at(b, at).map(|v| v as i32)
}

// ---------------------------------------------------------------------------------------------
// Pictures (BLIPs).

/// A decoded picture: bytes ready for `Document::media` and their file extension.
pub(crate) struct Blip {
    pub(crate) bytes: Vec<u8>,
    pub(crate) ext: &'static str,
    /// The format cannot be drawn (Macintosh PICT): the picture is kept as a placeholder of
    /// the right size.
    pub(crate) placeholder: bool,
}

/// The picture of an `OfficeArtFBSE` body: its embedded BLIP, or the BLIP stored at `foDelay`
/// in `delay` (the WordDocument stream for the document's BLIP store, the Data stream for
/// inline pictures). `limit` caps the bytes produced.
#[cfg(test)]
pub(crate) fn fbse_blip(fbse: &[u8], delay: &[u8], limit: usize, work: &mut Decode) -> Option<Blip> {
    let (rec, _) = fbse_record(fbse, delay)?;
    blip(&rec, limit, work)
}

/// The document's decode budget: bytes of inflating and pixel decoding left, and how many
/// attempts it has refused (only the first few are logged).
pub(crate) struct Decode {
    pub(crate) left: usize,
    refused: usize,
}

impl Decode {
    pub(crate) fn new(left: usize) -> Self {
        Decode { left, refused: 0 }
    }

    /// Take `cost` off the budget; `false` (and a log line) when it doesn't fit.
    fn charge(&mut self, cost: usize, what: &str) -> bool {
        match self.left.checked_sub(cost) {
            Some(left) if cost > 0 => {
                self.left = left;
                true
            }
            _ => {
                if self.refused < 10 {
                    log::warn!(
                        "docbin: a {what} needing {cost} bytes of decode work is over the decode budget ({} left) and was not decoded",
                        self.left
                    );
                }
                self.refused = self.refused.saturating_add(1);
                false
            }
        }
    }
}

/// The BLIP record of an `OfficeArtFBSE`: embedded after it, or in the delay stream, where
/// its (`foDelay`, record length) location is returned too (entries can share one record,
/// whatever sizes their FBSEs claim: the record's own header is what counts).
pub(crate) fn fbse_record<'a>(fbse: &'a [u8], delay: &'a [u8]) -> Option<(Rec<'a>, Option<(usize, usize)>)> {
    // btWin32, btMacOS, rgbUid[16], tag, size, cRef, foDelay, unused, cbName, unused×2.
    let fo_delay = u32_at(fbse, 28)? as usize;
    let cb_name = *fbse.get(33)? as usize;
    let at = 36usize.checked_add(cb_name)?;
    if let Some((rec, _)) = fbse.get(at..).and_then(record) {
        return Some((rec, None));
    }
    // Not embedded: the record sits in the delay stream.
    let (rec, used) = record(delay.get(fo_delay..)?)?;
    Some((rec, Some((fo_delay, used))))
}

/// Decode one `OfficeArtBlip*` record ([MS-ODRAW] §2.2.23-§2.2.31). `work` is the
/// document's decode budget: inflating a metafile or decoding a DIB is charged to it before
/// it runs, whether it succeeds or not, and nothing is decoded once it is spent.
pub(crate) fn blip(rec: &Rec, limit: usize, work: &mut Decode) -> Option<Blip> {
    // Each type has two instance values; the odd one carries a second 16-byte UID.
    let uids = if rec.inst & 1 == 1 { 32 } else { 16 };
    match rec.typ {
        rt::BLIP_PNG | rt::BLIP_JPEG | rt::BLIP_JPEG_CMYK | rt::BLIP_DIB | rt::BLIP_TIFF => {
            let data = rec.body.get(uids + 1..)?; // + tag byte
            if data.is_empty() || data.len() > limit {
                return None;
            }
            match rec.typ {
                rt::BLIP_PNG => Some(Blip { bytes: data.to_vec(), ext: "png", placeholder: false }),
                rt::BLIP_JPEG | rt::BLIP_JPEG_CMYK => Some(Blip { bytes: data.to_vec(), ext: "jpeg", placeholder: false }),
                rt::BLIP_TIFF => Some(Blip { bytes: data.to_vec(), ext: "tiff", placeholder: false }),
                _ => dib_to_png(data, limit, work),
            }
        }
        rt::BLIP_EMF | rt::BLIP_WMF | rt::BLIP_PICT => {
            // OfficeArtMetafileHeader: cbSize, rcBounds, ptSize, cbSave, compression, filter.
            let hdr = rec.body.get(uids..uids + 34)?;
            let cb_size = u32_at(hdr, 0)? as usize;
            let cb_save = u32_at(hdr, 28)? as usize;
            let compression = *hdr.get(32)?;
            let raw = rec.body.get(uids + 34..)?;
            let raw = raw.get(..cb_save.min(raw.len()))?;
            let cap = limit.min(MAX_METAFILE);
            let bytes = if compression == 0 {
                let want = if cb_size > 0 { cb_size.min(cap) } else { cap };
                // The compressed stream is read whole whatever it inflates to: a record that
                // claims to inflate to nothing still costs its input (#3871).
                if !work.charge(want.max(raw.len()), "metafile") {
                    return None;
                }
                miniz_oxide::inflate::decompress_to_vec_zlib_with_limit(raw, want).ok()?
            } else {
                if raw.len() > cap {
                    return None;
                }
                raw.to_vec()
            };
            if bytes.is_empty() {
                return None;
            }
            match rec.typ {
                rt::BLIP_EMF => Some(Blip { bytes, ext: "emf", placeholder: false }),
                rt::BLIP_WMF => Some(Blip { bytes, ext: "wmf", placeholder: false }),
                _ => Some(Blip { bytes, ext: "pict", placeholder: true }),
            }
        }
        _ => None,
    }
}

/// A device-independent bitmap (BITMAPINFOHEADER + palette + pixels) as a PNG: the DIB gets
/// the 14-byte BMP file header it lacks, is decoded with size limits and re-encoded. When the
/// bitmap can't be decoded, or its declared pixels (4 bytes each) don't fit in `work`, the
/// BMP bytes are kept (and render as a grey placeholder).
fn dib_to_png(dib: &[u8], limit: usize, work: &mut Decode) -> Option<Blip> {
    let header = u32_at(dib, 0)? as usize;
    if !(12..=124).contains(&header) {
        return None;
    }
    let (bits, used, compression) =
        if header == 12 { (u16_at(dib, 10)? as usize, 0, 0) } else { (u16_at(dib, 14)? as usize, u32_at(dib, 32)? as usize, u32_at(dib, 16)?) };
    let entry = if header == 12 { 3 } else { 4 };
    let colors = if used > 0 {
        used.min(256)
    } else if bits <= 8 {
        1usize << bits
    } else {
        0
    };
    // BI_BITFIELDS masks follow a 40-byte header.
    let masks = if header == 40 && (compression == 3 || compression == 6) { if compression == 3 { 12 } else { 16 } } else { 0 };
    let off_bits = 14usize.checked_add(header)?.checked_add(colors * entry)?.checked_add(masks)?;
    let file_size = 14usize.checked_add(dib.len()).filter(|&size| size <= limit)?;
    // The declared size is what decoding allocates, however small the (RLE) data is.
    let (w, h) = if header == 12 {
        (u64::from(u16_at(dib, 4)?), u64::from(u16_at(dib, 6)?))
    } else {
        (u64::from(u32_at(dib, 4)?), u64::from((u32_at(dib, 8)? as i32).unsigned_abs()))
    };
    let cost = w.saturating_mul(h).saturating_mul(4).try_into().unwrap_or(usize::MAX);
    // Copying the DIB into a BMP is work too, however few pixels it declares: it is charged
    // before the copy is made (#3871). A bitmap whose pixels don't fit still keeps its BMP
    // bytes as a placeholder, if the copy fits.
    let decode = work.charge(cost.max(dib.len()), "bitmap");
    if !decode && !work.charge(dib.len(), "bitmap") {
        return None;
    }
    let mut bmp = Vec::with_capacity(file_size);
    bmp.extend_from_slice(b"BM");
    bmp.extend_from_slice(&u32::try_from(file_size).ok()?.to_le_bytes());
    bmp.extend_from_slice(&[0, 0, 0, 0]);
    bmp.extend_from_slice(&u32::try_from(off_bits).ok()?.to_le_bytes());
    bmp.extend_from_slice(dib);
    let placeholder = |bmp| Some(Blip { bytes: bmp, ext: "bmp", placeholder: true });
    if !decode {
        return placeholder(bmp);
    }
    let mut reader = image::ImageReader::new(std::io::Cursor::new(&bmp));
    reader.set_format(image::ImageFormat::Bmp);
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(MAX_DIB_SIDE);
    limits.max_image_height = Some(MAX_DIB_SIDE);
    limits.max_alloc = Some((256 << 20).min(limit as u64));
    reader.limits(limits);
    let mut png = PictureWriter { bytes: Vec::new(), limit };
    match reader.decode() {
        Ok(img)
            if image::codecs::png::PngEncoder::new(&mut png).write_image(img.as_bytes(), img.width(), img.height(), img.color().into()).is_ok() =>
        {
            Some(Blip { bytes: png.bytes, ext: "png", placeholder: false })
        }
        _ => placeholder(bmp),
    }
}

/// Cap encoded bytes while the PNG encoder writes, before the buffer can grow.
struct PictureWriter {
    bytes: Vec<u8>,
    limit: usize,
}

impl Write for PictureWriter {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        let Some(end) = self.bytes.len().checked_add(buf.len()).filter(|&end| end <= self.limit) else {
            return Err(std::io::Error::new(std::io::ErrorKind::InvalidData, "picture exceeds remaining media budget"));
        };
        if end > self.bytes.capacity() {
            let new_capacity = self.bytes.capacity().saturating_mul(2).max(end).min(self.limit);
            self.bytes.try_reserve_exact(new_capacity - self.bytes.len()).map_err(std::io::Error::other)?;
        }
        self.bytes.extend_from_slice(buf);
        Ok(buf.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

// ---------------------------------------------------------------------------------------------
// Shapes.

/// The shape properties we use, from `OfficeArtFOPT` and its secondary/tertiary tables
/// ([MS-ODRAW] §2.3).
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Props {
    /// `pib`: 1-based index of the picture in the BLIP store.
    pub(crate) pib: Option<u32>,
    /// Rotation, degrees clockwise.
    pub(crate) rot: f32,
    /// `metroBlob`: the shape as Word 2010 and later draw it, a package.
    pub(crate) drawing: Vec<u8>,
    /// Crop fractions (left, top, right, bottom).
    pub(crate) crop: [f32; 4],
    /// `pictureContrast` and `pictureBrightness`, which VML calls `gain` and `blacklevel`.
    pub(crate) gain: Option<u32>,
    pub(crate) black_level: u32,
    /// `pictureTransparent`, and `fPictureGray` and `fPictureBiLevel`.
    pub(crate) recolor: craft_wordmodel::picfx::Recolor,
    /// `adjustValue` to `adjust4Value`: what the first handles of a preset shape are set to.
    pub(crate) adjust: [Option<i64>; 4],
    pub(crate) fill_color: Option<Rgb>,
    pub(crate) filled: Option<bool>,
    /// `fillType` (MSOFILLTYPE): 0 is one colour.
    pub(crate) fill_type: u32,
    pub(crate) line_color: Option<Rgb>,
    /// Line width in EMUs.
    pub(crate) line_width: Option<u32>,
    pub(crate) line: Option<bool>,
    /// The margins of its text (left, top, right, bottom), EMUs.
    pub(crate) text_inset: [Option<u32>; 4],
    /// `anchorText` (MSOANCHOR) and `txflTextFlow` (MSOTXFL).
    pub(crate) text_anchor: u32,
    pub(crate) text_flow: u32,
    /// `fFitShapeToText`: the shape is as tall as its text.
    pub(crate) fit_text: bool,
    /// `WrapText` ([MS-ODRAW] §2.3.21.5) is `msowrapNone`.
    pub(crate) no_wrap: bool,
    /// `lineDashing` (MSOLINEDASHING).
    pub(crate) dash: u32,
    /// The arrowhead at a line's start and end (MSOLINEEND), and their widths and lengths
    /// (MSOLINEENDWIDTH, MSOLINEENDLENGTH; medium when not given).
    pub(crate) arrowheads: [u32; 2],
    pub(crate) arrow_sizes: [[Option<u32>; 2]; 2],
    /// `posh`/`posrelh`/`posv`/`posrelv`: alignment and reference frame (Word 2000 and later).
    pub(crate) posh: Option<u32>,
    pub(crate) posrelh: Option<u32>,
    pub(crate) posv: Option<u32>,
    pub(crate) posrelv: Option<u32>,
    /// Distance from wrapped text (left, top, right, bottom), EMUs.
    pub(crate) wrap_dist: [Option<u32>; 4],
    /// `fLayoutInCell` of the Group Shape Boolean Properties, when its use bit is set: Layout in
    /// table cell (None = the default, on).
    pub(crate) layout_in_cell: Option<bool>,
    /// Behind the document's text, for shapes that say so.
    pub(crate) behind: Option<bool>,
    /// `fShadow`, and how the shadow is: its `shadowColor` as the file gives it, its opacity (0 to
    /// 1), how far it falls to the right and down, and its softness, in EMUs.
    pub(crate) shadow: bool,
    pub(crate) shadow_color: Option<u32>,
    pub(crate) shadow_opacity: Option<f32>,
    pub(crate) shadow_offset: [Option<i32>; 2],
    pub(crate) shadow_softness: u32,
    /// `f3D`: it is drawn as a solid, which isn't read further.
    pub(crate) solid_3d: bool,
    /// `wzDescription`: the alternative text, and `wzName`.
    pub(crate) alt: String,
    pub(crate) name: String,
    /// WordArt ([MS-ODRAW] §2.3.22): `gtextUNICODE`, `gtextFont` and whether its letters are bold
    /// and italic.
    pub(crate) art: String,
    pub(crate) art_font: String,
    pub(crate) art_bold: bool,
    /// `gtextAlign`: 2 to the left, 3 to the right, mostly in the middle.
    pub(crate) art_align: u32,
    pub(crate) art_italic: bool,
    /// `fillOpacity`, 0 to 1.
    pub(crate) fill_opacity: Option<f32>,
    /// The other end of a gradient: its colour and opacity, which way it runs (degrees), how far
    /// along the other colour stands (percent), its centre (parts of the shape) and, instead of
    /// two colours, those it goes through (`fillShadeColors`) with their places.
    pub(crate) fill_back: Option<Rgb>,
    /// That colour as a shade of the first: whether darker, and how much of it is left.
    pub(crate) fill_shade: Option<(bool, u8)>,
    pub(crate) fill_back_opacity: Option<f32>,
    pub(crate) fill_angle: f32,
    pub(crate) fill_focus: i32,
    pub(crate) fill_centre: [f32; 2],
    pub(crate) fill_shades: Vec<(Rgb, f32)>,
    /// `fillBlip`: the picture that fills the shape, by its place in the BLIP store.
    pub(crate) fill_pib: Option<u32>,
    pub(crate) path: Drawn,
}

/// A shape drawn point by point: its Geometry properties ([MS-ODRAW] §2.3.6).
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Drawn {
    /// `geoLeft`, `geoTop`, `geoRight`, `geoBottom`: the space its points are in.
    pub(crate) space: [i32; 4],
    /// `shapePath` (MSOSHAPEPATH): how the points are joined when nothing else says so.
    pub(crate) join: u32,
    pub(crate) points: Vec<[i32; 2]>,
    /// `pSegmentInfo` (MSOPATHINFO): what each run of points is.
    pub(crate) segments: Vec<u16>,
}

impl Default for Drawn {
    fn default() -> Self {
        Drawn { space: [0, 0, 21_600, 21_600], join: 1, points: Vec::new(), segments: Vec::new() }
    }
}

/// Most colours of a gradient kept.
const MAX_SHADES: usize = 64;

/// The elements of an `IMsoArray` and their size (§2.2.51): count, count allocated, size, data.
fn array(data: &[u8]) -> Option<(&[u8], usize)> {
    let n = u16_at(data, 0)? as usize;
    // 0xFFF0 stands for points of two 16-bit numbers.
    let cb = match u16_at(data, 4)? {
        0xFFF0 => 4,
        cb => cb as usize,
    };
    let items = data.get(6..)?;
    Some((items.get(..n * cb).unwrap_or(items), cb))
}

/// Whether property `pid` is an array. Its length is often given without the 6 bytes before the
/// elements, which are there all the same.
fn is_array(pid: u16) -> bool {
    matches!(pid, 0x0145 | 0x0146 | 0x0151 | 0x0152 | 0x0155..=0x0158 | 0x0197 | 0x01CF | 0x0383)
}

impl Drawn {
    fn read_points(&mut self, data: &[u8]) {
        let Some((items, cb)) = array(data) else { return };
        self.points = match cb {
            4 => items.as_chunks::<4>().0.iter().map(|c| [[c[0], c[1]], [c[2], c[3]]].map(|v| i16::from_le_bytes(v).into())).collect(),
            8 => items.as_chunks::<8>().0.iter().map(|c| [[c[0], c[1], c[2], c[3]], [c[4], c[5], c[6], c[7]]].map(i32::from_le_bytes)).collect(),
            _ => Vec::new(),
        };
    }

    fn read_segments(&mut self, data: &[u8]) {
        if let Some((items, 2)) = array(data) {
            self.segments = items.as_chunks::<2>().0.iter().map(|c| u16::from_le_bytes(*c)).collect();
        }
    }

    /// Its figures as path commands (`M`, `L`, `C`, `Z`), from the corner of their space, and
    /// whether each is filled and has an outline. `None` with no points, or when a part of it is an
    /// arc or comes from a formula: better left out than drawn wrong.
    pub(crate) fn figures(&self) -> Option<Vec<(String, bool, bool)>> {
        // Numbers this low name a formula.
        if self.points.is_empty() || self.points.as_flattened().iter().any(|v| *v < i32::MIN + 0x1_0000) {
            return None;
        }
        let mut points = self.points.iter();
        let mut out = Vec::new();
        let (mut d, mut fill, mut line) = (String::new(), true, true);
        let mut add = |d: &mut String, op: char, n: usize| {
            for (i, [x, y]) in points.by_ref().take(n).enumerate() {
                if i == 0 {
                    d.push(op);
                }
                let [x, y] = [i64::from(*x) - i64::from(self.space[0]), i64::from(*y) - i64::from(self.space[1])];
                d.push_str(&format!(" {x} {y}"));
            }
        };
        if self.segments.is_empty() {
            let rest = self.points.len() - 1;
            add(&mut d, 'M', 1);
            add(&mut d, if matches!(self.join, 2 | 3) { 'C' } else { 'L' }, rest);
            if matches!(self.join, 1 | 3) {
                d.push('Z');
            }
        }
        for &info in &self.segments {
            let n = usize::from(info & 0x1FFF).max(1);
            match info >> 13 {
                0 => add(&mut d, 'L', n),
                1 => add(&mut d, 'C', 3 * n),
                2 => add(&mut d, 'M', 1),
                3 => d.push('Z'),
                4 => {
                    out.push((std::mem::take(&mut d), fill, line));
                    (fill, line) = (true, true);
                }
                _ => match (info >> 8) & 0x1F {
                    10 => fill = false,
                    11 => line = false,
                    // How the points were put there (§2.4.20), for who edits them.
                    12.. => {}
                    _ => return None,
                },
            }
        }
        out.push((d, fill, line));
        out.retain(|(d, ..)| !d.is_empty());
        Some(out)
    }
}

impl Props {
    /// Apply one property table (`OfficeArtFOPT` or a secondary/tertiary one): `count` 6-byte
    /// entries, then the complex data of the entries flagged complex, in order.
    /// The `MSOSHADECOLOR`s of a gradient: a colour and where it stands, 16.16.
    fn read_shades(&mut self, data: &[u8]) {
        let Some((items, 8)) = array(data) else { return };
        let each = items.as_chunks::<8>().0.iter().take(MAX_SHADES);
        self.fill_shades = each
            .filter_map(|c| {
                let [colour, at] = [[c[0], c[1], c[2], c[3]], [c[4], c[5], c[6], c[7]]].map(u32::from_le_bytes);
                Some((color(colour)?, (at as f32 / 65_536.0).clamp(0.0, 1.0)))
            })
            .collect();
    }

    pub(crate) fn apply(&mut self, body: &[u8], count: u16) {
        let n = (count as usize).min(body.len() / 6);
        let mut complex_at = n * 6;
        for i in 0..n {
            let Some(opid) = u16_at(body, i * 6) else { break };
            let Some(op) = u32_at(body, i * 6 + 2) else { break };
            let pid = opid & 0x3FFF;
            if opid & 0x8000 != 0 {
                let start = complex_at;
                complex_at = complex_at.saturating_add(op as usize);
                if is_array(pid) && op > 0 {
                    let rest = body.get(start..).unwrap_or_default();
                    if array(rest).is_some_and(|(items, _)| items.len() == op as usize) {
                        complex_at = complex_at.saturating_add(6);
                    }
                    let data = rest.get(..complex_at - start).unwrap_or(rest);
                    match pid {
                        0x0145 => self.path.read_points(data),
                        0x0146 => self.path.read_segments(data),
                        0x0197 => self.read_shades(data),
                        _ => {}
                    }
                }
                if pid == 0x03A9 {
                    self.drawing = body.get(start..complex_at.min(body.len())).unwrap_or_default().to_vec();
                }
                let text = match pid {
                    0x00C0 => Some(&mut self.art),
                    0x00C5 => Some(&mut self.art_font),
                    0x0380 => Some(&mut self.name),
                    0x0381 => Some(&mut self.alt),
                    _ => None,
                };
                if let Some(text) = text {
                    let end = complex_at.min(body.len());
                    if let Some(data) = body.get(start..end) {
                        let units: Vec<u16> =
                            data.as_chunks::<2>().0.iter().map(|c| u16::from_le_bytes(*c)).take_while(|u| *u != 0).take(4096).collect();
                        *text = String::from_utf16_lossy(&units);
                    }
                }
                continue;
            }
            let fixed = |v: u32| (v as i32) as f32 / 65_536.0;
            match pid {
                0x0004 => self.rot = fixed(op),
                0x0081..=0x0084 => self.text_inset[(pid - 0x0081) as usize] = Some(op),
                0x0085 => self.no_wrap = op == 2,
                0x0087 => self.text_anchor = op,
                0x0088 => self.text_flow = op,
                // fFitShapeToText (bit 1) is valid when fUsefFitShapeToText (bit 17) is set.
                0x00BF if op & (1 << 17) != 0 => self.fit_text = op & (1 << 1) != 0,
                0x00BF => {}
                0x00C2 => self.art_align = op,
                // fItalic (bit 4) and fBold (bit 5) are valid when bits 20 and 21 are set.
                0x00FF => {
                    self.art_italic = op & (1 << 20 | 1 << 4) == 1 << 20 | 1 << 4;
                    self.art_bold = op & (1 << 21 | 1 << 5) == 1 << 21 | 1 << 5;
                }
                0x0100..=0x0103 => {
                    // cropFromTop, cropFromBottom, cropFromLeft, cropFromRight.
                    let slot = [1, 3, 0, 2][(pid - 0x0100) as usize];
                    let v = fixed(op);
                    self.crop[slot] = if v.is_finite() { v.clamp(0.0, 0.99) } else { 0.0 };
                }
                0x0104 => self.pib = Some(op),
                0x0107 => self.recolor.clear = color(op),
                0x0108 => self.gain = Some(op),
                0x0109 => self.black_level = op,
                // fPictureBiLevel (bit 1) and fPictureGray (bit 2) are valid with bits 17 and 18.
                0x013F => {
                    self.recolor.black_white = (op & (1 << 17 | 1 << 1) == 1 << 17 | 1 << 1).then_some(50_000);
                    self.recolor.gray = op & (1 << 18 | 1 << 2) == 1 << 18 | 1 << 2;
                }
                0x0140..=0x0143 => self.path.space[(pid - 0x0140) as usize] = op as i32,
                0x0144 => self.path.join = op,
                0x0147..=0x014A => self.adjust[(pid - 0x0147) as usize] = Some(i64::from(op as i32)),
                0x0180 => self.fill_type = op,
                0x0181 => self.fill_color = color(op),
                0x0182 => self.fill_opacity = Some(fixed(op).clamp(0.0, 1.0)),
                // A colour taken from the shape's own fill (0xF0), darkened (1) or lightened (2).
                0x0183 => match op.to_le_bytes() {
                    [0xF0, way @ (1 | 2), amount, 0x10] => self.fill_shade = Some((way == 1, amount)),
                    _ => self.fill_back = color(op),
                },
                0x0184 => self.fill_back_opacity = Some(fixed(op).clamp(0.0, 1.0)),
                0x0186 => self.fill_pib = Some(op),
                0x018B => self.fill_angle = fixed(op),
                0x018C => self.fill_focus = op as i32,
                0x018D | 0x018E => self.fill_centre[(pid - 0x018D) as usize] = fixed(op).clamp(0.0, 1.0),
                // fFilled (bit 4) is valid when fUsefFilled (bit 20) is set.
                0x01BF if op & (1 << 20) != 0 => self.filled = Some(op & (1 << 4) != 0),
                0x01BF => {}
                0x01C0 => self.line_color = color(op),
                0x01CB => self.line_width = Some(op),
                0x01CE => self.dash = op,
                0x01D0 | 0x01D1 => self.arrowheads[(pid - 0x01D0) as usize] = op,
                0x01D2..=0x01D5 => self.arrow_sizes[usize::from((pid - 0x01D2) / 2)][usize::from((pid - 0x01D2) % 2)] = Some(op),
                // fLine (bit 3) is valid when fUsefLine (bit 19) is set.
                0x01FF if op & (1 << 19) != 0 => self.line = Some(op & (1 << 3) != 0),
                0x01FF => {}
                0x0201 => self.shadow_color = Some(op),
                0x0204 => self.shadow_opacity = Some(fixed(op).clamp(0.0, 1.0)),
                0x0205 | 0x0206 => self.shadow_offset[usize::from(pid - 0x0205)] = Some(op as i32),
                0x021C => self.shadow_softness = op,
                // fShadow (bit 1) is valid with fUsefShadow (bit 17), f3D (bit 3) with fUsef3D (bit 19).
                0x023F if op & (1 << 17) != 0 => self.shadow = op & (1 << 1) != 0,
                0x02BF if op & (1 << 19) != 0 => self.solid_3d = op & (1 << 3) != 0,
                0x0384..=0x0387 => self.wrap_dist[(pid - 0x0384) as usize] = Some(op),
                0x038F => self.posh = Some(op),
                0x0390 => self.posrelh = Some(op),
                0x0391 => self.posv = Some(op),
                0x0392 => self.posrelv = Some(op),
                // Group Shape Boolean Properties: fLayoutInCell (bit 15) is valid when
                // fUsefLayoutInCell (bit 31) is set.
                // So are fBehindDocument (bit 5) and fUsefBehindDocument (bit 21).
                0x03BF => {
                    if op & (1 << 31) != 0 {
                        self.layout_in_cell = Some(op & (1 << 15) != 0);
                    }
                    if op & (1 << 21) != 0 {
                        self.behind = Some(op & (1 << 5) != 0);
                    }
                }
                _ => {}
            }
        }
    }
}

impl Props {
    /// What the picture's colours go through before they are drawn.
    pub(crate) fn picture_effects(&self) -> craft_wordmodel::picfx::PicFx {
        let fixed = |v: u32| f64::from(v as i32) / 65_536.0;
        let fx = craft_wordmodel::picfx::PicFx::from_vml(self.gain.map_or(1.0, fixed), fixed(self.black_level));
        craft_wordmodel::picfx::PicFx { recolor: self.recolor, ..fx }
    }
}

/// An `OfficeArtCOLORREF` holding a literal RGB value (palette, scheme and system colour
/// references are not resolved).
pub(crate) fn color(v: u32) -> Option<Rgb> {
    let [r, g, b, flags] = v.to_le_bytes();
    // fPaletteIndex, fSchemeIndex, fSysIndex.
    if flags & 0x19 != 0 {
        return None;
    }
    Some(Rgb(r, g, b))
}

/// One shape (`OfficeArtSpContainer`).
#[derive(Clone, Debug, Default)]
pub(crate) struct Sp {
    pub(crate) spid: u32,
    /// Shape type (`MSOSPT`), from the FSP's instance.
    pub(crate) spt: u16,
    /// FSP flags: fGroup, fChild, fPatriarch, fDeleted, fOleShape, fHaveMaster, fFlipH, fFlipV…
    pub(crate) flags: u32,
    pub(crate) props: Props,
    /// `OfficeArtChildAnchor` (left, top, right, bottom) in the parent group's space.
    pub(crate) child: Option<[i32; 4]>,
    /// `OfficeArtFSPGR`: a group's own coordinate space.
    pub(crate) group_space: Option<[i32; 4]>,
    /// Has an `OfficeArtClientTextbox` (its text is in the text box story).
    pub(crate) textbox: bool,
    /// Its place among the drawing's shapes, from 1: each is drawn over those before it.
    pub(crate) z: u32,
}

impl Sp {
    /// How it is turned and mirrored.
    pub(crate) fn spin(&self) -> craft_wordmodel::geom::Spin {
        craft_wordmodel::geom::Spin::from_vml(self.props.rot, self.flip_h(), self.flip_v())
    }

    pub(crate) fn flip_h(&self) -> bool {
        self.flags & (1 << 6) != 0
    }
    pub(crate) fn flip_v(&self) -> bool {
        self.flags & (1 << 7) != 0
    }
    /// `fBackground`: the background of the document, not one of its shapes.
    fn background(&self) -> bool {
        self.flags & (1 << 10) != 0
    }
    fn deleted(&self) -> bool {
        self.flags & (1 << 3) != 0
    }
}

/// A shape or a group of shapes.
#[derive(Clone, Debug)]
pub(crate) enum Node {
    Shape(Sp),
    /// A group: its own shape record (FSPGR, anchor) and members.
    Group(Sp, Vec<Node>),
}

impl Node {
    pub(crate) fn sp(&self) -> &Sp {
        match self {
            Node::Shape(sp) | Node::Group(sp, _) => sp,
        }
    }
}

/// Parse one `OfficeArtSpContainer`.
pub(crate) fn shape(body: &[u8], budget: &mut usize) -> Sp {
    let mut sp = Sp::default();
    for rec in children(body, budget) {
        match rec.typ {
            rt::FSP => {
                sp.spt = rec.inst;
                sp.spid = u32_at(rec.body, 0).unwrap_or(0);
                sp.flags = u32_at(rec.body, 4).unwrap_or(0);
            }
            rt::FOPT | rt::SECONDARY_FOPT | rt::TERTIARY_FOPT => sp.props.apply(rec.body, rec.inst),
            rt::FSPGR | rt::CHILD_ANCHOR => {
                let r = [0, 4, 8, 12].map(|o| i32_at(rec.body, o));
                if let [Some(l), Some(t), Some(r), Some(b)] = r {
                    if rec.typ == rt::FSPGR {
                        sp.group_space = Some([l, t, r, b]);
                    } else {
                        sp.child = Some([l, t, r, b]);
                    }
                }
            }
            rt::CLIENT_TEXTBOX => sp.textbox = true,
            _ => {}
        }
    }
    sp
}

/// Parse an `OfficeArtSpgrContainer`: the first shape is the group itself, the rest its members.
fn group(body: &[u8], depth: usize, budget: &mut usize) -> Option<Node> {
    let recs = children(body, budget);
    let mut it = recs.iter();
    let head = it.find(|r| r.typ == rt::SP_CONTAINER).map(|r| shape(r.body, budget))?;
    let mut members = Vec::new();
    for rec in it {
        if let Some(n) = node(rec, depth + 1, budget) {
            members.push(n);
        }
    }
    Some(Node::Group(head, members))
}

/// A shape or group record as a node (`None` for other records, deleted shapes or past the
/// depth cap).
fn node(rec: &Rec, depth: usize, budget: &mut usize) -> Option<Node> {
    match rec.typ {
        rt::SP_CONTAINER => Some(shape(rec.body, budget)).filter(|s| !s.deleted()).map(Node::Shape),
        rt::SPGR_CONTAINER if depth < MAX_DEPTH => group(rec.body, depth, budget),
        _ => None,
    }
}

/// The document's drawings: the BLIP store and the top-level shapes of each drawing by spid.
#[derive(Default)]
pub(crate) struct Content<'a> {
    /// `OfficeArtFBSE` bodies, in BLIP store order (`pib` 1 = the first).
    pub(crate) bstore: Vec<&'a [u8]>,
    /// The main document's shapes (`dgglbl` 0) and the headers' (`dgglbl` 1), by spid.
    pub(crate) main: HashMap<u32, Node>,
    pub(crate) header: HashMap<u32, Node>,
    /// The shape behind every page, which gives them their colour.
    pub(crate) background: Option<Sp>,
}

/// Parse `OfficeArtContent` (the `fcDggInfo` blob of the Table stream): an
/// `OfficeArtDggContainer` followed by (`dgglbl`, `OfficeArtDgContainer`) drawings.
pub(crate) fn content(blob: &[u8]) -> Content<'_> {
    let mut out = Content::default();
    let mut budget = MAX_RECORDS;
    let Some((dgg, mut at)) = record(blob) else { return out };
    if dgg.typ == rt::DGG_CONTAINER {
        for rec in children(dgg.body, &mut budget) {
            if rec.typ == rt::BSTORE_CONTAINER {
                out.bstore = children(rec.body, &mut budget).into_iter().filter(|r| r.typ == rt::FBSE).map(|r| r.body).take(MAX_BSE).collect();
            }
        }
    }
    for _ in 0..MAX_DRAWINGS {
        let Some(&label) = blob.get(at) else { break };
        let Some((dg, used)) = blob.get(at + 1..).and_then(record) else { break };
        at = at.saturating_add(1 + used);
        if dg.typ != rt::DG_CONTAINER {
            continue;
        }
        let into = if label == 0 { &mut out.main } else { &mut out.header };
        for rec in children(dg.body, &mut budget) {
            if rec.typ == rt::SP_CONTAINER && label == 0 && out.background.is_none() {
                out.background = Some(shape(rec.body, &mut budget)).filter(Sp::background);
            }
            if rec.typ != rt::SPGR_CONTAINER {
                continue;
            }
            // The top group: its first shape is the patriarch; the members are the drawing's shapes.
            if let Some(Node::Group(_, members)) = group(rec.body, 0, &mut budget) {
                for (i, mut n) in members.into_iter().enumerate() {
                    let (Node::Shape(sp) | Node::Group(sp, _)) = &mut n;
                    sp.z = i as u32 + 1;
                    into.entry(n.sp().spid).or_insert(n);
                }
            }
        }
    }
    out
}
