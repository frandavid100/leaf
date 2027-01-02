//! Floating shapes and pictures: the `PlcfSpa` anchors of the main document and the headers
//! ([MS-DOC] §2.8.27 PlcfSpa, §2.9.253 Spa) joined with the OfficeArt shapes they name, and the
//! text box stories (`PlcftxbxTxt`, §2.8.30) that fill text boxes.

use std::collections::HashMap;

use craft_wordmodel::connector::{ArrowKind, ArrowSize, ArrowStyle, ShapeExtra};
use craft_wordmodel::effects::{Shadow, ShapeEffects};
use craft_wordmodel::fill::Fill;
use craft_wordmodel::line_dash::LineDash;
use craft_wordmodel::para::{Anchor, Float, FloatAlign, GroupChild, InlineObject, ShapeKind, Wrap};
use craft_wordmodel::props::{Rgb, TextVert, VAlign};
use craft_wordmodel::wordart::TextOutline;
use craft_wordmodel::{Document, MAX_TEXT_BOX_INSET, TEXT_BOX_INSET, TextBody, Watermark};

use crate::media::Pictures;
use crate::officeart::{Node, Props, Sp};

/// Most anchors (and text box stories) read per PLC.
const MAX_ANCHORS: usize = 10_000;
/// `Spa` and `FTXBXS` record sizes.
const CB_SPA: usize = 26;
const CB_FTXBXS: usize = 22;
/// Largest frame or offset kept (points; 22 inches, Word's own limit for sizes).
const MAX_PT: f32 = 1584.0;
/// Deepest group nesting flattened.
const MAX_GROUP_DEPTH: usize = 8;

/// The (CP, data) entries of a PLC with `cb`-byte data elements, the trailing CP dropped.
fn plc(table: &[u8], (fc, lcb): (u32, u32), cb: usize) -> Vec<(u32, &[u8])> {
    let Some(blob) = table.get(fc as usize..(fc as usize).saturating_add(lcb as usize)) else { return Vec::new() };
    let n = blob.len().saturating_sub(4) / (4 + cb);
    let n = n.min(MAX_ANCHORS);
    let data_at = (n + 1) * 4;
    (0..n)
        .filter_map(|i| {
            let cp = u32::from_le_bytes(blob.get(i * 4..i * 4 + 4)?.try_into().ok()?);
            let at = data_at + i * cb;
            Some((cp, blob.get(at..at + cb)?))
        })
        .collect()
}

/// The text box stories of a `PlcftxbxTxt` (or `PlcfHdrtxbxTxt`): (shape spid, story CP range
/// relative to the text box subdocument).
///
/// The CPs of a well-formed PLC ascend, so the stories are disjoint. A story starting before
/// the end of the last one kept (a hostile table pointing many text boxes at the same text,
/// each read into its own part) is dropped: every subdocument CP becomes at most one story.
pub(crate) fn textbox_stories(table: &[u8], pair: Option<(u32, u32)>) -> Vec<(u32, (u32, u32))> {
    let Some(pair) = pair else { return Vec::new() };
    let Some(blob) = table.get(pair.0 as usize..(pair.0 as usize).saturating_add(pair.1 as usize)) else { return Vec::new() };
    let mut out = Vec::new();
    let mut kept_to = 0u32;
    for (i, (cp, ftxbxs)) in plc(table, pair, CB_FTXBXS).iter().enumerate() {
        // The story runs to the next entry's CP (the PLC's last CP for the last entry).
        let Some(end) = blob.get((i + 1) * 4..(i + 1) * 4 + 4).and_then(|b| b.try_into().ok()).map(u32::from_le_bytes) else { continue };
        let Some(lid) = ftxbxs.get(14..18).and_then(|b| b.try_into().ok()).map(u32::from_le_bytes) else { continue };
        if end > *cp && *cp >= kept_to && lid != 0 {
            out.push((lid, (*cp, end)));
            kept_to = end;
        }
    }
    out
}

/// What building the floating objects needs.
pub(crate) struct Build<'a> {
    /// The BLIP store and the stream holding BLIPs not embedded in it (WordDocument).
    pub(crate) bstore: &'a [&'a [u8]],
    pub(crate) delay: &'a [u8],
    /// Text box part ids by shape spid.
    pub(crate) stories: &'a HashMap<u32, u32>,
    /// Where the text box parts are: the shapes around them say how they show their text, and
    /// WordArt adds its own. The first watermark goes in its settings.
    pub(crate) doc: std::cell::RefCell<&'a mut Document>,
}

/// The floating objects anchored by `PlcfSpa` (at `pair`), as (absolute anchor CP, object),
/// sorted by CP. `cp_base` turns the PLC's CPs into absolute ones (the header subdocument's
/// start for `PlcSpaHdr`).
pub(crate) fn anchors(
    table: &[u8],
    pair: Option<(u32, u32)>,
    cp_base: u32,
    shapes: &HashMap<u32, Node>,
    header: bool,
    b: &Build,
    pics: &mut Pictures,
) -> Vec<(u32, InlineObject)> {
    let Some(pair) = pair else { return Vec::new() };
    let mut out = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for (cp, spa) in plc(table, pair, CB_SPA) {
        let i32_at = |o: usize| spa.get(o..o + 4).and_then(|b| b.try_into().ok()).map(i32::from_le_bytes).unwrap_or(0);
        let spid = i32_at(0) as u32;
        let [xl, yt, xr, yb] = [4, 8, 12, 16].map(i32_at);
        let flags = spa.get(20..22).map(|b| u16::from_le_bytes([b[0], b[1]])).unwrap_or(0);
        let Some(node) = shapes.get(&spid) else { continue };
        // Word anchors each shape once. A repeated spid would build another copy of the shape,
        // and of every member of a group, per anchor (#3710).
        if !seen.insert(spid) {
            continue;
        }
        match placed(node, [xl, yt, xr, yb], flags, header, b, pics) {
            Placed::Object(obj) => out.push((cp_base.saturating_add(cp), obj)),
            Placed::Watermark => {}
            Placed::Nothing => pics.dropped(cp_base.saturating_add(cp)),
        }
    }
    out.sort_by_key(|(cp, _)| *cp);
    out
}

/// What an anchored shape becomes.
pub(crate) enum Placed {
    Object(InlineObject),
    /// The document's watermark, in its settings.
    Watermark,
    Nothing,
}

/// The shape `node` whose anchor is `rect` (left, top, right, bottom in twips) with a `Spa`'s
/// `flags`.
pub(crate) fn placed(node: &Node, [xl, yt, xr, yb]: [i32; 4], flags: u16, header: bool, b: &Build, pics: &mut Pictures) -> Placed {
    let tw = |v: i64| (v as f32 / 20.0).clamp(-2.0 * MAX_PT, 2.0 * MAX_PT);
    let (mut x, mut y) = (tw(xl as i64), tw(yt as i64));
    let (mut w, mut h) = (tw(xr as i64 - xl as i64).clamp(0.0, MAX_PT), tw(yb as i64 - yt as i64).clamp(0.0, MAX_PT));
    let sp = node.sp();
    if on_its_side(sp.props.rot) {
        (x, y, w, h) = unturned(x, y, w, h);
    }
    let mut float = spa_float(flags, &sp.props);
    float.x = x;
    float.y = y;
    float.z = sp.z;
    float.set_spin(sp.spin());
    if header
        && let Some(mark) = watermark(sp, w, h)
    {
        // Drawn behind every page, so not as an object of its own.
        b.doc.borrow_mut().settings.watermark.get_or_insert(mark);
        return Placed::Watermark;
    }
    let obj = match node {
        Node::Shape(sp) => leaf(sp, w, h, float, b, pics),
        Node::Group(sp, members) => group(sp, members, w, h, float, b, pics),
    };
    obj.map_or(Placed::Nothing, Placed::Object)
}

/// Whether shape `sp` is WordArt: letters drawn as the shape says ([MS-ODRAW] §2.4.24).
pub(crate) fn is_art(sp: &Sp) -> bool {
    matches!(sp.spt, 24..=31 | 136..=175) && !sp.props.art.is_empty()
}

/// What stands for the part of inline WordArt `i` (`Pictures::arts`) until
/// [`finish_inline_art`]: no part has so high a number.
pub(crate) fn art_place(i: usize) -> u32 {
    u32::MAX - u32::try_from(i).unwrap_or(u32::MAX / 2).min(u32::MAX / 2)
}

/// Put the letters of the WordArt that is in line with text where its place was kept.
pub(crate) fn finish_inline_art(doc: &mut Document, arts: &[Sp]) {
    if arts.is_empty() {
        return;
    }
    let mut pics = Pictures::default();
    let first = art_place(arts.len() - 1);
    let none = HashMap::new();
    let mut ids: Vec<Option<u32>> = vec![None];
    ids.extend(doc.parts.keys().copied().map(Some));
    for id in ids {
        let blocks = match id {
            None => Some(&mut doc.body),
            Some(id) => doc.parts.get_mut(&id).map(|p| &mut p.blocks),
        };
        let Some(mut blocks) = blocks.map(std::mem::take) else { continue };
        let build = Build { bstore: &[], delay: &[], stories: &none, doc: std::cell::RefCell::new(&mut *doc) };
        for b in &mut blocks {
            craft_wordmodel::walk::each_para_mut(std::sync::Arc::make_mut(b), 0, &mut |p| {
                for obj in &mut p.objects {
                    let InlineObject::Shape { w, h, story: story @ Some(_), .. } = obj else { continue };
                    let Some(place) = story.filter(|s| *s >= first) else { continue };
                    *story = None;
                    let sp = arts.get((u32::MAX - place) as usize);
                    if let Some(art) = sp.and_then(|sp| draw(sp, *w, *h, Float::default(), &build, &mut pics)) {
                        *obj = art;
                    }
                }
            });
        }
        match id {
            None => doc.body = blocks,
            Some(id) => {
                if let Some(p) = doc.parts.get_mut(&id) {
                    p.blocks = blocks;
                }
            }
        }
    }
}

/// Word's text watermark (Design › Watermark), a WordArt shape of that name in a header, or one
/// centred both ways; any other WordArt there is a logo or a title.
pub(crate) fn watermark(sp: &Sp, w: f32, h: f32) -> Option<Watermark> {
    let p = &sp.props;
    let centred = p.posh == Some(2) && p.posv == Some(2);
    if !is_art(sp) || sp.props.art.trim().is_empty() || !(centred || p.name.starts_with("PowerPlusWaterMarkObject")) {
        return None;
    }
    let default = Watermark::default();
    Some(Watermark {
        text: p.art.chars().take(200).collect(),
        font: if p.art_font.is_empty() { default.font } else { p.art_font.chars().take(100).collect() },
        color: p.fill_color.unwrap_or(default.color),
        diagonal: p.rot != 0.0,
        semitransparent: p.fill_opacity.is_some_and(|o| o < 1.0),
        size: (w > 0.0 && h > 0.0).then_some([w, h]),
    })
}

/// Placement from a `Spa`'s flags (fHdr, bx, by, wr, wrk, fRcaSimple, fBelowText, fAnchorLock)
/// and the shape's position properties, which take precedence when present.
fn spa_float(flags: u16, p: &crate::officeart::Props) -> Float {
    let bx = (flags >> 1) & 3;
    let by = (flags >> 3) & 3;
    let wr = (flags >> 5) & 0xF;
    // Word can leave fBelowText off in the `Spa` of a shape whose own properties put it behind.
    let below = p.behind.unwrap_or(flags & (1 << 14) != 0);
    let wrap = match wr {
        1 => Wrap::TopAndBottom,
        3 => {
            if below {
                Wrap::BehindText
            } else {
                Wrap::InFrontOfText
            }
        }
        4 => Wrap::Tight,
        5 => Wrap::Through,
        _ => Wrap::Square,
    };
    let h_rel = match p.posrelh.unwrap_or(bx as u32) {
        0 => Anchor::Margin,
        1 => Anchor::Page,
        3 => Anchor::Character,
        _ => Anchor::Column,
    };
    let v_rel = match p.posrelv.unwrap_or(by as u32) {
        0 => Anchor::Margin,
        1 => Anchor::Page,
        3 => Anchor::Line,
        _ => Anchor::Paragraph,
    };
    let align = |v: Option<u32>| match v {
        Some(1) => Some(FloatAlign::Start),
        Some(2) => Some(FloatAlign::Center),
        Some(3) => Some(FloatAlign::End),
        Some(4) => Some(FloatAlign::Inside),
        Some(5) => Some(FloatAlign::Outside),
        _ => None,
    };
    // Distances from text, EMUs; Word's defaults are 0.125" at the sides, none above and below.
    let emu = |v: Option<u32>, def: f32| v.map_or(def, |e| (e as f32 / 12_700.0).clamp(0.0, MAX_PT));
    let [dl, dt, dr, db] = p.wrap_dist;
    Float {
        wrap,
        h_rel,
        v_rel,
        h_align: align(p.posh),
        v_align: align(p.posv),
        dist: emu(dl, 9.0).max(emu(dr, 9.0)),
        dist_top: emu(dt, 0.0),
        dist_bottom: emu(db, 0.0),
        // Layout in table cell off: placed outside the cell the shape is anchored in.
        outside_cell: p.layout_in_cell == Some(false),
        // With text around it, it can still be under that text and the other objects.
        behind: below && wr != 3,
        ..Float::default()
    }
}

#[cfg(test)]
thread_local! {
    /// How many shapes [`leaf`] has built on this thread, for tests that bound the reader's work.
    pub(crate) static LEAVES: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// One shape as a picture or a drawn shape, `w` × `h` points, noting what it loses.
fn leaf(sp: &Sp, w: f32, h: f32, float: Float, b: &Build, pics: &mut Pictures) -> Option<InlineObject> {
    let obj = draw(sp, w, h, float, b, pics);
    pics.unread.shape(sp, obj.is_some());
    obj
}

fn draw(sp: &Sp, w: f32, h: f32, float: Float, b: &Build, pics: &mut Pictures) -> Option<InlineObject> {
    #[cfg(test)]
    LEAVES.with(|n| n.set(n.get() + 1));
    let p = &sp.props;
    if let Some(pib) = p.pib {
        let media = pics.bse(pib, b.bstore, b.delay)?;
        return Some(InlineObject::Image { media, w, h, alt: p.alt.clone(), float, crop: p.crop, fx: p.picture_effects(), ole: None });
    }
    let story = b.stories.get(&sp.spid).copied().filter(|_| sp.textbox || sp.spt == 202);
    let mut figures = Vec::new();
    if is_art(sp) && b.doc.borrow().parts.len() < crate::MAX_PARTS {
        let width = p.line_width.map_or(0.75, |e| (e as f32 / 12_700.0).clamp(0.0, 100.0));
        let outline = (p.line != Some(false)).then(|| TextOutline { color: Some(p.line_color.unwrap_or(Rgb::BLACK)), width, transparency: 0.0 });
        let text: String = p.art.replace("\r\n", "\n").replace('\r', "\n").trim_end().chars().take(200).collect();
        let art = craft_docx::WordArt {
            text: &text,
            font: (!p.art_font.is_empty()).then(|| p.art_font.chars().take(100).collect()),
            bold: p.art_bold,
            italic: p.art_italic,
            color: (p.filled != Some(false)).then(|| {
                let ink = p.fill_color.unwrap_or(Rgb::WHITE);
                // A pattern: letters have one colour, halfway between its two, so that what is
                // under them (a draft's text) still reads as it does through the pattern.
                let back = if p.fill_type == 1 { p.fill_back.unwrap_or(Rgb::WHITE) } else { ink };
                let mid = |a: u8, b: u8| u8::midpoint(a, b);
                Rgb(mid(ink.0, back.0), mid(ink.1, back.1), mid(ink.2, back.2))
            }),
            outline,
            shadow: shadow(p),
            align: match p.art_align {
                2 => Some(craft_wordmodel::props::Align::Left),
                3 => Some(craft_wordmodel::props::Align::Right),
                _ => None,
            },
        };
        return Some(InlineObject::Shape {
            kind: ShapeKind::TextBox,
            w,
            h,
            fill: None,
            stroke: None,
            stroke_width: width,
            float,
            story: Some(art.add(&mut b.doc.borrow_mut(), w, h)),
            freeform: None,
            effects: Default::default(),
            extra: ShapeExtra { warp: craft_docx::mso_text_warp(sp.spt.into()), ..ShapeExtra::default() },
        });
    }
    let mut kind = match sp.spt {
        1 => ShapeKind::Rectangle,
        2 => ShapeKind::RoundedRectangle,
        3 => ShapeKind::Ellipse,
        4 => ShapeKind::Diamond,
        5 => ShapeKind::Triangle,
        6 => ShapeKind::RightTriangle,
        12 | 187 => ShapeKind::Star,
        13 | 69 => ShapeKind::Arrow,
        66 => ShapeKind::ArrowLeft,
        67 => ShapeKind::ArrowDown,
        68 => ShapeKind::ArrowUp,
        20 | 32 => ShapeKind::Line,
        74 => ShapeKind::Heart,
        202 => ShapeKind::TextBox,
        // Drawn point by point. Not read, better left out than drawn as a box.
        0 => {
            figures = p.path.figures()?;
            ShapeKind::Freeform
        }
        // How Word keeps a shape older versions don't have, such as a six-pointed star.
        100 => {
            figures = p.path.figures().unwrap_or_default();
            if figures.is_empty() { ShapeKind::Rectangle } else { ShapeKind::Freeform }
        }
        spt => craft_docx::mso_kind(spt.into()).unwrap_or(ShapeKind::Rectangle),
    };
    if story.is_some() && kind == ShapeKind::Rectangle {
        kind = ShapeKind::TextBox;
    }
    let line = kind.is_open();
    // Brackets and braces (85 to 88, bracket and brace pairs 185, 186) are unfilled unless
    // `fFilled` says otherwise, as Word's VML shapetypes for them say (`filled="f"`).
    let unfilled = p.filled == Some(false) || (matches!(sp.spt, 85..=88 | 185 | 186) && p.filled != Some(true));
    let fill = if line || unfilled { None } else { fill(p) };
    let stroke = if p.line == Some(false) { None } else { Some(p.line_color.unwrap_or(Rgb::BLACK)) };
    // Line widths are EMUs; Word's default is 0.75 pt.
    let stroke_width = p.line_width.map_or(0.75, |e| (e as f32 / 12_700.0).clamp(0.0, 100.0));
    // A preset with no kind of its own is drawn from its geometry.
    let painted = craft_docx::Painted { outline: stroke.is_some(), fill: fill.is_some() };
    let shape = craft_docx::mso_shape(sp.spt.into(), p.adjust, w, h, painted);
    if let Some(id) = story {
        if let Some(part) = b.doc.borrow_mut().parts.get_mut(&id) {
            let turned = float.rot != 0.0 || float.flip_h || float.flip_v;
            part.body = text_body(p, shape.area, turned && !craft_docx::turns_its_text(&p.drawing));
        }
    }
    let (mut freeform, preset) = shape.own.unzip();
    if sp.spt == 0 || !figures.is_empty() {
        let [l, t, r, btm] = p.path.space.map(f64::from);
        let paths: Vec<_> = figures.into_iter().map(|(d, fill, outline)| (d, craft_docx::Painted { outline, fill })).collect();
        freeform = Some(std::sync::Arc::new(craft_docx::drawn_geom(&paths, (r - l, btm - t), w, h, painted)?));
    } else if freeform.is_some() {
        kind = ShapeKind::Freeform;
    }
    // A picture that fills the shape is a member of its own under it, as in a DOCX.
    let picture = p.fill_pib.filter(|_| fill.is_some() && matches!(p.fill_type, 2 | 3)).and_then(|pib| pics.bse(pib, b.bstore, b.delay));
    let (fill, own, group) = if picture.is_some() { (None, Float::default(), Some(float)) } else { (fill, float, None) };
    let shape = InlineObject::Shape {
        kind,
        w,
        h,
        fill,
        stroke,
        stroke_width,
        float: own,
        story,
        freeform,
        effects: ShapeEffects { shadow: shadow(p), ..ShapeEffects::default() },
        extra: ShapeExtra { corner: shape.corner, ..line_look(p, preset) },
    };
    let (Some(media), Some(float)) = (picture, group) else { return Some(shape) };
    let picture = InlineObject::Image { media, w, h, alt: String::new(), float: Float::default(), crop: [0.0; 4], fx: Default::default(), ole: None };
    let children = [picture, shape].map(|obj| GroupChild { x: 0.0, y: 0.0, obj, link: Default::default() }).into();
    Some(InlineObject::Group { w, h, float, ch_w: w.max(1.0), ch_h: h.max(1.0), children, canvas: None })
}

/// The shadow a shape casts ([MS-ODRAW] §2.3.13), away from it and as large as it: one that lies
/// on the ground isn't told apart, and the second of a double or embossed one is left out, as in
/// the VML of a DOCX.
fn shadow(p: &Props) -> Option<Shadow> {
    if !p.shadow {
        return None;
    }
    // Word's default is 2 pt each way, in grey.
    let [dx, dy] = p.shadow_offset.map(|v| v.map_or(2.0, |v| v as f32 / 12_700.0));
    let line = (p.line != Some(false)).then(|| p.line_color.unwrap_or(Rgb::BLACK));
    let color = match p.shadow_color.map(|v| (v, v.to_le_bytes())) {
        // A darker (1) or lighter (2) shade of the fill (0xF0), or of the line if there is one (0xF1).
        Some((_, [of @ (0xF0 | 0xF1), way @ (1 | 2), amount, 0x10])) => {
            let from = line.filter(|_| of == 0xF1).or(p.fill_color).unwrap_or(Rgb::WHITE);
            Some(craft_docx::mso_shade(from, way == 1, amount))
        }
        Some((v, _)) => crate::officeart::color(v),
        None => None,
    };
    let shadow = Shadow {
        color: color.unwrap_or(Rgb(0x80, 0x80, 0x80)),
        transparency: 100.0 - p.shadow_opacity.unwrap_or(1.0) * 100.0,
        blur: p.shadow_softness as f32 / 12_700.0,
        distance: dx.hypot(dy),
        angle: dy.atan2(dx).to_degrees(),
        rot_with_shape: false,
    };
    Some(shadow.sanitized())
}

/// What fills a shape ([MS-ODRAW] §2.3.7): one colour or a gradient. Patterns show their colour.
pub(crate) fn fill(p: &Props) -> Option<Fill> {
    let clear = |opacity: Option<f32>| 100.0 - opacity.unwrap_or(1.0) * 100.0;
    let first = (p.fill_color.unwrap_or(Rgb::WHITE), clear(p.fill_opacity));
    if !(4..=8).contains(&p.fill_type) {
        return Fill::Solid { color: first.0, transparency: first.1 }.sanitized();
    }
    let shade = p.fill_shade.map(|(darken, amount)| craft_docx::mso_shade(first.0, darken, amount));
    let second = (shade.or(p.fill_back).unwrap_or(Rgb::WHITE), clear(p.fill_back_opacity));
    let through = p.fill_shades.iter().map(|&(color, at)| craft_wordmodel::wordart::GradStop { pos: at * 100.0, color, transparency: first.1 }).collect();
    // From the centre or the shape's edges; the others run along a line.
    let centre = matches!(p.fill_type, 5 | 6).then(|| p.fill_centre.map(|v| v * 100.0));
    craft_docx::mso_gradient([first, second], through, p.fill_focus as f32, centre, p.fill_angle)
}

/// How a shape shows its text ([MS-ODRAW] §2.3.21): its margins, where the text sits between top
/// and bottom, which way it runs and whether the shape grows with it; `area` is the part of the
/// frame its geometry gives the text, and `upright` whether the text stays
/// upright in a turned shape.
fn text_body(p: &Props, area: Option<[u32; 4]>, upright: bool) -> TextBody {
    let mut inset = TEXT_BOX_INSET;
    for (slot, v) in inset.iter_mut().zip(p.text_inset) {
        if let Some(v) = v {
            *slot = v.min(MAX_TEXT_BOX_INSET);
        }
    }
    TextBody {
        vert: match p.text_flow {
            1 | 3 => TextVert::Vert,
            2 => TextVert::Vert270,
            _ => TextVert::default(),
        },
        anchor: match p.text_anchor {
            1 | 4 => VAlign::Center,
            2 | 5 => VAlign::Bottom,
            _ => VAlign::Top,
        },
        inset: (inset != TEXT_BOX_INSET).then_some(inset),
        auto_fit: p.fit_text,
        no_wrap: p.no_wrap,
        area,
        upright,
        ..TextBody::default()
    }
}

/// How a shape's lines look: their dashes and arrowheads ([MS-ODRAW] §2.4.12 to §2.4.16), with the
/// `preset` it is saved as.
fn line_look(p: &Props, preset: Option<std::sync::Arc<String>>) -> ShapeExtra {
    let dash = match p.dash {
        1 => LineDash::SystemDash,
        2 => LineDash::SystemDot,
        3 => LineDash::SystemDashDot,
        4 => LineDash::SystemDashDotDot,
        5 => LineDash::Dot,
        6 => LineDash::Dash,
        7 => LineDash::LongDash,
        8 => LineDash::DashDot,
        9 => LineDash::LongDashDot,
        10 => LineDash::LongDashDotDot,
        _ => LineDash::Solid,
    };
    let size = |v: Option<u32>| match v {
        Some(0) => ArrowSize::Small,
        Some(2) => ArrowSize::Large,
        _ => ArrowSize::Medium,
    };
    let arrow = |end: usize| {
        let kind = match p.arrowheads.get(end).copied().unwrap_or(0) {
            1 => ArrowKind::Triangle,
            2 => ArrowKind::Stealth,
            3 => ArrowKind::Diamond,
            4 => ArrowKind::Oval,
            5 => ArrowKind::Arrow,
            _ => return None,
        };
        let [width, length] = p.arrow_sizes.get(end).copied().unwrap_or_default().map(size);
        Some(ArrowStyle { kind, width, length })
    };
    let (start, end) = (arrow(0), arrow(1));
    ShapeExtra {
        preset,
        dash,
        arrow_start: start.is_some(),
        arrow_end: end.is_some(),
        start_style: start.unwrap_or_default(),
        end_style: end.unwrap_or_default(),
        ..Default::default()
    }
}

/// A group: its members flattened into the group's own coordinate space (nested groups mapped
/// through their child anchors).
fn group(sp: &Sp, members: &[Node], w: f32, h: f32, float: Float, b: &Build, pics: &mut Pictures) -> Option<InlineObject> {
    let [l, t, r, btm] = sp.group_space.unwrap_or([0, 0, 0, 0]);
    let (cw, ch) = ((r as f64 - l as f64) as f32, (btm as f64 - t as f64) as f32);
    let (ch_w, ch_h) = if cw > 0.0 && ch > 0.0 { (cw, ch) } else { (w.max(1.0), h.max(1.0)) };
    // WordArt's letters are sized in points, and a shape on its side changes its width for its
    // height, so with either the members are placed in the group's own box.
    let own_box = |sp: &Sp| is_art(sp) || on_its_side(sp.props.rot);
    let (kx, ky) = if w > 0.0 && h > 0.0 && any_shape(members, &own_box) { (w / ch_w, h / ch_h) } else { (1.0, 1.0) };
    let (ch_w, ch_h) = (ch_w * kx, ch_h * ky);
    let mut children = Vec::new();
    // Map: outer = x0 + inner × s; the top group's space starts at its FSPGR origin.
    members_into(members, (-(l as f32) * kx, -(t as f32) * ky, kx, ky), 0, b, pics, &mut children);
    if children.is_empty() {
        return None;
    }
    Some(InlineObject::Group { w, h, float, ch_w, ch_h, children, canvas: None })
}

/// Whether a shape among `nodes`, or in a group of them, is `such`.
fn any_shape(nodes: &[Node], such: &dyn Fn(&Sp) -> bool) -> bool {
    nodes.iter().any(|n| match n {
        Node::Shape(sp) => such(sp),
        Node::Group(_, members) => any_shape(members, such),
    })
}

/// Whether a shape turned by `rot` degrees lies on its side: turned by 45°–135° or 225°–315°. Its
/// anchor holds its turned bounds then ([`unturned`]).
fn on_its_side(rot: f32) -> bool {
    let rot = craft_wordmodel::geom::normalize_degrees(if rot.is_finite() { rot } else { 0.0 });
    (45.0..135.0).contains(&rot) || (225.0..315.0).contains(&rot)
}

/// The frame of a shape before it is laid on its side: the other aspect, about the same centre.
fn unturned(x: f32, y: f32, w: f32, h: f32) -> (f32, f32, f32, f32) {
    (x + (w - h) / 2.0, y + (h - w) / 2.0, h, w)
}

fn members_into(nodes: &[Node], t: (f32, f32, f32, f32), depth: usize, b: &Build, pics: &mut Pictures, out: &mut Vec<GroupChild>) {
    let (x0, y0, sx, sy) = t;
    let fit = |v: f32| if v.is_finite() { v.clamp(-1e7, 1e7) } else { 0.0 };
    for n in nodes {
        if out.len() >= craft_wordmodel::para::MAX_GROUP_CHILDREN {
            return;
        }
        let sp = n.sp();
        let Some([l, t, r, btm]) = sp.child else { continue };
        let (ox, oy) = (l as f32, t as f32);
        let (ew, eh) = ((r as f64 - l as f64) as f32, (btm as f64 - t as f64) as f32);
        match n {
            Node::Group(_, members) => {
                if depth >= MAX_GROUP_DEPTH {
                    continue;
                }
                let [gl, gt, gr, gb] = sp.group_space.unwrap_or([l, t, r, btm]);
                let (gw, gh) = ((gr as f64 - gl as f64) as f32, (gb as f64 - gt as f64) as f32);
                let (kx, ky) = if gw > 0.0 && gh > 0.0 { (ew / gw, eh / gh) } else { (1.0, 1.0) };
                let nt = (fit(x0 + (ox - gl as f32 * kx) * sx), fit(y0 + (oy - gt as f32 * ky) * sy), fit(sx * kx), fit(sy * ky));
                members_into(members, nt, depth + 1, b, pics, out);
            }
            Node::Shape(sp) => {
                let mut float = Float::default();
                float.set_spin(sp.spin());
                let (mut x, mut y, mut w, mut h) = (fit(x0 + ox * sx), fit(y0 + oy * sy), fit(ew * sx).max(0.0), fit(eh * sy).max(0.0));
                if on_its_side(float.rot) {
                    (x, y, w, h) = unturned(x, y, w, h);
                }
                if let Some(obj) = leaf(sp, w, h, float, b, pics) {
                    out.push(GroupChild { link: None, x, y, obj });
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_shape_says_where_its_text_goes() {
        let p = Props { text_inset: [Some(0), None, Some(u32::MAX), None], text_anchor: 1, text_flow: 2, fit_text: true, no_wrap: true, ..Default::default() };
        let body = text_body(&p, Some([1, 2, 3, 4]), false);
        let inset = body.inset.expect("margins of its own");
        assert_eq!((inset[0], inset[1], inset[2]), (0, TEXT_BOX_INSET[1], MAX_TEXT_BOX_INSET));
        assert!(body.anchor == VAlign::Center && body.vert == TextVert::Vert270 && body.auto_fit && body.no_wrap && body.area == Some([1, 2, 3, 4]));
        assert_eq!(text_body(&Props::default(), None, false), TextBody::default());
    }

    #[test]
    fn a_connector_has_the_arrowheads_and_dashes_its_line_says() {
        let p = Props { arrowheads: [0, 1], dash: 6, ..Default::default() };
        let look = line_look(&p, None);
        assert!(!look.arrow_start && look.arrow_end && look.dash != Default::default());
    }

    /// A connector on its side in an organisation chart: its anchor is the room it takes turned.
    #[test]
    fn a_shape_on_its_side_in_a_group_keeps_the_room_its_anchor_gives() {
        let shape = |rot: f32, child: [i32; 4]| Node::Shape(Sp { spt: 1, props: Props { rot, ..Default::default() }, child: Some(child), ..Default::default() });
        let chart = Sp { group_space: Some([0, 0, 1000, 1000]), ..Default::default() };
        let members = [shape(0.0, [100, 100, 500, 200]), shape(270.0, [100, 100, 500, 200])];
        let mut doc = Document::default();
        let b = Build { bstore: &[], delay: &[], stories: &HashMap::new(), doc: std::cell::RefCell::new(&mut doc) };
        // Twice as wide as its members' space.
        let Some(InlineObject::Group { children, .. }) = group(&chart, &members, 200.0, 100.0, Float::default(), &b, &mut Pictures::default()) else { panic!() };
        let room: Vec<[f32; 4]> = children
            .iter()
            .map(|c| {
                let (w, h, float) = c.obj.frame().unwrap();
                let (across, down) = float.spin().extent(w, h);
                [c.x + (w - across) / 2.0, c.y + (h - down) / 2.0, across, down]
            })
            .collect();
        assert!(room[0].iter().zip(&room[1]).all(|(a, b)| (a - b).abs() < 0.01), "{room:?}");
    }
}
