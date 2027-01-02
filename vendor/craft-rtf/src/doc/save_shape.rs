//! Leaf: pictures, shapes, text boxes and groups, written for [`Saver`]. One in line with the
//! text or floating is a `\shp` with its properties (`\sp`), except for a picture in line, which
//! is a plain `\pict` that every reader shows.

use craft_wordmodel::connector::{ArrowKind, ArrowSize, ArrowStyle};
use craft_wordmodel::fill::{Fill, GradientKind};
use craft_wordmodel::freeform::Freeform;
use craft_wordmodel::line_dash::LineDash;
use craft_wordmodel::para::{Anchor, Float, FloatAlign, ShapeKind, Wrap, WrapText};
use craft_wordmodel::props::{TextVert, VAlign};
use craft_wordmodel::{InlineObject, Rgb};

use super::export::{esc, to_png};
use super::save::{Saver, Story, twips, units};
use super::model;

/// EMUs of `v` points.
fn emu(v: f32) -> i64 {
    units(v, 12_700.0)
}

/// One property of a shape.
fn sp(out: &mut String, name: &str, value: impl std::fmt::Display) {
    out.push_str(&format!("{{\\sp{{\\sn {name}}}{{\\sv {value}}}}}"));
}

/// A colour as shapes have it, `0x00BBGGRR`.
fn colorref(c: Rgb) -> i64 {
    i64::from(c.0) | i64::from(c.1) << 8 | i64::from(c.2) << 16
}

/// The page's background, which every page shows.
pub(super) fn background(c: Rgb) -> String {
    let mut p = String::new();
    sp(&mut p, "shapeType", 1);
    sp(&mut p, "fillColor", colorref(c));
    sp(&mut p, "fFilled", 1);
    sp(&mut p, "fLine", 0);
    sp(&mut p, "fBackground", 1);
    format!("\\viewbksp1{{\\*\\background{{\\shp{{\\*\\shpinst\\shpleft0\\shptop0\\shpright0\\shpbottom0{p}}}}}}}\n")
}

/// An opacity as shapes have it, in 65536ths, from a transparency in percent.
fn opacity(transparency: f32) -> i64 {
    65_536 - units(transparency.clamp(0.0, 100.0), 655.36)
}

fn flag(out: &mut String, name: &str, on: bool) {
    sp(out, name, i32::from(on));
}

/// The `shapeType` of a kind of shape; 0 for one drawn point by point.
fn shape_type(kind: ShapeKind) -> i64 {
    match kind {
        ShapeKind::Rectangle | ShapeKind::Frame => 1,
        ShapeKind::RoundedRectangle => 2,
        ShapeKind::Ellipse => 3,
        ShapeKind::FlowchartOr => 124,
        ShapeKind::Diamond => 4,
        ShapeKind::Triangle => 5,
        ShapeKind::RightTriangle => 6,
        ShapeKind::Star => 12,
        ShapeKind::Arrow => 13,
        ShapeKind::ArrowLeft => 66,
        ShapeKind::ArrowDown => 67,
        ShapeKind::ArrowUp => 68,
        ShapeKind::Heart => 74,
        ShapeKind::Line => 20,
        ShapeKind::StraightConnector => 32,
        ShapeKind::ElbowConnector => 34,
        ShapeKind::CurvedConnector => 38,
        ShapeKind::TextBox => 202,
        ShapeKind::Freeform => 0,
    }
}

fn align(a: FloatAlign) -> i64 {
    match a {
        FloatAlign::Start => 1,
        FloatAlign::Center => 2,
        FloatAlign::End => 3,
        FloatAlign::Inside => 4,
        FloatAlign::Outside => 5,
    }
}

fn dash(d: &LineDash) -> i64 {
    match d {
        LineDash::Solid => 0,
        LineDash::SystemDash => 1,
        LineDash::SystemDot => 2,
        LineDash::SystemDashDot => 3,
        LineDash::SystemDashDotDot => 4,
        LineDash::Dot => 5,
        LineDash::Dash | LineDash::Custom(_) => 6,
        LineDash::LongDash => 7,
        LineDash::DashDot => 8,
        LineDash::LongDashDot => 9,
        LineDash::LongDashDotDot => 10,
    }
}

fn arrow(out: &mut String, end: &str, a: &ArrowStyle) {
    let kind = match a.kind {
        ArrowKind::Triangle => 1,
        ArrowKind::Stealth => 2,
        ArrowKind::Diamond => 3,
        ArrowKind::Oval => 4,
        ArrowKind::Arrow => 5,
    };
    let size = |s: ArrowSize| match s {
        ArrowSize::Small => 0,
        ArrowSize::Medium => 1,
        ArrowSize::Large => 2,
    };
    sp(out, &format!("line{end}Arrowhead"), kind);
    sp(out, &format!("line{end}ArrowWidth"), size(a.width));
    sp(out, &format!("line{end}ArrowLength"), size(a.length));
}

/// The geometry of a shape drawn point by point: its points and how they are joined.
fn geometry(out: &mut String, f: &Freeform) {
    let (mut points, mut joins) = (Vec::new(), Vec::new());
    let unit = |v: f32| units(v, 20.0);
    for p in &f.paths {
        let Some((first, rest)) = p.pts.split_first() else { continue };
        points.push(*first);
        // Move, lines (how many), no fill, no line, close, end of the path.
        joins.push(0x4000);
        if !rest.is_empty() {
            points.extend_from_slice(rest);
            joins.push(rest.len().min(0x1FFF));
        }
        if p.no_fill {
            joins.push(0xAA00);
        }
        if p.no_stroke {
            joins.push(0xAB00);
        }
        if p.closed {
            joins.push(0x6001);
        }
        joins.push(0x8000);
    }
    sp(out, "geoLeft", 0);
    sp(out, "geoTop", 0);
    sp(out, "geoRight", unit(f.w).max(1));
    sp(out, "geoBottom", unit(f.h).max(1));
    sp(out, "shapePath", 4);
    let list: String = points.iter().map(|[x, y]| format!(";({},{})", unit(*x), unit(*y))).collect();
    sp(out, "pVerticies", format!("8;{}{list}", points.len()));
    let list: String = joins.iter().map(|j| format!(";{j}")).collect();
    sp(out, "pSegmentInfo", format!("2;{}{list}", joins.len()));
}

fn fill(out: &mut String, f: Option<&Fill>) {
    flag(out, "fFilled", f.is_some());
    match f {
        None => {}
        Some(Fill::Solid { color, transparency }) => {
            sp(out, "fillColor", colorref(*color));
            if *transparency > 0.0 {
                sp(out, "fillOpacity", opacity(*transparency));
            }
        }
        Some(Fill::Gradient(g)) => {
            let (Some(first), Some(last)) = (g.stops.first(), g.stops.last()) else { return };
            // From the colour at the end to that at the start, turned the other way round.
            match g.kind {
                GradientKind::Linear { angle, .. } => {
                    sp(out, "fillType", 7);
                    sp(out, "fillAngle", units((270.0 - angle).rem_euclid(360.0) - 360.0, 65_536.0));
                }
                _ => {
                    sp(out, "fillType", 5);
                    for side in ["Left", "Top", "Right", "Bottom"] {
                        sp(out, &format!("fillTo{side}"), 32_768);
                    }
                }
            }
            sp(out, "fillFocus", 100);
            sp(out, "fillColor", colorref(first.color));
            sp(out, "fillBackColor", colorref(last.color));
            if first.transparency > 0.0 {
                sp(out, "fillOpacity", opacity(first.transparency));
            }
            if last.transparency > 0.0 {
                sp(out, "fillBackOpacity", opacity(last.transparency));
            }
        }
        // Its two colours mixed: RTF's own patterns are pictures.
        Some(Fill::Pattern(p)) => {
            let mid = |a: u8, b: u8| u8::midpoint(a, b);
            sp(out, "fillColor", colorref(Rgb(mid(p.fg.0, p.bg.0), mid(p.fg.1, p.bg.1), mid(p.fg.2, p.bg.2))));
        }
    }
}

/// A picture's own size and how much of it is left out of each side, from the size it is shown
/// at and its crop: `\picwgoal` is the whole picture's.
fn uncropped(w: f32, h: f32, crop: [f32; 4]) -> ([f32; 2], [f32; 4]) {
    let c = crop.map(|v| if v.is_finite() { v.clamp(-4.0, 0.99) } else { 0.0 });
    let whole = |shown: f32, a: f32, b: f32| if 1.0 - a - b > 0.01 { shown / (1.0 - a - b) } else { shown };
    let (pw, ph) = (whole(w, c[0], c[2]), whole(h, c[1], c[3]));
    ([pw, ph], [c[0] * pw, c[1] * ph, c[2] * pw, c[3] * ph])
}

/// `bytes` in hexadecimal.
pub(super) fn hex(bytes: &[u8], out: &mut String) {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    for b in bytes {
        for d in [b >> 4, b & 15] {
            out.push(HEX.get(usize::from(d)).copied().unwrap_or(b'0') as char);
        }
    }
}

/// A `\pict` of `data`, `w` × `h` points, with the properties `props`; none for a picture that
/// can't be read.
fn picture(data: &[u8], ext: &str, (w, h): (f32, f32), crop: [f32; 4], props: &str) -> Option<String> {
    let ([w, h], crop) = uncropped(w, h, crop);
    // A metafile's `\picw`/`\pich` are its size in 0.01 mm (#4259).
    let hundredths = ((w * 2540.0 / 72.0).round() as i64, (h * 2540.0 / 72.0).round() as i64);
    let png;
    let (data, blip): (&[u8], _) = match ext {
        "png" => (data, "\\pngblip"),
        "jpeg" | "jpg" => (data, "\\jpegblip"),
        // The bytes decide, as on reading: an EMF starts with its header record, type 1 (a DOCX
        // may store one under `.wmf`).
        "emf" | "wmf" if data.starts_with(&[1, 0, 0, 0]) => (data, "\\emfblip"),
        // RTF holds a WMF without its 22-byte placeable header.
        "emf" | "wmf" if data.starts_with(&[0xD7, 0xCD, 0xC6, 0x9A]) => (data.get(22..).unwrap_or_default(), "\\wmetafile8"),
        "emf" | "wmf" => (data, "\\wmetafile8"),
        _ => {
            png = to_png(data)?;
            (&png, "\\pngblip")
        }
    };
    // A placeable header with nothing after it leaves no picture to write.
    if data.is_empty() {
        return None;
    }
    let (pw, ph) = match blip {
        "\\emfblip" | "\\wmetafile8" => hundredths,
        _ => model::image_px(data).map_or((1, 1), |(a, b)| (i64::from(a), i64::from(b))),
    };
    let mut out = String::with_capacity(data.len() * 2 + data.len() / 32 + props.len() + 160);
    out.push_str("{\\pict");
    if !props.is_empty() {
        out.push_str(&format!("{{\\*\\picprop{props}}}"));
    }
    for (side, v) in ["l", "t", "r", "b"].into_iter().zip(crop) {
        if twips(v) != 0 {
            out.push_str(&format!("\\piccrop{side}{}", twips(v)));
        }
    }
    out.push_str(&format!("{blip}\\picw{pw}\\pich{ph}\\picwgoal{}\\pichgoal{}\n", (w * 20.0).round() as i64, (h * 20.0).round() as i64));
    for chunk in data.chunks(64) {
        hex(chunk, &mut out);
        out.push('\n');
    }
    out.push('}');
    Some(out)
}

/// Where a shape is: on the page, or in its group (its left, top, right and bottom there).
#[derive(Clone, Copy)]
enum At<'a> {
    Page(&'a Float),
    Group(&'a Float, [i64; 4]),
}

impl Saver<'_> {
    /// A picture, shape or group in the text, which leads to `link`.
    pub(super) fn drawing(&mut self, o: &InlineObject, link: Option<&str>, out: &mut String) {
        let Some((w, h, float)) = o.frame() else { return };
        if let InlineObject::Image { media, alt, crop, ole, .. } = o
            && float.wrap == Wrap::Inline
            && float.rot == 0.0
            && !float.flip_h
            && !float.flip_v
        {
            let mut props = String::new();
            if !alt.is_empty() {
                sp(&mut props, "wzDescription", esc(alt));
            }
            if let Some(p) = self.picture_of(media, (w, h), *crop, &props) {
                let file = ole.as_deref().and_then(|ole| super::object::write(self.doc, ole, (w, h), &p));
                out.push_str(file.as_deref().unwrap_or(&p));
            }
            return;
        }
        let float = float.clone();
        self.shape(o, At::Page(&float), link, out);
    }

    fn picture_of(&self, media: &str, size: (f32, f32), crop: [f32; 4], props: &str) -> Option<String> {
        let data = self.doc.media.get(media)?;
        picture(data, &model::media_ext(media, data), size, crop, props)
    }

    fn shape(&mut self, o: &InlineObject, at: At, link: Option<&str>, out: &mut String) {
        let Some((w, h, _)) = o.frame() else { return };
        let mut p = String::new();
        // A picture that can't be read leaves no empty frame.
        let pib = match o {
            InlineObject::Image { media, .. } => match self.picture_of(media, (w, h), [0.0; 4], "") {
                Some(pict) => Some(pict),
                None => return,
            },
            _ => None,
        };
        let group = matches!(o, InlineObject::Group { .. });
        out.push_str(if group { "{\\shpgrp{\\*\\shpinst" } else { "{\\shp{\\*\\shpinst" });
        self.shapes += 1;
        let id = 1024 + self.shapes;
        let float = match at {
            At::Page(f) => {
                self.place(f, w, h, id, out, &mut p);
                f
            }
            At::Group(f, sides) => {
                for (side, v) in ["Left", "Top", "Right", "Bottom"].into_iter().zip(sides) {
                    sp(&mut p, &format!("rel{side}"), v);
                }
                flag(&mut p, "fRelFlipH", f.flip_h);
                flag(&mut p, "fRelFlipV", f.flip_v);
                if f.rot != 0.0 {
                    sp(&mut p, "relRotation", units(vml_deg(f), 65_536.0));
                }
                f
            }
        };
        if matches!(at, At::Page(_)) {
            for (name, on) in [("fFlipH", float.flip_h), ("fFlipV", float.flip_v)] {
                if on {
                    flag(&mut p, name, true);
                }
            }
            if float.rot != 0.0 {
                sp(&mut p, "rotation", units(vml_deg(float), 65_536.0));
            }
        }
        let alt = o.alt_text();
        if !alt.is_empty() {
            sp(&mut p, "wzDescription", esc(alt));
        }
        if !float.alt.title.is_empty() {
            sp(&mut p, "wzTooltip", esc(&float.alt.title));
        }
        if float.hidden {
            flag(&mut p, "fHidden", true);
        }
        if let Some(l) = link.filter(|l| craft_wordmodel::link::is_safe_href(l)) {
            p.push_str(&format!("{{\\sp{{\\sn pihlShape}}{{\\sv {{\\*\\hl{{\\hlfr }}{{\\hlsrc {}}}}}}}}}", esc(l)));
        }
        let mut text = String::new();
        let mut members = String::new();
        match o {
            InlineObject::Image { crop, fx, .. } => {
                sp(&mut p, "shapeType", 75);
                for (name, v) in ["cropFromLeft", "cropFromTop", "cropFromRight", "cropFromBottom"].into_iter().zip(crop) {
                    if *v != 0.0 {
                        sp(&mut p, name, units(*v, 65_536.0));
                    }
                }
                flag(&mut p, "fLine", fx.outline.is_some());
                if let Some(pict) = pib {
                    sp(&mut p, "pib", pict);
                }
            }
            InlineObject::Shape { kind, fill: f, stroke, stroke_width, story, freeform, effects, extra, .. } => {
                let points = freeform.as_deref().filter(|_| *kind == ShapeKind::Freeform);
                sp(&mut p, "shapeType", shape_type(*kind));
                if let Some(points) = points {
                    geometry(&mut p, points);
                }
                fill(&mut p, f.as_ref().filter(|_| !kind.is_open()));
                flag(&mut p, "fLine", stroke.is_some());
                if let Some(c) = stroke {
                    sp(&mut p, "lineColor", colorref(*c));
                    sp(&mut p, "lineWidth", emu(*stroke_width).max(0));
                    if extra.dash != LineDash::Solid {
                        sp(&mut p, "lineDashing", dash(&extra.dash));
                    }
                }
                if extra.arrow_start {
                    arrow(&mut p, "Start", &extra.start_style);
                }
                if extra.arrow_end {
                    arrow(&mut p, "End", &extra.end_style);
                }
                // In 21600ths of the shorter side, where the model has 100000ths.
                if let Some(c) = extra.corner.filter(|_| *kind == ShapeKind::RoundedRectangle) {
                    sp(&mut p, "adjustValue", i64::from(c) * 21_600 / 100_000);
                }
                if let Some(s) = &effects.shadow {
                    flag(&mut p, "fShadow", true);
                    sp(&mut p, "shadowColor", colorref(s.color));
                    sp(&mut p, "shadowOpacity", opacity(s.transparency));
                    let turn = s.angle.to_radians();
                    sp(&mut p, "shadowOffsetX", emu(s.distance * turn.cos()));
                    sp(&mut p, "shadowOffsetY", emu(s.distance * turn.sin()));
                }
                if let Some(part) = story.and_then(|id| self.doc.parts.get(&id)) {
                    let b = &part.body;
                    for (name, v) in ["dxTextLeft", "dyTextTop", "dxTextRight", "dyTextBottom"].into_iter().zip(b.inset.iter().flatten()) {
                        sp(&mut p, name, v);
                    }
                    match b.anchor {
                        VAlign::Top => {}
                        VAlign::Center => sp(&mut p, "anchorText", 1),
                        VAlign::Bottom => sp(&mut p, "anchorText", 2),
                    }
                    match b.vert {
                        TextVert::Horz => {}
                        TextVert::Vert270 => sp(&mut p, "txflTextFlow", 2),
                        TextVert::Vert | TextVert::VertLeftToRight => sp(&mut p, "txflTextFlow", 3),
                        TextVert::Stacked => sp(&mut p, "txflTextFlow", 5),
                    }
                    if b.auto_fit {
                        flag(&mut p, "fFitShapeToText", true);
                    }
                    if b.no_wrap {
                        sp(&mut p, "WrapText", 2);
                    }
                    self.apart(&part.blocks, Story::Apart, &mut text);
                }
            }
            InlineObject::Group { ch_w, ch_h, children, canvas, .. } => {
                // The members' places are whole numbers: a hundredth of a unit of theirs each.
                let unit = |v: f32| units(v, 100.0);
                sp(&mut p, "groupLeft", 0);
                sp(&mut p, "groupTop", 0);
                sp(&mut p, "groupRight", unit(*ch_w).max(1));
                sp(&mut p, "groupBottom", unit(*ch_h).max(1));
                if let Some(back) = canvas.as_ref().filter(|c| c.fill.is_some() || c.stroke.is_some()) {
                    let sides = [0, 0, unit(*ch_w), unit(*ch_h)];
                    let back = InlineObject::Shape {
                        kind: ShapeKind::Rectangle,
                        w,
                        h,
                        fill: back.fill.clone(),
                        stroke: back.stroke,
                        stroke_width: back.stroke_width,
                        float: Float::default(),
                        story: None,
                        freeform: None,
                        effects: Default::default(),
                        extra: Default::default(),
                    };
                    self.shape(&back, At::Group(&Float::default(), sides), None, &mut members);
                }
                for c in children {
                    let Some((cw, ch, f)) = c.obj.frame() else { continue };
                    let f = f.clone();
                    let sides = [unit(c.x), unit(c.y), unit(c.x + cw), unit(c.y + ch)];
                    self.shape(&c.obj, At::Group(&f, sides), c.link.as_deref(), &mut members);
                }
            }
            _ => {}
        }
        out.push_str(&p);
        if !text.is_empty() {
            out.push_str(&format!("{{\\shptxt {text}}}"));
        }
        out.push_str(&members);
        out.push_str("}}\n");
    }

    /// The watermark `m`: WordArt by the name Word gives it, in the middle of the page.
    pub(super) fn watermark(&mut self, m: &craft_wordmodel::Watermark) -> String {
        let s = self.section_now();
        let [w, h] = m.frame(s.page_w, s.page_h);
        self.shapes += 1;
        let id = 1024 + self.shapes;
        let (mut out, mut p) = (String::from("{\\shp{\\*\\shpinst"), String::new());
        let centre = Some(FloatAlign::Center);
        let f = Float { wrap: Wrap::BehindText, h_rel: Anchor::Margin, v_rel: Anchor::Margin, h_align: centre, v_align: centre, ..Float::default() };
        self.place(&f, w, h, id, &mut out, &mut p);
        sp(&mut p, "shapeType", 136);
        if m.diagonal {
            sp(&mut p, "rotation", 315 * 65_536);
        }
        sp(&mut p, "gtextUNICODE", esc(&m.text));
        sp(&mut p, "gtextFont", esc(&m.font));
        sp(&mut p, "gtextSize", 65_536);
        sp(&mut p, "fillColor", colorref(m.color));
        if m.semitransparent {
            sp(&mut p, "fillOpacity", 32_768);
        }
        flag(&mut p, "fLine", false);
        sp(&mut p, "wzName", format!("PowerPlusWaterMarkObject{id}"));
        out.push_str(&p);
        out.push_str("}}");
        out
    }

    /// A floating object's place and wrapping, in `\shpinst`'s own words and as properties.
    fn place(&self, f: &Float, w: f32, h: f32, id: usize, out: &mut String, p: &mut String) {
        let inline = f.wrap == Wrap::Inline;
        let s = self.section_now();
        // The areas RTF doesn't know, measured from the page's edges.
        let (h_rel, dx) = match f.h_rel {
            Anchor::Page | Anchor::LeftMargin => (1, 0.0),
            Anchor::RightMargin => (1, s.page_w - s.margin_right),
            Anchor::Margin | Anchor::InsideMargin | Anchor::OutsideMargin => (0, 0.0),
            Anchor::Character => (3, 0.0),
            _ => (2, 0.0),
        };
        let (v_rel, dy) = match f.v_rel {
            Anchor::Page | Anchor::TopMargin => (1, 0.0),
            Anchor::BottomMargin => (1, s.page_h - s.margin_bottom.abs()),
            Anchor::Margin => (0, 0.0),
            Anchor::Line => (3, 0.0),
            _ => (2, 0.0),
        };
        let (x, y) = if inline { (0.0, 0.0) } else { (f.x + dx, f.y + dy) };
        // An edge at a time, so that the size is kept whatever its place rounds to.
        let (left, top) = (twips(x), twips(y));
        let (wr, side) = match f.wrap {
            Wrap::Inline | Wrap::BehindText | Wrap::InFrontOfText => (3, 0),
            Wrap::TopAndBottom => (1, 0),
            Wrap::Square => (2, 1),
            Wrap::Tight => (4, 1),
            Wrap::Through => (5, 1),
        };
        let side = match f.wrap_text {
            _ if side == 0 => 0,
            WrapText::BothSides => 0,
            WrapText::Left => 1,
            WrapText::Right => 2,
            WrapText::Largest => 3,
        };
        let behind = f.wrap == Wrap::BehindText || f.behind;
        let bx = ["\\shpbxmargin", "\\shpbxpage", "\\shpbxcolumn", "\\shpbxcolumn"].get(h_rel).copied().unwrap_or_default();
        let by = ["\\shpbymargin", "\\shpbypage", "\\shpbypara", "\\shpbypara"].get(v_rel).copied().unwrap_or_default();
        let header = i32::from(self.in_header());
        out.push_str(&format!(
            "\\shpleft{left}\\shptop{top}\\shpright{}\\shpbottom{}\\shpfhdr{header}{bx}\\shpbxignore{by}\\shpbyignore\\shpwr{wr}\\shpwrk{side}\\shpfblwtxt{}\\shpz{}\\shplid{id}",
            left + twips(w),
            top + twips(h),
            i32::from(behind),
            if f.z > 0 { f.z as usize - 1 } else { self.shapes },
        ));
        if inline {
            flag(p, "fPseudoInline", true);
            return;
        }
        if let Some(a) = f.h_align {
            sp(p, "posh", align(a));
        }
        sp(p, "posrelh", h_rel);
        if let Some(a) = f.v_align {
            sp(p, "posv", align(a));
        }
        sp(p, "posrelv", v_rel);
        for (name, v, usual) in
            [("dxWrapDistLeft", f.dist, 9.0), ("dxWrapDistRight", f.dist, 9.0), ("dyWrapDistTop", f.dist_top, 0.0), ("dyWrapDistBottom", f.dist_bottom, 0.0)]
        {
            if v != usual {
                sp(p, name, emu(v).max(0));
            }
        }
        flag(p, "fBehindDocument", behind);
        flag(p, "fLayoutInCell", !f.outside_cell);
    }
}

/// The angle of `f` as RTF says it: turned first and mirrored after, as in a .doc file.
fn vml_deg(f: &craft_wordmodel::para::Float) -> f32 {
    craft_wordmodel::geom::Spin::new(f.rot, f.flip_h, f.flip_v).vml_deg()
}
