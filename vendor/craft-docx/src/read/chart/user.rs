//! What was drawn by hand over a chart (`c:userShapes`, ECMA-376 Part 1 §21.3): text boxes, plain
//! shapes, lines and pictures, each placed by shares of the chart.

use craft_wordmodel::graphic::{GraphicItem, PathSeg, TextAlign};
use craft_wordmodel::para::ShapeKind;
use craft_wordmodel::props::Rgb;

use super::canvas::{Rect, put};
use super::parse::truthy;
use super::style::{Ground, Style};
use crate::read::drawing_color::color;
use crate::units::{int, measure};
use crate::xml::El;

/// Most objects read from one chart's drawing.
const MAX_OBJECTS: usize = 200;
/// Most lines of text one of them keeps.
const MAX_LINES: usize = 60;
/// Size of a text that states none, points.
const SIZE: f32 = 11.0;
/// EMU per point.
const EMU_PT: f32 = 12_700.0;

/// The objects of drawing part `root` over a chart of `w` x `h` points. `image` maps a relationship
/// id of that part to a `Document::media` key.
pub(crate) fn user_items(root: &El, theme: &[Rgb], w: f32, h: f32, image: &mut dyn FnMut(&str) -> Option<String>) -> Vec<GraphicItem> {
    let mut out = Vec::new();
    if !(w.is_finite() && h.is_finite() && w > 0.0 && h > 0.0) {
        return out;
    }
    for a in root.els().take(MAX_OBJECTS) {
        let Some(r) = place(a, w, h) else { continue };
        for o in a.els() {
            match o.name.as_str() {
                "cdr:sp" | "cdr:cxnSp" => shape(&mut out, o, r, theme),
                "cdr:pic" => {
                    let blip = o.child("cdr:blipFill").and_then(|f| f.child("a:blip")).and_then(|b| b.attr("r:embed"));
                    if let Some(media) = blip.and_then(&mut *image) {
                        out.push(GraphicItem::Image { rect: r.arr(), media });
                    }
                }
                _ => {}
            }
        }
    }
    out
}

/// Where an anchor puts its object: between two corners, or from one with a size of its own.
fn place(a: &El, w: f32, h: f32) -> Option<Rect> {
    let corner = |n: &str| {
        let c = a.child(n)?;
        let at = |n: &str| c.child(n)?.text().trim().parse::<f32>().ok().filter(|v| v.is_finite()).map(|v| v.clamp(-1.0, 2.0));
        Some((at("cdr:x")? * w, at("cdr:y")? * h))
    };
    let (x, y) = corner("cdr:from")?;
    let (x1, y1) = match a.name.as_str() {
        "cdr:relSizeAnchor" => corner("cdr:to")?,
        "cdr:absSizeAnchor" => {
            let ext = a.child("cdr:ext")?;
            let len = |n: &str| ext.attr(n).and_then(|v| measure(v, EMU_PT)).map(|v| v.clamp(0.0, 10_000.0));
            (x + len("cx")?, y + len("cy")?)
        }
        _ => return None,
    };
    Some(Rect { x: x.min(x1), y: y.min(y1), w: (x1 - x).abs(), h: (y1 - y).abs() })
}

/// A shape or line in `r`, the room it takes once turned, and its text.
fn shape(out: &mut Vec<GraphicItem>, sp: &El, r: Rect, theme: &[Rgb]) {
    let props = sp.child("cdr:spPr");
    let mut look = Ground::of(props, theme);
    let style = |n: &str| sp.child("cdr:style").and_then(|s| s.child(n)).filter(|e| e.attr("idx") != Some("0")).and_then(|e| color(e, theme));
    let states = |e: Option<&El>| e.is_some_and(|e| e.els().any(|e| matches!(e.name.as_str(), "a:noFill" | "a:solidFill" | "a:gradFill" | "a:pattFill" | "a:blipFill")));
    if !states(props) {
        look.fill = style("a:fillRef");
    }
    if !states(props.and_then(|p| p.child("a:ln"))) {
        look.stroke = style("a:lnRef");
    }
    let xfrm = props.and_then(|p| p.child("a:xfrm"));
    let flip = |n: &str| xfrm.and_then(|x| x.attr(n)).is_some_and(truthy);
    let kind = props.and_then(|p| p.child("a:prstGeom")).and_then(|g| g.attr("prst")).unwrap_or("rect");
    if kind == "line" || kind.starts_with("straightConnector") {
        let (y0, y1) = if flip("flipH") != flip("flipV") { (r.bottom(), r.y) } else { (r.y, r.bottom()) };
        let segs = vec![PathSeg::Move(r.x, y0), PathSeg::Line(r.right(), y1)];
        out.push(GraphicItem::Path { segs, fill: None, stroke: look.stroke, stroke_width: look.width });
        return;
    }
    let kind = match kind {
        "ellipse" => ShapeKind::Ellipse,
        "roundRect" => ShapeKind::RoundedRectangle,
        _ => ShapeKind::Rectangle,
    };
    if (look.fill.is_some() || look.stroke.is_some()) && r.w > 0.0 && r.h > 0.0 {
        out.push(GraphicItem::Shape { rect: r.arr(), kind, fill: look.fill, stroke: look.stroke, stroke_width: look.width, alpha: 1.0 });
    }
    let Some(body) = sp.child("cdr:txBody") else { return };
    let turn = xfrm.and_then(|x| x.attr("rot")).and_then(int).unwrap_or(0) as f64 / 60_000.0;
    let ink = sp.child("cdr:style").and_then(|s| s.child("a:fontRef")).and_then(|f| color(f, theme));
    text(out, body, r, turn, ink, theme);
}

/// The text of a shape turned `turn` degrees: lines cut to its width, each in the style of its
/// paragraph's first run.
fn text(out: &mut Vec<GraphicItem>, body: &El, r: Rect, turn: f64, ink: Option<Rgb>, theme: &[Rgb]) {
    let props = body.child("a:bodyPr");
    let attr = |n: &str| props.and_then(|p| p.attr(n));
    let turned = match attr("vert") {
        Some("vert270") => 270.0,
        Some("vert" | "eaVert") => 90.0,
        _ => 0.0,
    };
    let angle = (turn + turned).rem_euclid(360.0) as f32;
    // The box as its own text sees it, about the same centre.
    let (w, h) = if (45.0..135.0).contains(&(angle % 180.0)) { (r.h, r.w) } else { (r.w, r.h) };
    let inset = |n: &str, d: f32| attr(n).and_then(|v| measure(v, EMU_PT)).unwrap_or(d).clamp(0.0, 1000.0);
    let (left, top, right, bottom) = (inset("lIns", 7.2), inset("tIns", 3.6), inset("rIns", 7.2), inset("bIns", 3.6));
    let width = if attr("wrap") == Some("none") { f32::INFINITY } else { (w - left - right).max(1.0) };
    let mut base = Style { size: SIZE, ..Style::plain() };
    base.color = ink.or_else(|| theme.first().copied()).unwrap_or(Rgb::BLACK);
    if let Some(d) = body.child("a:lstStyle").and_then(|l| l.child("a:lvl1pPr")).and_then(|p| p.child("a:defRPr")) {
        base = base.run(d, theme);
    }
    let mut lines: Vec<(String, Style, TextAlign)> = Vec::new();
    for p in body.children("a:p") {
        let align = match p.child("a:pPr").and_then(|p| p.attr("algn")) {
            Some("ctr") => TextAlign::Center,
            Some("r") => TextAlign::Right,
            _ => TextAlign::Left,
        };
        let look = |e: Option<&El>| e.map_or_else(|| base.clone(), |r| base.run(r, theme));
        let mut line = String::new();
        let mut style = None;
        for run in p.els() {
            match run.name.as_str() {
                "a:r" | "a:fld" => {
                    let t = run.child("a:t").map(|t| t.text()).unwrap_or_default();
                    if style.is_none() && !t.trim().is_empty() {
                        style = Some(look(run.child("a:rPr")));
                    }
                    line.extend(t.chars().map(|c| if c.is_control() { ' ' } else { c }));
                }
                "a:br" => {
                    let s = style.clone().unwrap_or_else(|| look(run.child("a:rPr")));
                    let t = std::mem::take(&mut line);
                    lines.extend(s.wrap(&t, width, MAX_LINES).into_iter().map(|l| (l, s.clone(), align)));
                }
                _ => {}
            }
        }
        let s = style.unwrap_or_else(|| look(p.child("a:endParaRPr")));
        lines.extend(s.wrap(&line, width, MAX_LINES).into_iter().map(|l| (l, s.clone(), align)));
        if lines.len() >= MAX_LINES {
            break;
        }
    }
    lines.truncate(MAX_LINES);
    let tall: f32 = lines.iter().map(|(_, s, _)| s.line()).sum();
    let mut y = match attr("anchor") {
        Some("ctr") => top + (h - top - bottom - tall) / 2.0,
        Some("b") => h - bottom - tall,
        _ => top,
    };
    let clips = attr("vertOverflow") == Some("clip");
    let (sin, cos) = angle.to_radians().sin_cos();
    for (t, s, align) in lines {
        let line = s.line();
        // Text that goes past a box that clips it isn't seen.
        if !(clips && (y > h - 1.0 || y + line < 0.0)) {
            let room = if width.is_finite() { width } else { s.width(&t) + 4.0 };
            // The line's centre in the box, turned about the box's.
            let (dx, dy) = (left + room / 2.0 - w / 2.0, y + line / 2.0 - h / 2.0);
            let (cx, cy) = (r.x + r.w / 2.0 + dx * cos - dy * sin, r.y + r.h / 2.0 + dx * sin + dy * cos);
            put(out, Rect { x: cx - room / 2.0, y: cy - line / 2.0, w: room, h: line }, &t, &s, align, angle);
        }
        y += line;
    }
}
