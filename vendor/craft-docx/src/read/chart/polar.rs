use super::canvas::{Rect, fill, ground, point_segments, put, stroke};
use super::format::format_value;
use super::model::{DataLabel, Kind, LabelPos};
use super::plot::{Axes, has_values};
use super::style::Labels;
use super::{Chart, FRAC_PI_2, GAP, GraphicItem, LINE_W, PathSeg, ShapeKind, TAU, TextAlign};

/// A pie or doughnut in `area`, or in the square the file gives it. Labels outside the slices get
/// room around them.
pub(super) fn pie(out: &mut Vec<GraphicItem>, c: &Chart, area: Rect) {
    let Some(s) = c.series.first() else { return };
    let vals: Vec<f64> = s.values.iter().map(|v| v.unwrap_or(0.0).max(0.0)).collect();
    let total: f64 = vals.iter().sum();
    if !(total > 0.0 && total.is_finite()) {
        return;
    }
    let given = c.plot_layout.as_ref().and_then(|l| l.rect(c.size.0, c.size.1));
    let area = given.unwrap_or(area);
    let ring = c.kind == Kind::Doughnut;
    // The labels first: how wide a slice is says which of them fit in it.
    struct Slice {
        i: usize,
        a: f64,
        b: f64,
        pull: f64,
        label: Option<(DataLabel, f32, f32)>,
    }
    let mut a = c.first_angle.to_radians();
    let mut slices = Vec::new();
    let full = f64::from(area.w.min(area.h) / 2.0 - if given.is_some() { 0.0 } else { 2.0 });
    for (i, v) in vals.iter().enumerate().filter(|(_, v)| **v > 0.0) {
        let share = v / total;
        let b = a + share * TAU;
        let label = label_of(c, 0, i, Some(share)).map(|(lines, l)| {
            let (w, h) = (l.style.widest(&lines) + 4.0, l.style.line() * lines.len() as f32);
            let pos = match l.pos {
                _ if ring => LabelPos::Center,
                Some(LabelPos::Center) => LabelPos::Center,
                Some(LabelPos::InEnd) => LabelPos::InEnd,
                Some(LabelPos::OutEnd) => LabelPos::OutEnd,
                // Inside when the slice is wide enough there.
                _ => {
                    let chord = 2.0 * full * 0.7 * (share * TAU / 2.0).min(FRAC_PI_2).sin();
                    if chord >= f64::from(h.max(w * 0.8)) { LabelPos::InEnd } else { LabelPos::OutEnd }
                }
            };
            (DataLabel { x: 0.0, y: 0.0, lines, pos, off: 0.0, style: l.style.clone(), ground: l.ground, moved: l.moved }, w, h)
        });
        let pull = f64::from(c.point(0, i).and_then(|p| p.explosion).unwrap_or(s.explosion));
        slices.push(Slice { i, a, b, pull, label });
        a = b;
    }
    let mut r = full;
    if given.is_none() {
        // Each label outside must fit between the edge of the pie and that of the area.
        for s in &slices {
            if let Some((l, w, h)) = &s.label
                && l.pos == LabelPos::OutEnd
            {
                let mid = (s.a + s.b) / 2.0;
                let (sin, cos) = (mid.sin().abs().max(0.05), mid.cos().abs().max(0.05));
                let by_w = (f64::from(area.w) / 2.0 - f64::from(*w) * if sin > 0.3 { 1.0 } else { 0.5 }) / sin;
                let by_h = (f64::from(area.h) / 2.0 - f64::from(*h) * if cos > 0.3 { 1.0 } else { 0.5 }) / cos;
                r = r.min(by_w.min(by_h) - 3.0);
            }
        }
        r = r.max(full * 0.4);
    }
    // Slices pulled out keep inside too.
    r /= 1.0 + slices.iter().map(|s| s.pull).fold(0.0, f64::max);
    if r.is_nan() || r < 1.0 {
        return;
    }
    let (mx, my) = ((area.x + area.w / 2.0) as f64, (area.y + area.h / 2.0) as f64);
    let inner = if ring { r * c.hole as f64 } else { 0.0 };
    let mut labels = Vec::new();
    for Slice { i, a, b, pull, label } in slices {
        let mid = (a + b) / 2.0;
        let (cx, cy) = polar(mx, my, r * pull, mid);
        let mut segs = Vec::new();
        if inner > 0.0 {
            segs.push(pt(polar(cx, cy, r, a)));
            arc(&mut segs, (cx, cy, r), a, b);
            segs.push(line_to(polar(cx, cy, inner, b)));
            arc(&mut segs, (cx, cy, inner), b, a);
        } else {
            segs.push(pt((cx, cy)));
            segs.push(line_to(polar(cx, cy, r, a)));
            arc(&mut segs, (cx, cy, r), a, b);
        }
        segs.push(PathSeg::Close);
        fill(out, segs.clone(), c.point_colour(0, i));
        if let Some(colour) = s.outlines.get(i).copied().flatten() {
            stroke(out, segs, colour, s.line_w.unwrap_or(0.75));
        }
        if let Some((mut l, w, h)) = label {
            // How far the label's own box reaches from its centre along the radius.
            let (sin, cos) = (mid.sin().abs(), mid.cos().abs());
            let reach = f64::from(w) / 2.0 * sin + f64::from(h) / 2.0 * cos;
            let at = match l.pos {
                LabelPos::OutEnd => r + reach + 2.0,
                LabelPos::InEnd => (r - reach - 2.0).max(r * 0.4),
                _ if inner > 0.0 => (r + inner) / 2.0,
                _ => r * 0.55,
            };
            let (x, y) = polar(cx, cy, at, mid);
            (l.x, l.y, l.pos) = (x as f32, y as f32, LabelPos::Center);
            labels.push(l);
        }
    }
    draw_data_labels(out, &labels, c.size);
}

/// A radar chart in `area`: category spokes from the centre, concentric grid polygons at the value
/// ticks, one polygon per series (filled, or outlined with markers) and the category labels at the
/// spoke ends. The lowest tick is the centre.
pub(super) fn radar(out: &mut Vec<GraphicItem>, c: &Chart, area: Rect) {
    const MARKER: f32 = 5.0;
    if c.n == 0 {
        return;
    }
    let (st, lh) = (&c.cat_look.style, c.cat_look.style.line());
    let area = c.plot_layout.as_ref().and_then(|l| l.rect(c.size.0, c.size.1)).unwrap_or(area);
    let labelled = c.cats.iter().any(|s| !s.is_empty());
    let side = if labelled { st.widest(&c.cats).min(area.w * 0.25) + GAP + 2.0 } else { 0.0 };
    let vert = if labelled { lh + GAP } else { 0.0 };
    let r = ((area.w / 2.0 - side).min(area.h / 2.0 - vert) - 2.0) as f64;
    if r.is_nan() || r < 8.0 {
        return;
    }
    let (cx, cy) = ((area.x + area.w / 2.0) as f64, (area.y + area.h / 2.0) as f64);
    let vs = Axes::of(c).vs;
    let span = vs.hi - vs.lo;
    let angle = |i: usize| i as f64 / c.n as f64 * TAU;
    let at = |v: f64, i: usize| {
        let t = if span > 0.0 { ((v - vs.lo) / span).clamp(0.0, 1.0) } else { 0.0 };
        polar(cx, cy, r * t, angle(i))
    };
    let ticks = vs.ticks();
    if c.val.grid {
        for t in ticks.iter().skip(1) {
            let mut segs: Vec<PathSeg> = (0..c.n).map(|i| if i == 0 { pt(at(*t, i)) } else { line_to(at(*t, i)) }).collect();
            segs.push(PathSeg::Close);
            stroke(out, segs, c.val_look.grid.0, c.val_look.grid.1);
        }
    }
    for i in 0..c.n {
        let end = polar(cx, cy, r, angle(i));
        stroke(out, vec![pt((cx, cy)), line_to(end)], c.val_look.grid.0, c.val_look.grid.1);
    }
    let mut labels = Vec::new();
    for (j, s) in c.series.iter().enumerate().filter(|(_, s)| has_values(s)) {
        let col = c.series_colour(j);
        // A missing value counts as the centre, as Word draws it.
        let ring: Vec<(f64, f64)> = (0..c.n).map(|i| at(s.values.get(i).copied().flatten().unwrap_or(vs.lo), i)).collect();
        let mut segs: Vec<PathSeg> = ring.iter().enumerate().map(|(i, p)| if i == 0 { pt(*p) } else { line_to(*p) }).collect();
        segs.push(PathSeg::Close);
        if c.radar_fill {
            fill(out, segs.clone(), col);
        }
        let w = s.line_w.unwrap_or(LINE_W);
        if c.segmented(j) {
            let pts: Vec<Option<(f32, f32)>> = ring.iter().map(|p| Some((p.0 as f32, p.1 as f32))).collect();
            point_segments(out, &pts, true, |i| c.line_colour(j, i), w);
        } else {
            stroke(out, segs, col, w);
        }
        for (i, p) in ring.iter().enumerate() {
            if c.draws_markers(j) && s.values.get(i).copied().flatten().is_some() {
                let rect = [p.0 as f32 - MARKER / 2.0, p.1 as f32 - MARKER / 2.0, MARKER, MARKER];
                out.push(GraphicItem::Shape {
                    rect,
                    kind: ShapeKind::Ellipse,
                    fill: Some(c.point(j, i).and_then(|p| p.marker).or(s.marker_color).unwrap_or_else(|| c.auto_point_colour(j, i))),
                    stroke: None,
                    stroke_width: 0.0,
                    alpha: 1.0,
                });
            }
            if let Some((lines, l)) = label_of(c, j, i, None) {
                let (style, ground, moved) = (l.style.clone(), l.ground, l.moved);
                labels.push(DataLabel { x: p.0 as f32, y: p.1 as f32, lines, pos: LabelPos::Above, off: 0.0, style, ground, moved });
            }
        }
    }
    draw_data_labels(out, &labels, c.size);
    if !c.val.deleted {
        for t in &ticks {
            let y = at(*t, 0).1 as f32;
            let s = format_value(*t, &c.val_fmt, vs.step);
            let st = &c.val_look.style;
            let (w, lh) = (st.width(&s) + 4.0, st.line());
            put(out, Rect { x: cx as f32 - GAP / 2.0 - w, y: y - lh / 2.0, w, h: lh }, &s, st, TextAlign::Right, 0.0);
        }
    }
    if labelled {
        for (i, s) in c.cats.iter().enumerate().filter(|(_, s)| !s.is_empty()) {
            let a = angle(i);
            let (x, y) = polar(cx, cy, r + GAP as f64, a);
            let (x, y) = (x as f32, y as f32);
            let w = side - GAP;
            let txt = st.clip(s, w);
            let (sx, sy) = (a.sin(), a.cos());
            let (rect, align) = if sx > 0.2 {
                (Rect { x, y: y - lh / 2.0, w, h: lh }, TextAlign::Left)
            } else if sx < -0.2 {
                (Rect { x: x - w, y: y - lh / 2.0, w, h: lh }, TextAlign::Right)
            } else {
                let cw = (st.width(&txt) + 4.0).max(1.0);
                (Rect { x: x - cw / 2.0, y: if sy > 0.0 { y - lh } else { y }, w: cw, h: lh }, TextAlign::Center)
            };
            put(out, rect, &txt, st, align, 0.0);
        }
    }
}

/// The lines of the data label of point `i` of series `j`, when it shows one, and what the file
/// says about it: the series' name, the category's, the value as the file has it, in the labels'
/// own number format or else the series' one, and the slice's `share` of a pie.
pub(super) fn label_of(c: &Chart, j: usize, i: usize, share: Option<f64>) -> Option<(Vec<String>, &Labels)> {
    let s = c.series.get(j)?;
    let l = s.labels.of(i);
    if !l.shows() {
        return None;
    }
    let v = s.raw.get(i).copied().flatten()?;
    if let Some(t) = &l.text {
        return Some((t.lines().map(str::to_string).collect(), l));
    }
    let own = l.fmt.as_ref().and_then(|f| f.as_deref());
    let mut parts: Vec<String> = Vec::new();
    if l.series && !s.name.is_empty() {
        parts.push(s.name.clone());
    }
    if l.category
        && let Some(cat) = c.cats.get(i).filter(|t| !t.is_empty())
    {
        parts.push(cat.clone());
    }
    let percent = share.filter(|_| l.percent);
    if l.value {
        // (A percent format is the share's when both show.)
        let fmt = own.filter(|f| percent.is_none() || !f.contains('%')).or(s.fmt.as_deref());
        parts.push(value_text(v, fmt));
    }
    if let Some(p) = percent {
        parts.push(format_value(p, own.filter(|f| f.contains('%')).unwrap_or("0%"), 0.01));
    }
    if parts.is_empty() {
        return None;
    }
    // By itself Office puts a name and its share on two lines, anything else after commas.
    let two = l.category && percent.is_some() && !l.value && !l.series;
    let sep = l.separator.as_deref().unwrap_or(if two { "\n" } else { ", " });
    Some((parts.join(sep).lines().map(str::to_string).collect(), l))
}

/// A value in its number format.
pub(super) fn value_text(v: f64, fmt: Option<&str>) -> String {
    fmt.filter(|f| !f.eq_ignore_ascii_case("General")).map_or_else(|| general_value(v), |f| format_value(v, f, 1.0))
}

/// A value in the `General` format: whole numbers without decimals, others with up to six.
fn general_value(v: f64) -> String {
    if v.fract() == 0.0 && v.abs() < 1e15 {
        return format!("{v:.0}");
    }
    let s = format!("{v:.6}");
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s == "-0" { "0".to_string() } else { s.to_string() }
}

/// Data labels over the drawn chart, of `size` points.
pub(super) fn draw_data_labels(out: &mut Vec<GraphicItem>, labels: &[DataLabel], size: (f32, f32)) {
    for l in labels {
        let lh = l.style.line();
        let (w, h) = (l.style.widest(&l.lines) + 4.0, lh * l.lines.len() as f32);
        let o = l.off;
        // A turned label is centred on the middle of the room it takes.
        if let Some(angle) = l.style.rot.filter(|r| r.is_finite() && r.abs() > 1.0) {
            let (sin, cos) = angle.to_radians().sin_cos();
            let (tw, th) = (w * cos.abs() + h * sin.abs(), w * sin.abs() + h * cos.abs());
            let (cx, cy) = match l.pos {
                LabelPos::Right => (l.x + o + tw / 2.0, l.y),
                LabelPos::Left => (l.x - o - tw / 2.0, l.y),
                LabelPos::Below => (l.x, l.y + o + th / 2.0),
                LabelPos::Above => (l.x, l.y - o - th / 2.0),
                _ => (l.x, l.y),
            };
            let (cx, cy) = (cx + l.moved.0 * size.0, cy + l.moved.1 * size.1);
            let turned = |x: f32, y: f32| (cx + x * cos - y * sin, cy + x * sin + y * cos);
            let corners = [turned(-w / 2.0, -h / 2.0), turned(w / 2.0, -h / 2.0), turned(w / 2.0, h / 2.0), turned(-w / 2.0, h / 2.0)];
            let mut segs: Vec<PathSeg> =
                corners.iter().enumerate().map(|(k, &(x, y))| if k == 0 { PathSeg::Move(x, y) } else { PathSeg::Line(x, y) }).collect();
            segs.push(PathSeg::Close);
            if l.ground.fill.is_some() || l.ground.stroke.is_some() {
                out.push(GraphicItem::Path { segs, fill: l.ground.fill, stroke: l.ground.stroke, stroke_width: l.ground.width });
            }
            for (k, t) in l.lines.iter().enumerate() {
                // Down from the middle, turned with the text.
                let d = (k as f32 + 0.5) * lh - h / 2.0;
                put(out, Rect { x: cx - d * sin - w / 2.0, y: cy + d * cos - lh / 2.0, w, h: lh }, t, &l.style, TextAlign::Center, angle);
            }
            continue;
        }
        let (x, y, align) = match l.pos {
            LabelPos::Right => (l.x + o, l.y - h / 2.0, TextAlign::Left),
            LabelPos::Left => (l.x - o - w, l.y - h / 2.0, TextAlign::Right),
            LabelPos::Below => (l.x - w / 2.0, l.y + o, TextAlign::Center),
            LabelPos::Above => (l.x - w / 2.0, l.y - o - h, TextAlign::Center),
            _ => (l.x - w / 2.0, l.y - h / 2.0, TextAlign::Center),
        };
        let (x, y) = (x + l.moved.0 * size.0, y + l.moved.1 * size.1);
        ground(out, Rect { x, y, w, h }, &l.ground);
        let align = if l.lines.len() > 1 { TextAlign::Center } else { align };
        for (k, t) in l.lines.iter().enumerate() {
            put(out, Rect { x, y: y + k as f32 * lh, w, h: lh }, t, &l.style, align, 0.0);
        }
    }
}

/// A point at clockwise angle `t` (radians from 12 o'clock) on a circle of radius `r`.
fn polar(cx: f64, cy: f64, r: f64, t: f64) -> (f64, f64) {
    (cx + r * t.sin(), cy - r * t.cos())
}

fn pt(p: (f64, f64)) -> PathSeg {
    PathSeg::Move(p.0 as f32, p.1 as f32)
}

fn line_to(p: (f64, f64)) -> PathSeg {
    PathSeg::Line(p.0 as f32, p.1 as f32)
}

/// Cubic segments along a circle from angle `a` to `b` (the current point is at `a`). Each piece
/// spans at most a quarter turn.
fn arc(segs: &mut Vec<PathSeg>, (cx, cy, r): (f64, f64, f64), a: f64, b: f64) {
    let n = (((b - a).abs() / FRAC_PI_2).ceil() as usize).clamp(1, 16);
    let d = (b - a) / n as f64;
    let k = 4.0 / 3.0 * (d / 4.0).tan();
    for j in 0..n {
        let t0 = a + d * j as f64;
        let t1 = t0 + d;
        let p0 = polar(cx, cy, r, t0);
        let p1 = polar(cx, cy, r, t1);
        let c1 = (p0.0 + k * r * t0.cos(), p0.1 + k * r * t0.sin());
        let c2 = (p1.0 - k * r * t1.cos(), p1.1 - k * r * t1.sin());
        segs.push(PathSeg::Cubic(c1.0 as f32, c1.1 as f32, c2.0 as f32, c2.1 as f32, p1.0 as f32, p1.1 as f32));
    }
}
