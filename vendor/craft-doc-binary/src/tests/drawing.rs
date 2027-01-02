//! Pictures and drawings: OfficeArt records ([MS-ODRAW]) hand-built for these tests from the
//! specification, with tiny pictures generated in code. No file produced by Word is used.

use craft_wordmodel::fill::Fill;
use craft_wordmodel::para::{Anchor, InlineObject, ShapeKind, Wrap};
use craft_wordmodel::props::{Rgb, TextColor};
use proptest::prelude::*;

use super::{StructSpec, grpprl, plc, read, struct_doc, structured_spec};
use crate::officeart;

/// One OfficeArt record: header (recVer, recInstance, recType, recLen) + body.
fn rec(ver: u16, inst: u16, typ: u16, body: &[u8]) -> Vec<u8> {
    let vi = (inst << 4) | (ver & 0xF);
    [vi.to_le_bytes().as_slice(), &typ.to_le_bytes(), &(body.len() as u32).to_le_bytes(), body].concat()
}

fn container(typ: u16, kids: &[Vec<u8>]) -> Vec<u8> {
    rec(0xF, 0, typ, &kids.concat())
}

/// `OfficeArtFSP`: shape type, spid, flags.
fn fsp(spt: u16, spid: u32, flags: u32) -> Vec<u8> {
    rec(2, spt, 0xF00A, &[spid.to_le_bytes(), flags.to_le_bytes()].concat())
}

/// `OfficeArtFOPT` with simple properties and complex ones (data appended in order).
fn fopt(simple: &[(u16, u32)], complex: &[(u16, Vec<u8>)]) -> Vec<u8> {
    let mut body = Vec::new();
    for (pid, op) in simple {
        body.extend_from_slice(&pid.to_le_bytes());
        body.extend_from_slice(&op.to_le_bytes());
    }
    for (pid, data) in complex {
        body.extend_from_slice(&(pid | 0x8000).to_le_bytes());
        body.extend_from_slice(&(data.len() as u32).to_le_bytes());
    }
    for (_, data) in complex {
        body.extend_from_slice(data);
    }
    rec(3, (simple.len() + complex.len()) as u16, 0xF00B, &body)
}

/// A shape container with the given records.
fn sp(kids: &[Vec<u8>]) -> Vec<u8> {
    container(0xF004, kids)
}

/// A real 2×2 PNG.
fn tiny_png() -> Vec<u8> {
    let img = image::RgbaImage::from_pixel(2, 2, image::Rgba([10, 20, 30, 255]));
    let mut out = Vec::new();
    img.write_to(&mut std::io::Cursor::new(&mut out), image::ImageFormat::Png).unwrap();
    out
}

/// `OfficeArtBlipPNG` (one UID, tag) and the `OfficeArtFBSE` embedding it.
fn fbse_png(png: &[u8]) -> Vec<u8> {
    let blip = rec(0, 0x6E0, 0xF01E, &[[0u8; 16].as_slice(), &[0xFF], png].concat());
    let mut body = vec![6u8, 6];
    body.extend_from_slice(&[0u8; 16]); // rgbUid
    body.extend_from_slice(&0u16.to_le_bytes()); // tag
    body.extend_from_slice(&(blip.len() as u32).to_le_bytes()); // size
    body.extend_from_slice(&1u32.to_le_bytes()); // cRef
    body.extend_from_slice(&0u32.to_le_bytes()); // foDelay
    body.extend_from_slice(&[0, 0, 0, 0]); // unused1, cbName, unused2, unused3
    body.extend_from_slice(&blip);
    rec(2, 6, 0xF007, &body)
}

/// UTF-16LE, NUL-terminated (a complex string property).
fn wz(s: &str) -> Vec<u8> {
    s.encode_utf16().chain([0]).flat_map(u16::to_le_bytes).collect()
}

/// A `Spa` (26 bytes): spid, bounds in twips, flags, cTxbx.
fn spa(spid: u32, [l, t, r, b]: [i32; 4], flags: u16) -> Vec<u8> {
    [spid.to_le_bytes().as_slice(), &l.to_le_bytes(), &t.to_le_bytes(), &r.to_le_bytes(), &b.to_le_bytes(), &flags.to_le_bytes(), &0u32.to_le_bytes()]
        .concat()
}

/// `Spa` flags from bx, by, wr and fBelowText.
fn spa_flags(bx: u16, by: u16, wr: u16, below: bool) -> u16 {
    (bx << 1) | (by << 3) | (wr << 5) | (u16::from(below) << 14)
}

/// `OfficeArtContent`: a DggContainer holding a BLIP store, then one main-document drawing.
fn art_content(fbses: &[Vec<u8>], shapes: &[Vec<u8>]) -> Vec<u8> {
    let bstore = rec(0xF, fbses.len() as u16, 0xF001, &fbses.concat());
    let dgg = container(0xF000, &[bstore]);
    let patriarch = sp(&[fsp(0, 1024, 0b101)]);
    let spgr = container(0xF003, &[[patriarch].as_slice(), shapes].concat());
    let dg = container(0xF002, &[rec(0, 1, 0xF008, &[0u8; 8]), spgr]);
    [dgg, vec![0u8], dg].concat()
}

/// A PICF for an inline OfficeArt picture: `MM_SHAPE`, 1 × 0.5 inch goal size at 100 %.
fn picf_shape(rest: &[u8]) -> Vec<u8> {
    let mut picf = vec![0u8; 0x44];
    picf[0..4].copy_from_slice(&((0x44 + rest.len()) as u32).to_le_bytes());
    picf[4..6].copy_from_slice(&0x44u16.to_le_bytes());
    picf[6..8].copy_from_slice(&0x0064u16.to_le_bytes()); // mfpf.mm = MM_SHAPE
    picf[28..30].copy_from_slice(&1440i16.to_le_bytes());
    picf[30..32].copy_from_slice(&720i16.to_le_bytes());
    picf[32..34].copy_from_slice(&1000u16.to_le_bytes());
    picf[34..36].copy_from_slice(&1000u16.to_le_bytes());
    [picf.as_slice(), rest].concat()
}

/// WordArt in line with text, Word 97's way: letters, not a picture.
#[test]
fn word_art_in_line_with_text_keeps_its_letters() {
    let data = picf_shape(&sp(&[fsp(136, 1026, 0xA00), fopt(&[], &[(0x00C0, wz("Top\r\nTips"))])]));
    let text = "A\u{1}B\r";
    let spec = StructSpec { text, data_stream: data, chpx_runs: vec![(0, grpprl(&[(0x6A03, &0u32.to_le_bytes())]))], ..structured_spec(text, 4) };
    let doc = read(&struct_doc(&spec)).expect("opens");
    let p = doc.body.first().and_then(|b| b.as_para()).expect("para");
    let [InlineObject::Shape { float, story: Some(story), .. }] = &p.objects[..] else { panic!("{:?}", p.objects) };
    assert_eq!(float.wrap, Wrap::Inline);
    let letters = doc.parts[story].blocks.first().and_then(|b| b.as_para()).expect("letters");
    assert_eq!((letters.text.as_str(), letters.props.align), ("Top\nTips", Some(craft_wordmodel::props::Align::Center)));
}

/// Where a shape's handles were moved to: 21600ths of its frame, unlike DrawingML's.
#[test]
fn a_shape_keeps_its_proportions() {
    let shape = |spt: u16, handles: &[(u16, u32)]| {
        let art = art_content(&[], &[sp(&[fsp(spt, 1026, 0xA00), fopt(handles, &[])])]);
        let spas = plc(&[0, 2], &spa(1026, [0, 0, 4000, 1000], spa_flags(2, 2, 3, false)));
        let text = "\u{8}\r";
        let doc = read(&struct_doc(&StructSpec { text, extra_pairs: vec![(40, spas), (50, art)], ..structured_spec(text, 2) })).expect("opens");
        let p = doc.body.first().and_then(|b| b.as_para()).expect("para");
        let Some(InlineObject::Shape { freeform, extra, .. }) = p.objects.first().cloned() else { panic!("{:?}", p.objects) };
        (freeform, extra)
    };
    assert_eq!(shape(2, &[]).1.corner, None);
    assert_eq!(shape(2, &[(0x0147, 2160)]).1.corner, Some(10_000));
    // An arrow 200 pt long and 50 pt high, its head from three quarters of the way.
    let (drawn, extra) = shape(13, &[]);
    let drawn = drawn.expect("its own outline");
    let xs: Vec<f32> = drawn.paths[0].pts.iter().map(|p| p[0]).collect();
    assert!(xs.iter().any(|x| (x - 150.0).abs() < 0.1), "{xs:?}");
    assert!(extra.preset.is_some_and(|p| p.contains("rightArrow")));
}

#[test]
fn inline_officeart_picture_with_crop_and_alt_text() {
    let png = tiny_png();
    // A picture frame whose pib names the first FBSE that follows it, a quarter cropped
    // off the left, with alt text.
    let shape = sp(&[fsp(75, 1025, 0xA00), fopt(&[(0x0102, 0x4000), (0x0104, 1)], &[(0x0381, wz("Logo"))])]);
    let data = picf_shape(&[shape, fbse_png(&png)].concat());
    let text = "Pic\u{1}!\r";
    let ccp = text.chars().count() as u32;
    let spec = StructSpec { text, data_stream: data, chpx_runs: vec![(0, grpprl(&[(0x6A03, &0u32.to_le_bytes())]))], ..structured_spec(text, ccp) };
    let doc = read(&struct_doc(&spec)).expect("opens");
    let p0 = doc.body.first().and_then(|b| b.as_para()).expect("para");
    assert_eq!(p0.text, "Pic\u{FFFC}!");
    let Some(InlineObject::Image { media, w, h, alt, crop, float, .. }) = p0.objects.first() else { panic!("no image: {:?}", p0.objects) };
    // The scale (100 %) is that of what is left, against the whole picture's 72 × 36 pt: where
    // Word broke the pages of letters with a cropped signature.
    assert_eq!((*w, *h), (72.0, 36.0));
    assert_eq!(*crop, [0.25, 0.0, 0.0, 0.0]);
    assert_eq!(alt, "Logo");
    assert_eq!(float.wrap, Wrap::Inline);
    assert_eq!(doc.media.get(media).map(|b| b.as_slice()), Some(png.as_slice()));
}

/// The logos of real letters are kept in colour and shown in grey.
#[test]
fn an_inline_picture_keeps_its_changes_of_colour() {
    let fx = |props: &[(u16, u32)]| {
        let shape = sp(&[fsp(75, 1025, 0xA00), fopt(&[&[(0x0104, 1)], props].concat(), &[])]);
        let data = picf_shape(&[shape, fbse_png(&tiny_png())].concat());
        let chpx_runs = vec![(0, grpprl(&[(0x6A03, &0u32.to_le_bytes())]))];
        let doc = read(&struct_doc(&StructSpec { text: "\u{1}\r", data_stream: data, chpx_runs, ..structured_spec("\u{1}\r", 2) })).expect("opens");
        match doc.body[0].as_para().expect("para").objects.first() {
            Some(InlineObject::Image { fx, .. }) => fx.clone(),
            o => panic!("no image: {o:?}"),
        }
    };
    assert_eq!(fx(&[(0x013F, 0x0006_0000)]), Default::default(), "both said to be off");
    assert!(fx(&[(0x013F, 0x0006_0004)]).recolor.gray);
    assert!(fx(&[(0x013F, 0x0006_0002)]).recolor.black_white.is_some());
    assert_eq!(fx(&[(0x0107, 0x0000_00FF)]).recolor.clear, Some(Rgb(255, 0, 0)));
    let washed = fx(&[(0x0108, 19_661), (0x0109, 22_938)]);
    assert!(washed.bright > 0 && washed.contrast < 0, "{washed:?}");
}

#[test]
fn floating_picture_from_the_blip_store_keeps_position_and_wrap() {
    let png = tiny_png();
    let pic = sp(&[fsp(75, 1025, 0xA00), fopt(&[(0x0104, 1)], &[])]);
    let art = art_content(&[fbse_png(&png)], &[pic]);
    // Two inches by one, 1" from the page's left edge and 0.5" below the top margin; square wrap.
    let spas = plc(&[1, 3], &spa(1025, [1440, 720, 4320, 2160], spa_flags(1, 0, 2, false)));
    let text = "A\u{8}B\r";
    let ccp = text.chars().count() as u32;
    let spec = StructSpec { text, extra_pairs: vec![(40, spas), (50, art)], ..structured_spec(text, ccp) };
    let doc = read(&struct_doc(&spec)).expect("opens");
    let p0 = doc.body.first().and_then(|b| b.as_para()).expect("para");
    assert_eq!(p0.text, "A\u{FFFC}B");
    let Some(InlineObject::Image { media, w, h, float, .. }) = p0.objects.first() else { panic!("no image: {:?}", p0.objects) };
    assert_eq!((*w, *h), (144.0, 72.0));
    assert_eq!((float.wrap, float.h_rel, float.v_rel, float.x, float.y), (Wrap::Square, Anchor::Page, Anchor::Margin, 72.0, 36.0));
    assert_eq!(doc.media.get(media).map(|b| b.as_slice()), Some(png.as_slice()));
}

/// Layout in table cell is `fLayoutInCell` (bit 15) of the Group Shape Boolean Properties
/// (0x03BF), valid when `fUsefLayoutInCell` (bit 31) is set; otherwise it's on, its default
/// ([MS-ODRAW] §2.3.4.44). Off, the shape is placed outside the cell it is anchored in.
#[test]
fn layout_in_table_cell_off_places_the_shape_outside_its_cell() {
    let png = tiny_png();
    for (bools, outside) in [
        (None, false),
        (Some(0x8000_0000), true),
        // fAllowOverlap and its use bit set as well, as Word writes them.
        (Some(0x8200_0200), true),
        (Some(0x8000_8000), false),
        // The flag off but its use bit clear: the default, on.
        (Some(0x0000_0000), false),
        (Some(0x0200_0200), false),
    ] {
        let mut props = vec![(0x0104, 1)];
        props.extend(bools.map(|b| (0x03BF, b)));
        let pic = sp(&[fsp(75, 1025, 0xA00), fopt(&props, &[])]);
        let art = art_content(&[fbse_png(&png)], &[pic]);
        let spas = plc(&[1, 3], &spa(1025, [1440, 720, 4320, 2160], spa_flags(2, 2, 1, false)));
        let text = "A\u{8}B\r";
        let ccp = text.chars().count() as u32;
        let spec = StructSpec { text, extra_pairs: vec![(40, spas), (50, art)], ..structured_spec(text, ccp) };
        let doc = read(&struct_doc(&spec)).expect("opens");
        let p0 = doc.body.first().and_then(|b| b.as_para()).expect("para");
        let Some(InlineObject::Image { float, .. }) = p0.objects.first() else { panic!("no image: {:?}", p0.objects) };
        assert_eq!((float.outside_cell, float.wrap), (outside, Wrap::TopAndBottom), "{bools:?}");
    }
}

/// A shape's own fBehindDocument says whether it is behind the text, whatever fBelowText its
/// anchor has: Word can leave that one off, and a page's frame then hid the page's text.
#[test]
fn a_shape_says_itself_that_it_is_behind_the_text() {
    for (own, below, wr, wrap, behind) in [
        (Some(0x0020_0020), false, 3, Wrap::BehindText, false),
        (Some(0x0020_0000), true, 3, Wrap::InFrontOfText, false),
        (None, true, 3, Wrap::BehindText, false),
        (Some(0x0020_0020), false, 1, Wrap::TopAndBottom, true),
    ] {
        let mut props = vec![(0x0181, 0x0000_00FF)];
        props.extend(own.map(|b| (0x03BF, b)));
        let art = art_content(&[], &[sp(&[fsp(1, 1025, 0xA00), fopt(&props, &[])])]);
        let spas = plc(&[1, 3], &spa(1025, [1440, 720, 4320, 2160], spa_flags(2, 2, wr, below)));
        let text = "A\u{8}B\r";
        let ccp = text.chars().count() as u32;
        let spec = StructSpec { text, extra_pairs: vec![(40, spas), (50, art)], ..structured_spec(text, ccp) };
        let doc = read(&struct_doc(&spec)).expect("opens");
        let p0 = doc.body.first().and_then(|b| b.as_para()).expect("para");
        let Some(InlineObject::Shape { float, .. }) = p0.objects.first() else { panic!("no shape: {:?}", p0.objects) };
        assert_eq!((float.wrap, float.behind), (wrap, behind), "{own:?} {below} {wr}");
    }
}

#[test]
fn shapes_keep_kind_colours_wrap_and_text_box_text() {
    // A red ellipse with a 2 pt blue outline behind the text, and an unfilled text box.
    let ellipse = sp(&[fsp(3, 1026, 0xA00), fopt(&[(0x0181, 0x0000_00FF), (0x01C0, 0x00FF_0000), (0x01CB, 25_400)], &[])]);
    let tb = sp(&[fsp(202, 1027, 0xA00), fopt(&[(0x01BF, 1 << 20)], &[]), rec(0, 0, 0xF00D, &0x0001_0000u32.to_le_bytes())]);
    let art = art_content(&[], &[ellipse, tb]);
    let spas =
        plc(&[1, 2, 4], &[spa(1026, [0, 0, 1440, 1440], spa_flags(2, 2, 3, true)), spa(1027, [0, 0, 2880, 720], spa_flags(0, 0, 1, false))].concat());
    // The text box story: an FTXBXS whose lid is the shape's spid (cTxbx, cReusable, fReusable,
    // reserved, lid, txidUndo).
    let ftxbxs =
        [1i32.to_le_bytes().as_slice(), &0i32.to_le_bytes(), &0i16.to_le_bytes(), &0i32.to_le_bytes(), &1027u32.to_le_bytes(), &0i32.to_le_bytes()]
            .concat();
    let txbx = plc(&[0, 8], &ftxbxs);
    let text = "A\u{8}\u{8}B\r";
    let ccp = text.chars().count() as u32;
    // The text box story is stored as the subdocument right after the main text; the endnote
    // slot of the fixture writes it there and the FIB is then patched to call it the text box
    // subdocument (ccpEdn = 0, ccpTxbx = 8).
    let spec =
        StructSpec { text, endnote_stories: vec!["Inside\r\r"], extra_pairs: vec![(40, spas), (50, art), (56, txbx)], ..structured_spec(text, ccp) };
    let file = patch_word(&struct_doc(&spec), &[(0x60, 0), (0x64, 8)]);
    let doc = read(&file).expect("opens");
    let p0 = doc.body.first().and_then(|b| b.as_para()).expect("para");
    assert_eq!(p0.objects.len(), 2, "{:?}", p0.objects);
    let Some(InlineObject::Shape { kind, w, h, fill, stroke, stroke_width, float, .. }) = p0.objects.first() else { panic!("{:?}", p0.objects) };
    assert_eq!((*kind, *w, *h), (ShapeKind::Ellipse, 72.0, 72.0));
    assert_eq!((fill.clone(), *stroke, *stroke_width), (Some(Fill::solid(Rgb(255, 0, 0))), Some(Rgb(0, 0, 255)), 2.0));
    assert_eq!((float.wrap, float.h_rel, float.v_rel), (Wrap::BehindText, Anchor::Column, Anchor::Paragraph));
    let Some(InlineObject::Shape { kind, fill, float, story, .. }) = p0.objects.get(1) else { panic!("{:?}", p0.objects) };
    assert_eq!((*kind, fill.clone(), float.wrap), (ShapeKind::TextBox, None, Wrap::TopAndBottom));
    let part = story.and_then(|id| doc.parts.get(&id)).expect("text box story part");
    assert_eq!(part.kind, craft_wordmodel::PartKind::TextBox);
    assert_eq!(part.blocks.len(), 1, "the mark that ends the story is no paragraph of the box");
    assert_eq!(part.blocks.first().and_then(|b| b.as_para()).map(|p| p.text.as_str()), Some("Inside"));
}

#[test]
fn braces_and_brackets_are_unfilled_unless_filled_is_set() {
    // A right brace (88) in front of the text with no fill properties, and a left bracket (85)
    // whose fFilled is set: only the bracket is filled. A plain rectangle (1) keeps its default
    // white fill.
    let brace = sp(&[fsp(88, 1026, 0xA00)]);
    let bracket = sp(&[fsp(85, 1027, 0xA00), fopt(&[(0x01BF, (1 << 20) | (1 << 4))], &[])]);
    let rect = sp(&[fsp(1, 1028, 0xA00)]);
    let art = art_content(&[], &[brace, bracket, rect]);
    let flags = spa_flags(0, 0, 3, false);
    let spas =
        plc(&[1, 2, 3, 5], &[spa(1026, [0, 0, 240, 1140], flags), spa(1027, [0, 0, 240, 1140], flags), spa(1028, [0, 0, 240, 1140], flags)].concat());
    let text = "A\u{8}\u{8}\u{8}B\r";
    let ccp = text.chars().count() as u32;
    let spec = StructSpec { text, extra_pairs: vec![(40, spas), (50, art)], ..structured_spec(text, ccp) };
    let doc = read(&struct_doc(&spec)).expect("opens");
    let p0 = doc.body.first().and_then(|b| b.as_para()).expect("para");
    let fills: Vec<_> = p0
        .objects
        .iter()
        .map(|o| match o {
            InlineObject::Shape { fill, stroke, w, h, .. } => (fill.clone(), *stroke, *w, *h),
            other => panic!("{other:?}"),
        })
        .collect();
    assert_eq!(
        fills,
        [
            (None, Some(Rgb::BLACK), 12.0, 57.0),
            (Some(Fill::solid(Rgb::WHITE)), Some(Rgb::BLACK), 12.0, 57.0),
            (Some(Fill::solid(Rgb::WHITE)), Some(Rgb::BLACK), 12.0, 57.0),
        ]
    );
}

#[test]
fn text_boxes_pointing_at_the_same_story_text_read_it_once() {
    // Two text boxes whose PlcftxbxTxt stories are both [0, 7) (the table steps back to CP 0
    // in between): each was read into its own part, so a hostile table could copy one story
    // thousands of times. The second story is dropped and its box stays empty.
    let tb = |spid: u32| sp(&[fsp(202, spid, 0xA00), fopt(&[(0x01BF, 1 << 20)], &[]), rec(0, 0, 0xF00D, &0x0001_0000u32.to_le_bytes())]);
    let art = art_content(&[], &[tb(1027), tb(1028)]);
    let flags = spa_flags(0, 0, 1, false);
    let spas = plc(&[1, 2, 4], &[spa(1027, [0, 0, 2880, 720], flags), spa(1028, [0, 0, 2880, 720], flags)].concat());
    // FTXBXS: cTxbx, cReusable, fReusable, reserved, lid, txidUndo.
    let ftxbxs = |lid: u32| {
        [1i32.to_le_bytes().as_slice(), &0i32.to_le_bytes(), &0i16.to_le_bytes(), &0i32.to_le_bytes(), &lid.to_le_bytes(), &0i32.to_le_bytes()]
            .concat()
    };
    let txbx = plc(&[0, 7, 0, 7], &[ftxbxs(1027), ftxbxs(1), ftxbxs(1028)].concat());
    let text = "A\u{8}\u{8}B\r";
    let ccp = text.chars().count() as u32;
    // As above: the endnote slot holds the text box subdocument, then the FIB is patched.
    let spec =
        StructSpec { text, endnote_stories: vec!["Inside\r"], extra_pairs: vec![(40, spas), (50, art), (56, txbx)], ..structured_spec(text, ccp) };
    let doc = read(&patch_word(&struct_doc(&spec), &[(0x60, 0), (0x64, 7)])).expect("opens");
    let p0 = doc.body.first().and_then(|b| b.as_para()).expect("para");
    let stories: Vec<Option<u32>> =
        p0.objects.iter().filter_map(|o| if let InlineObject::Shape { story, .. } = o { Some(*story) } else { None }).collect();
    let [Some(first), None] = stories[..] else { panic!("stories: {stories:?}") };
    let part = doc.parts.get(&first).expect("text box story part");
    assert_eq!(part.blocks.first().and_then(|b| b.as_para()).map(|p| p.text.as_str()), Some("Inside"));
    assert_eq!(doc.parts.len(), 1);
}

/// Overwrite little-endian u32s in the WordDocument stream of a compound file.
fn patch_word(file: &[u8], at: &[(usize, u32)]) -> Vec<u8> {
    use std::io::Read;
    let mut comp = cfb::CompoundFile::open(std::io::Cursor::new(file.to_vec())).unwrap();
    let mut streams = Vec::new();
    for name in ["WordDocument", "0Table", "Data"] {
        if let Ok(mut s) = comp.open_stream(format!("/{name}")) {
            let mut v = Vec::new();
            s.read_to_end(&mut v).unwrap();
            if name == "WordDocument" {
                for (o, x) in at {
                    v[*o..*o + 4].copy_from_slice(&x.to_le_bytes());
                }
            }
            streams.push((name, v));
        }
    }
    let refs: Vec<(&str, &[u8])> = streams.iter().map(|(n, v)| (*n, v.as_slice())).collect();
    super::cfb_file(&refs)
}

#[test]
fn dib_becomes_png_and_compressed_metafiles_inflate() {
    // A 2×1 24-bit DIB (BITMAPINFOHEADER, rows padded to 4 bytes).
    let mut dib = Vec::new();
    for v in [40u32, 2, 1] {
        dib.extend_from_slice(&v.to_le_bytes());
    }
    dib.extend_from_slice(&1u16.to_le_bytes());
    dib.extend_from_slice(&24u16.to_le_bytes());
    dib.extend_from_slice(&[0u8; 24]);
    dib.extend_from_slice(&[0, 0, 255, 0, 255, 0, 0, 0]);
    let r = rec(0, 0x7A8, 0xF01F, &[[0u8; 16].as_slice(), &[0xFF], &dib].concat());
    let (dib_rec, _) = officeart::record(&r).unwrap();
    let blip = officeart::blip(&dib_rec, 1 << 20, &mut officeart::Decode::new(usize::MAX)).expect("DIB decodes");
    assert_eq!(blip.ext, "png");
    let img = image::load_from_memory(&blip.bytes).unwrap().to_rgb8();
    assert_eq!((img.width(), img.height(), img.get_pixel(0, 0).0), (2, 1, [255, 0, 0]));

    // A deflated WMF stays a WMF (the metafile renderer draws it).
    let wmf: Vec<u8> = [1u16, 9, 0x300].iter().flat_map(|v| v.to_le_bytes()).chain([0u8; 12]).collect();
    let packed = miniz_oxide::deflate::compress_to_vec_zlib(&wmf, 6);
    let mut hdr = Vec::new();
    hdr.extend_from_slice(&(wmf.len() as u32).to_le_bytes());
    hdr.extend_from_slice(&[0u8; 24]); // rcBounds, ptSize
    hdr.extend_from_slice(&(packed.len() as u32).to_le_bytes());
    hdr.extend_from_slice(&[0x00, 0xFE]); // compression = deflate, filter
    let r = rec(0, 0x216, 0xF01B, &[[0u8; 16].as_slice(), &hdr, &packed].concat());
    let (wmf_rec, _) = officeart::record(&r).unwrap();
    let blip = officeart::blip(&wmf_rec, 1 << 20, &mut officeart::Decode::new(usize::MAX)).expect("WMF inflates");
    assert_eq!((blip.ext, blip.bytes), ("wmf", wmf));
}

#[test]
fn deeply_nested_groups_and_lying_lengths_are_bounded() {
    // 2000 nested group containers: the walk stops at its depth cap (no stack overflow).
    let mut g = sp(&[fsp(1, 2000, 0)]);
    for _ in 0..2_000 {
        g = container(0xF003, &[sp(&[fsp(0, 2001, 1)]), g]);
    }
    let _ = officeart::content(&art_content(&[], &[g]));
    // A metafile claiming 4 GB uncompressed with garbage data, and an FBSE pointing far out.
    let mut hdr = vec![0xFFu8; 4];
    hdr.extend_from_slice(&[0u8; 24]);
    hdr.extend_from_slice(&u32::MAX.to_le_bytes());
    hdr.extend_from_slice(&[0, 0]);
    let r = rec(0, 0x3D4, 0xF01A, &[[0u8; 16].as_slice(), &hdr, &[0x78, 0x9C, 1, 2, 3]].concat());
    let (emf, _) = officeart::record(&r).unwrap();
    assert!(officeart::blip(&emf, 1 << 20, &mut officeart::Decode::new(usize::MAX)).is_none());
    let mut fbse = vec![0u8; 36];
    fbse[28..32].copy_from_slice(&u32::MAX.to_le_bytes());
    assert!(officeart::fbse_blip(&fbse, &[0u8; 64], 1 << 20, &mut officeart::Decode::new(usize::MAX)).is_none());
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(128))]

    #[test]
    fn junk_drawings_never_panic(art in proptest::collection::vec(any::<u8>(), 0..2048), spas in proptest::collection::vec(any::<u8>(), 0..512), data in proptest::collection::vec(any::<u8>(), 0..1024)) {
        let text = "A\u{8}\u{1}\u{8}B\r";
        let ccp = text.chars().count() as u32;
        let picf = picf_shape(&data);
        let spec = StructSpec {
            text,
            data_stream: picf,
            chpx_runs: vec![(0, grpprl(&[(0x6A03, &0u32.to_le_bytes())]))],
            extra_pairs: vec![(40, spas), (50, art.clone()), (56, art)],
            ..structured_spec(text, ccp)
        };
        let _ = read(&struct_doc(&spec));
    }
}

// A 1×1 24-bit DIB, including its padded four-byte row.
fn one_pixel_dib() -> Vec<u8> {
    let mut dib = [40u32, 1, 1].iter().flat_map(|v| v.to_le_bytes()).collect::<Vec<_>>();
    dib.extend_from_slice(&1u16.to_le_bytes());
    dib.extend_from_slice(&24u16.to_le_bytes());
    dib.extend_from_slice(&[0u8; 24]);
    dib.extend_from_slice(&[30, 60, 90, 0]);
    dib
}

#[test]
fn dib_conversion_caps_header_and_encoded_bytes() {
    let dib = one_pixel_dib();
    let record = rec(0, 0x7A8, officeart::rt::BLIP_DIB, &[[0u8; 16].as_slice(), &[0xFF], &dib].concat());
    let (record, _) = officeart::record(&record).unwrap();
    let bmp_size = 14 + dib.len();
    assert!(officeart::blip(&record, bmp_size - 1, &mut officeart::Decode::new(usize::MAX)).is_none(), "the BMP header also needs room");
    let fallback = officeart::blip(&record, bmp_size, &mut officeart::Decode::new(usize::MAX)).expect("the BMP fallback fits exactly");
    assert_eq!((fallback.ext, fallback.placeholder, fallback.bytes.len()), ("bmp", true, bmp_size));
    let img = image::load_from_memory(&fallback.bytes).unwrap().to_rgb8();
    assert_eq!((img.width(), img.height(), img.get_pixel(0, 0).0), (1, 1, [90, 60, 30]));
    let normal = officeart::blip(&record, 512, &mut officeart::Decode::new(usize::MAX)).expect("normal conversion fits");
    assert_eq!((normal.ext, normal.placeholder), ("png", false));
    assert!(normal.bytes.len() > bmp_size && normal.bytes.len() <= 512);
    assert_eq!(image::load_from_memory(&normal.bytes).unwrap().width(), 1);
}

/// #3709: every anchor of one inline picture got its own copy of the alt text (up to 4096
/// UTF-16 units). Copies are charged to the document's work budget; past it alt is empty.
#[test]
fn alt_text_copies_across_many_anchors_are_bounded() {
    let alt: String = "€".repeat(4096); // 12 KB as UTF-8
    let shape = sp(&[fsp(75, 1025, 0xA00), fopt(&[(0x0104, 1)], &[(0x0381, wz(&alt))])]);
    let data = picf_shape(&[shape, fbse_png(&tiny_png())].concat());
    let text: &'static str = Box::leak(format!("{}\r", "\u{1}".repeat(8000)).into_boxed_str());
    let ccp = text.chars().count() as u32;
    let spec = StructSpec { text, data_stream: data, chpx_runs: vec![(0, grpprl(&[(0x6A03, &0u32.to_le_bytes())]))], ..structured_spec(text, ccp) };
    let doc = read(&struct_doc(&spec)).expect("opens");
    let p0 = doc.body.first().and_then(|b| b.as_para()).expect("para");
    let alts: Vec<&str> = p0.objects.iter().filter_map(|o| if let InlineObject::Image { alt, .. } = o { Some(alt.as_str()) } else { None }).collect();
    assert_eq!(alts.len(), 8000, "every anchor keeps its picture");
    assert_eq!(alts.first().copied(), Some(alt.as_str()));
    let total: usize = alts.iter().map(|a| a.len()).sum();
    assert!(total <= 64 << 20, "alt bytes {total}");
    assert_eq!(alts.last().copied(), Some(""));
    // Leaving it out is logged, once (#3871 review).
    assert_eq!(crate::LAST_DROPPED.with(|d| d.borrow().clone()), [crate::Cost::AltText]);
}

/// #3710: every PlcSpa entry naming a group built another copy of all its members. A shape is
/// anchored once; repeated spids are skipped.
#[test]
fn a_group_named_by_many_anchors_is_built_once() {
    let rect = |l: i32| rec(0, 0, 0xF00F, &[l, 0, l + 10, 10].iter().flat_map(|v| v.to_le_bytes()).collect::<Vec<_>>());
    let head = sp(&[fsp(0, 3000, 0x201), rec(1, 0, 0xF009, &[0i32, 0, 10_000, 10].iter().flat_map(|v| v.to_le_bytes()).collect::<Vec<_>>())]);
    let members: Vec<Vec<u8>> = (0..1000).map(|i| sp(&[fsp(1, 4000 + i as u32, 0xA02), rect(i * 10)])).collect();
    let group = container(0xF003, &[vec![head], members].concat());
    let art = art_content(&[], &[group]);
    let n = 5000u32;
    let cps: Vec<u32> = (1..=n + 1).collect();
    let spas: Vec<u8> = (0..n).flat_map(|_| spa(3000, [0, 0, 1440, 1440], spa_flags(0, 0, 3, false))).collect();
    let text = "A\u{8}\u{8}\u{8}B\r";
    let ccp = text.chars().count() as u32;
    let spec = StructSpec { text, extra_pairs: vec![(40, plc(&cps, &spas)), (50, art)], ..structured_spec(text, ccp) };
    crate::drawing::LEAVES.with(|n| n.set(0));
    let doc = read(&struct_doc(&spec)).expect("opens");
    // The reader's work, not its wall time: a copy of the group per entry built its 1,000
    // members 5,000 times over; built once, each member is built once.
    let built = crate::drawing::LEAVES.with(std::cell::Cell::get);
    assert_eq!(built, 1000, "built {built} shapes for a group of 1,000 named by {n} anchors");
    let p0 = doc.body.first().and_then(|b| b.as_para()).expect("para");
    let groups: Vec<usize> =
        p0.objects.iter().filter_map(|o| if let InlineObject::Group { children, .. } = o { Some(children.len()) } else { None }).collect();
    assert_eq!(groups, [1000]);
}

/// #3710: a floating picture's copy is charged its alt text too, and a group every member's.
#[test]
fn a_floating_copy_is_charged_its_alt_text() {
    let image = |alt: String| InlineObject::Image {
        media: String::new(),
        w: 1.0,
        h: 1.0,
        alt,
        float: Default::default(),
        crop: Default::default(),
        fx: Default::default(),
        ole: None,
    };
    let bare = crate::object_cost(&image(String::new()));
    assert_eq!(crate::object_cost(&image("€".repeat(4096))), bare + 3 * 4096);
    let member = |obj| craft_wordmodel::para::GroupChild { link: None, x: 0.0, y: 0.0, obj };
    let group = InlineObject::Group {
        w: 1.0,
        h: 1.0,
        float: Default::default(),
        ch_w: 1.0,
        ch_h: 1.0,
        children: vec![member(image("x".repeat(100))), member(image(String::new()))],
        canvas: None,
    };
    assert_eq!(crate::object_cost(&group), 3 * bare + 100);
}

/// A deflated WMF BLIP record declaring `size` uncompressed bytes.
fn packed_wmf(size: u32, packed: &[u8]) -> Vec<u8> {
    let mut hdr = size.to_le_bytes().to_vec();
    hdr.extend_from_slice(&[0u8; 24]); // rcBounds, ptSize
    hdr.extend_from_slice(&(packed.len() as u32).to_le_bytes());
    hdr.extend_from_slice(&[0x00, 0xFE]); // compression = deflate, filter
    rec(0, 0x216, officeart::rt::BLIP_WMF, &[[0u8; 16].as_slice(), &hdr, packed].concat())
}

/// An `OfficeArtFBSE` body whose BLIP (of `size` bytes) sits at `fo_delay` in the delay stream.
fn delayed_fbse(size: usize, fo_delay: usize) -> Vec<u8> {
    let mut fbse = vec![0u8; 36];
    fbse[20..24].copy_from_slice(&(size as u32).to_le_bytes());
    fbse[28..32].copy_from_slice(&(fo_delay as u32).to_le_bytes());
    fbse
}

/// #3711: store entries aliasing one delay-stream metafile each inflated (and copied) it again.
/// Now the record is decoded once and every entry shares its media key.
#[test]
fn store_entries_aliasing_one_delayed_metafile_decode_it_once() {
    let wmf = vec![0u8; 1 << 20];
    let delay = packed_wmf(wmf.len() as u32, &miniz_oxide::deflate::compress_to_vec_zlib(&wmf, 6));
    let fbse = delayed_fbse(delay.len(), 0);
    let store: Vec<&[u8]> = vec![&fbse; 5_000];
    let mut pics = crate::media::Pictures::default();
    pics.work = officeart::Decode::new(8 << 20);
    let keys: Vec<_> = (1..=store.len() as u32).map(|pib| pics.bse(pib, &store, &delay)).collect();
    assert!(keys.iter().all(|k| k.is_some() && *k == keys[0]), "every entry shares one picture");
    assert_eq!(pics.work.left, (8 << 20) - wmf.len(), "inflated once");
}

/// #3711: distinct metafiles that fail to inflate are charged their declared size anyway, so
/// a document of them stops decoding once the work budget is spent.
#[test]
fn failing_metafile_inflations_spend_the_decode_budget() {
    let records: Vec<Vec<u8>> = (0..10u8).map(|i| packed_wmf(1 << 20, &[0x78, 0x9C, i, 1, 2, 3])).collect();
    let delay = records.concat();
    let mut at = 0;
    let fbses: Vec<Vec<u8>> = records
        .iter()
        .map(|r| {
            at += r.len();
            delayed_fbse(r.len(), at - r.len())
        })
        .collect();
    let store: Vec<&[u8]> = fbses.iter().map(Vec::as_slice).collect();
    let mut pics = crate::media::Pictures::default();
    pics.work = officeart::Decode::new(3 << 20);
    for pib in 1..=store.len() as u32 {
        assert!(pics.bse(pib, &store, &delay).is_none());
    }
    assert_eq!(pics.work.left, 0, "three attempts spent the budget; the rest weren't tried");
}

/// #3712: a DIB's declared pixels are charged before decoding (an RLE bitmap is tiny on disk but
/// decodes to w × h × 4 bytes); past the budget it stays a BMP placeholder, undecoded.
#[test]
fn dib_decoding_is_charged_its_declared_pixels() {
    let blip_of = |dib: &[u8]| rec(0, 0x7A8, officeart::rt::BLIP_DIB, &[[0u8; 16].as_slice(), &[0xFF], dib].concat());
    let one = blip_of(&one_pixel_dib());
    let (one, _) = officeart::record(&one).unwrap();
    let mut work = officeart::Decode::new(3);
    assert!(officeart::blip(&one, 512, &mut work).is_none(), "not even the copy fits: nothing is copied");
    assert_eq!(work.left, 3, "nothing decoded, nothing charged");
    let dib_len = one.body.len() - 17;
    let mut work = officeart::Decode::new(dib_len);
    assert_eq!(officeart::blip(&one, 512, &mut work).map(|b| (b.ext, b.placeholder)), Some(("png", false)));
    assert_eq!(work.left, 0, "the copy is charged, not just 4 bytes a pixel");

    // 8-bit RLE declaring 16384 × 16384 (1 GiB decoded) in a few bytes.
    let mut big = [40u32, 16_384, 16_384].iter().flat_map(|v| v.to_le_bytes()).collect::<Vec<_>>();
    big.extend_from_slice(&1u16.to_le_bytes());
    big.extend_from_slice(&8u16.to_le_bytes());
    big.extend_from_slice(&1u32.to_le_bytes()); // BI_RLE8
    big.extend_from_slice(&[0u8; 12]);
    big.extend_from_slice(&1u32.to_le_bytes()); // one palette colour
    big.extend_from_slice(&[0u8; 4]); // clrImportant
    big.extend_from_slice(&[0u8; 4]); // the palette colour
    big.extend_from_slice(&[0, 0, 0, 1]); // end of line, end of bitmap
    let big = blip_of(&big);
    let (big, _) = officeart::record(&big).unwrap();
    let mut work = officeart::Decode::new(512 << 20);
    assert_eq!(officeart::blip(&big, 1 << 20, &mut work).map(|b| (b.ext, b.placeholder)), Some(("bmp", true)));
    assert_eq!(work.left, (512 << 20) - (big.body.len() - 17), "only the copy of the DIB was charged, not its declared pixels");
}

/// An EMF `OfficeArtBlip` record (compressed) with `raw` as its stream, claiming `cb_size`.
fn emf_blip(cb_size: u32, raw: &[u8]) -> Vec<u8> {
    let mut hdr = vec![0u8; 34];
    hdr[0..4].copy_from_slice(&cb_size.to_le_bytes());
    hdr[28..32].copy_from_slice(&(raw.len() as u32).to_le_bytes());
    hdr[32] = 0; // compressed
    hdr[33] = 0xFE;
    rec(0, 0x3D4, 0xF01A, &[[0u8; 16].as_slice(), &hdr, raw].concat())
}

/// #3871 review: the zlib input is charged to the decode budget, not just what it inflates to.
#[test]
fn compressed_metafile_input_is_charged_to_the_decode_budget() {
    let raw = vec![0x5Au8; 1 << 20]; // not even zlib: costs its input all the same
    let r = emf_blip(1, &raw);
    let (emf, _) = officeart::record(&r).unwrap();
    let mut work = officeart::Decode::new(10 << 20);
    assert!(officeart::blip(&emf, 64 << 20, &mut work).is_none());
    assert_eq!(work.left, (10 << 20) - raw.len(), "1 MB of input charged, however little it claims to inflate to");
    // Ten more of them exhaust the budget; none is inflated past it.
    let mut work = officeart::Decode::new(3 << 20);
    for _ in 0..10 {
        let _ = officeart::blip(&emf, 64 << 20, &mut work);
    }
    assert_eq!(work.left, 0, "three attempts fit, the rest are refused");
}

/// An inline `PICFAndOfficeArtData` (shape, FBSE) whose BLIP sits at `fo_delay` in Data; the
/// FBSE claims `size` bytes.
fn inline_pic(fo_delay: u32, size: u32) -> Vec<u8> {
    let mut fbse = vec![0u8; 36];
    fbse[20..24].copy_from_slice(&size.to_le_bytes());
    fbse[28..32].copy_from_slice(&fo_delay.to_le_bytes());
    let body = [container(0xF004, &[]), rec(2, 6, 0xF007, &fbse)].concat();
    let mut picf = vec![0u8; 0x44];
    picf[0..4].copy_from_slice(&((0x44 + body.len()) as u32).to_le_bytes());
    picf[4..6].copy_from_slice(&0x44u16.to_le_bytes());
    picf[6..8].copy_from_slice(&0x64u16.to_le_bytes()); // MM_SHAPE
    picf[28..30].copy_from_slice(&1440i16.to_le_bytes());
    picf[30..32].copy_from_slice(&1440i16.to_le_bytes());
    [picf, body].concat()
}

/// #3871 review: inline pictures that alias one BLIP record share one decode, whatever sizes
/// their FBSEs claim and wherever their PICFs sit.
#[test]
fn inline_pictures_aliasing_one_blip_record_are_decoded_once() {
    let blip = emf_blip(1, &vec![0x5Au8; 64 << 10]);
    let a = inline_pic(0, 70_000);
    let b = inline_pic(0, 80_000);
    let c = inline_pic(0, 90_000);
    let blip_at = (a.len() + b.len() + c.len()) as u32;
    let (a, b, c) = (inline_pic(blip_at, 70_000), inline_pic(blip_at, 80_000), inline_pic(blip_at, 90_000));
    let data = [a.clone(), b.clone(), c, blip].concat();
    let mut pics = crate::media::Pictures::default();
    let start = pics.work.left;
    let _ = pics.get(&data, 0);
    let _ = pics.get(&data, a.len() as u32);
    let _ = pics.get(&data, (a.len() + b.len()) as u32);
    assert_eq!(start - pics.work.left, 64 << 10, "one record, one charge");
}

/// A 1-bit-per-pixel DIB of `side`×`side` pixels with `bytes` of pixel data.
fn dib_1bpp(side: u32, bytes: usize) -> Vec<u8> {
    let mut d = vec![0u8; 40];
    d[0..4].copy_from_slice(&40u32.to_le_bytes());
    d[4..8].copy_from_slice(&side.to_le_bytes());
    d[8..12].copy_from_slice(&side.to_le_bytes());
    d[12..14].copy_from_slice(&1u16.to_le_bytes());
    d[14..16].copy_from_slice(&1u16.to_le_bytes());
    d.extend_from_slice(&[0, 0, 0, 0, 255, 255, 255, 0]); // palette
    d.extend(std::iter::repeat_n(0u8, bytes));
    d
}

fn dib_record(dib: &[u8]) -> Vec<u8> {
    rec(0, 0x7A8, 0xF01F, &[[0u8; 16].as_slice(), &[0xFF], dib].concat())
}

/// #3871 review: the decode budget scales with the input, so a document of many legitimate
/// large scans decodes them all; a high-ratio set is still capped.
#[test]
fn the_decode_budget_scales_with_the_input_but_still_caps_bombs() {
    let floor = 1 << 20;
    // 20 legitimate 1024² 1-bit scans: 4 MB charged each, 128 KB of file each.
    let real = dib_record(&dib_1bpp(1024, 1024 * 1024 / 8));
    let (rec_real, _) = officeart::record(&real).unwrap();
    let input = 20 * real.len();
    let mut work = officeart::Decode::new(crate::media::decode_work(input, floor));
    for i in 0..20 {
        let b = officeart::blip(&rec_real, 64 << 20, &mut work).unwrap();
        assert!(!b.placeholder, "scan {i} decodes");
    }
    // Declared 20000² (1.6 GB each) in a few dozen bytes each: a placeholder, never decoded.
    let bomb = dib_record(&dib_1bpp(20_000, 16));
    let (rec_bomb, _) = officeart::record(&bomb).unwrap();
    let mut work = officeart::Decode::new(crate::media::decode_work(20 * bomb.len(), floor));
    for _ in 0..20 {
        assert!(officeart::blip(&rec_bomb, 64 << 20, &mut work).unwrap().placeholder);
    }
    assert!(work.left <= crate::media::decode_work(20 * bomb.len(), floor), "nothing was refunded or invented");
}

/// #3871 review: the copy of a DIB into a BMP is charged before it is made, however few pixels
/// the header declares; with the budget spent nothing is copied at all.
#[test]
fn a_dib_with_a_large_tail_is_charged_for_its_copy() {
    let big = dib_record(&dib_1bpp(1, 1 << 20)); // 1 pixel declared, 1 MB of trailing bytes
    let (big, _) = officeart::record(&big).unwrap();
    let dib_len = big.body.len() - 17;
    let mut work = officeart::Decode::new(10 << 20);
    assert!(!officeart::blip(&big, 64 << 20, &mut work).unwrap().placeholder);
    assert_eq!(10 << 20, work.left + dib_len, "charged for the bytes, not just 4 per pixel");
    // Room for the copy: decoded. Not even that: nothing is copied.
    let mut work = officeart::Decode::new(dib_len + 1);
    assert!(officeart::blip(&big, 64 << 20, &mut work).is_some());
    let mut work = officeart::Decode::new(dib_len - 1);
    assert!(officeart::blip(&big, 64 << 20, &mut work).is_none());
    assert_eq!(work.left, dib_len - 1);
}

/// A shape filled with a gradient keeps it: its two colours (the second can be a shade of the
/// first), or those it goes through.
#[test]
fn gradient_fills_are_read() {
    use craft_wordmodel::fill::{Fill, GradientKind};
    let props = |more: &[(u16, u32)]| {
        let shape = sp(&[fsp(1, 1025, 0xA00), fopt(&[&[(0x0180, 7), (0x0181, 0x0000_00FF)], more].concat(), &[])]);
        let (rec, _) = officeart::record(&shape).unwrap();
        officeart::shape(rec.body, &mut 100).props
    };
    let stops = |p: &officeart::Props| match crate::drawing::fill(p) {
        Some(Fill::Gradient(g)) => (g.stops.iter().map(|s| (s.pos, s.color)).collect::<Vec<_>>(), g.kind),
        other => panic!("{other:?}"),
    };
    let red = Rgb(255, 0, 0);
    let (colours, kind) = stops(&props(&[(0x0183, 0x00FF_0000), (0x018B, 90 << 16), (0x018C, 100)]));
    assert_eq!((colours, kind), (vec![(0.0, red), (100.0, Rgb(0, 0, 255))], GradientKind::Linear { angle: 0.0, scaled: false }));
    let (colours, _) = stops(&props(&[(0x0183, 0x1033_01F0)]));
    assert_eq!(colours, [(0.0, Rgb(0x33, 0, 0)), (100.0, red)]);
    let mut through = props(&[(0x018C, 100)]);
    through.fill_shades = vec![(red, 0.0), (Rgb(0, 255, 0), 0.5), (red, 1.0)];
    assert_eq!(stops(&through).0.get(1), Some(&(50.0, Rgb(0, 255, 0))));
}

/// The colour behind the pages is the background shape's, in files that say it shows on them.
#[test]
fn the_page_has_its_background_colour() {
    let ground = sp(&[fsp(1, 1025, 0xC00), fopt(&[(0x0181, 0x00F1_E5DB)], &[])]);
    let dg = container(0xF002, &[ground]);
    let blob = [container(0xF000, &[]), vec![0], dg].concat();
    for (len, last, colour) in [(600, 0x80, Some(Rgb(0xDB, 0xE5, 0xF1))), (600, 0, None), (544, 0x80, None)] {
        let mut dop = vec![0u8; 600];
        dop[598] = last;
        dop.truncate(len);
        let spec = StructSpec { text: "A\r", extra_pairs: vec![(31, dop), (50, blob.clone())], ..structured_spec("A\r", 2) };
        assert_eq!(read(&struct_doc(&spec)).expect("opens").settings.page_color, colour, "{len} {last}");
    }
}

#[test]
fn what_is_left_out_is_counted() {
    // A freeform, one with neither line nor fill, a solid with a pattern, one
    // that is only white, and WordArt.
    let shapes = [
        sp(&[fsp(0, 1025, 0xA00)]),
        sp(&[fsp(0, 1026, 0xA00), fopt(&[(0x01BF, 1 << 20), (0x01FF, 1 << 19)], &[])]),
        sp(&[fsp(1, 1027, 0xA00), fopt(&[(0x0180, 1), (0x02BF, 1 << 19 | 1 << 3)], &[])]),
        sp(&[fsp(1, 1028, 0xA00), fopt(&[(0x0180, 0), (0x023F, 1 << 17)], &[])]),
        sp(&[fsp(136, 1029, 0xA00)]),
    ];
    let art = art_content(&[], &shapes);
    let spas: Vec<u8> = (1025..1030).flat_map(|spid| spa(spid, [0, 0, 1440, 1440], spa_flags(1, 0, 2, false))).collect();
    let text = "\u{8}\u{8}\u{8}\u{8}\u{8}\u{13}EMBED Excel.Sheet.8\u{14}\u{15}\u{13} EMBED Equation.3 \u{14}\u{15}\u{13}FORMTEXT\u{14}Name\u{15}\u{13}PAGE\u{14}1\u{15}\r";
    let comments = plc(&[0, 2, 9], &[0u8; 60]);
    let ccp = text.chars().count() as u32;
    let spec = StructSpec {
        text,
        extra_pairs: vec![(4, comments), (40, plc(&[0, 1, 2, 3, 4, 5], &spas)), (50, art)],
        ..structured_spec(text, ccp)
    };
    let found = crate::unread(&struct_doc(&spec), None).expect("opens");
    let expected =
        crate::Unread { shapes: 2, effects: 1, patterns: 1, embedded: 1, equations: 1, form_fields: 1, comments: 2, ..Default::default() };
    assert_eq!(found, expected);
}

/// A shadow falls where the file says, in its colour or a shade of the line's, and isn't a loss.
#[test]
fn a_shape_casts_its_shadow() {
    let on = (0x023F, 1 << 17 | 1 << 1);
    let shapes = [
        sp(&[fsp(1, 1025, 0xA00), fopt(&[(0x0201, 0x0000_00FF), (0x0204, 0x8000), (0x0205, 0), (0x0206, 25_400), (0x021C, 38_100), on], &[])]),
        sp(&[fsp(1, 1026, 0xA00), fopt(&[(0x01C0, 0x00C8_6432), (0x0201, 0x1080_01F1), on], &[])]),
        sp(&[fsp(1, 1027, 0xA00), fopt(&[(0x0201, 0), (0x023F, 1 << 17)], &[])]),
    ];
    let spas: Vec<u8> = (1025..1028).flat_map(|spid| spa(spid, [0, 0, 1440, 1440], spa_flags(1, 0, 2, false))).collect();
    let text = "\u{8}\u{8}\u{8}\r";
    let spec = StructSpec { text, extra_pairs: vec![(40, plc(&[0, 1, 2, 3], &spas)), (50, art_content(&[], &shapes))], ..structured_spec(text, 4) };
    let file = struct_doc(&spec);
    assert_eq!(crate::unread(&file, None).expect("opens"), crate::Unread::default());
    let doc = read(&file).expect("opens");
    let shadows: Vec<_> = doc.body[0]
        .as_para()
        .expect("paragraph")
        .objects
        .iter()
        .map(|o| match o {
            InlineObject::Shape { effects, .. } => effects.shadow,
            other => panic!("{other:?}"),
        })
        .collect();
    let [Some(red), Some(shade), None] = shadows[..] else { panic!("{shadows:?}") };
    assert_eq!((red.color, red.transparency), (Rgb(0xFF, 0, 0), 50.0));
    let (dx, dy) = red.offset();
    assert!(dx.abs() < 0.01 && dy > 0.0 && red.blur > 0.0, "{red:?}");
    // Darker than the line, 2 pt each way.
    assert!(shade.color.0 < 0x32 && shade.color.0 > 0, "{shade:?}");
    let (dx, dy) = shade.offset();
    assert!(dx > 0.0 && (dx - dy).abs() < 0.01 && shade.blur == 0.0, "{shade:?}");
}

#[test]
fn a_shape_drawn_point_by_point_has_its_points() {
    // Two 16-bit numbers a point, the array's length without the 6 bytes before them, as Word saves it.
    let points: Vec<u8> = [[0i16, 0], [100, 0], [100, 100], [0, 100], [0, 50]].concat().iter().flat_map(|v| v.to_le_bytes()).collect();
    let points = [[5u16, 5, 0xFFF0].map(u16::to_le_bytes).concat(), points].concat();
    // Move, automatic line, line, curve, close, end.
    let segments = [[6u16, 6, 2].as_slice(), &[0x4000, 0xAC00, 0x0001, 0x2001, 0x6001, 0x8000]].concat();
    let segments: Vec<u8> = segments.iter().flat_map(|v| v.to_le_bytes()).collect();
    let alt: Vec<u8> = "Flag\0".encode_utf16().flat_map(u16::to_le_bytes).collect();
    let mut body = Vec::new();
    for (pid, op) in
        [(0x0142u16, 100u32), (0x0143, 100), (0x0144, 4), (0x8145, points.len() as u32 - 6), (0x8146, segments.len() as u32), (0x8381, alt.len() as u32)]
    {
        body.extend([&pid.to_le_bytes()[..], &op.to_le_bytes()].concat());
    }
    body.extend([points, segments, alt].concat());
    // Of no preset, and of the type Word gives the shapes older versions don't have.
    for spt in [0, 100] {
        let shape = sp(&[fsp(spt, 1025, 0xA00), rec(3, 6, 0xF00B, &body)]);
        let (rec, _) = officeart::record(&shape).unwrap();
        let props = officeart::shape(rec.body, &mut 100).props;
        assert_eq!(props.alt, "Flag", "what follows the points is found");

        let text = "\u{8}\r";
        let spec = StructSpec {
            text,
            extra_pairs: vec![(40, plc(&[0, 2], &spa(1025, [0, 0, 1440, 1440], spa_flags(1, 0, 2, false)))), (50, art_content(&[], &[shape]))],
            ..structured_spec(text, 2)
        };
        let file = struct_doc(&spec);
        assert_eq!(crate::unread(&file, None).expect("opens").shapes, 0);
        let doc = read(&file).expect("opens");
        let drawn = doc.body.iter().filter_map(|b| b.as_para()).flat_map(|p| &p.objects).find_map(|o| match o {
            InlineObject::Shape { kind: ShapeKind::Freeform, freeform: Some(f), w, .. } => Some((f.clone(), *w)),
            _ => None,
        });
        let (f, w) = drawn.expect("drawn");
        let path = &f.paths[0];
        assert!(path.closed && path.pts[1] == [w, 0.0] && path.pts.last() == Some(&[0.0, w / 2.0]), "{path:?}");
    }
}

#[test]
fn word_art_keeps_its_letters_and_a_header_one_is_the_watermark() {
    let art = |spid, name: &str, more: &[(u16, u32)]| {
        sp(&[fsp(136, spid, 0xA00), fopt(more, &[(0x00C0, wz("Top secret")), (0x00C5, wz("Impact")), (0x0380, wz(name))])])
    };
    let title = art(1025, "WordArt 1", &[(0x0181, 0xFF), (0x01FF, 1 << 19)]);
    let over = sp(&[fsp(1, 1026, 0xA00)]);
    let text = "\u{8}\u{8}\r";
    let at = [spa(1026, [0, 0, 1440, 1440], spa_flags(1, 0, 3, false)), spa(1025, [0, 0, 1440, 1440], spa_flags(1, 0, 3, false))].concat();
    let spec = StructSpec {
        text,
        extra_pairs: vec![(40, plc(&[0, 1, 3], &at)), (50, art_content(&[], &[title, over]))],
        ..structured_spec(text, 3)
    };
    let file = struct_doc(&spec);
    assert_eq!(crate::unread(&file, None).expect("opens").shapes, 0);
    let doc = read(&file).expect("opens");
    let p = doc.body.first().and_then(|b| b.as_para()).expect("para");
    let [InlineObject::Shape { float: over, .. }, InlineObject::Shape { float, story: Some(story), fill: None, stroke: None, .. }] = &p.objects[..]
    else {
        panic!("{:?}", p.objects)
    };
    assert!(over.z > float.z, "the later shape of the drawing is drawn over the one before it");
    let letters = doc.parts[story].blocks.first().and_then(|b| b.as_para()).expect("letters");
    assert_eq!(letters.text, "Top secret");
    let props = &letters.runs.first().expect("run").props;
    assert_eq!((props.font.as_deref(), &props.color), (Some("Impact"), &Some(TextColor::Rgb(Rgb(255, 0, 0)))));

    let mark = art(1027, "PowerPlusWaterMarkObject1", &[(0x0182, 0x8000)]);
    let (rec, _) = officeart::record(&mark).unwrap();
    let shape = officeart::shape(rec.body, &mut 100);
    let mark = crate::drawing::watermark(&shape, 300.0, 100.0).expect("a watermark");
    assert!(mark.text == "Top secret" && mark.semitransparent && !mark.diagonal && mark.size == Some([300.0, 100.0]));
}
