use super::model::{Legend, Pos, Symbol};
use super::plot::draw_key;
use super::style::{Ground, Layout, Style};
use super::{CHAR_W, GAP, GraphicItem, LEGEND_SHARE, MAX_LEGEND_ROWS, PAD, PathSeg, Rgb, ShapeKind, TEXT, TextAlign};

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Rect {
    pub(super) x: f32,
    pub(super) y: f32,
    pub(super) w: f32,
    pub(super) h: f32,
}

impl Rect {
    pub(super) fn right(self) -> f32 {
        self.x + self.w
    }
    pub(super) fn bottom(self) -> f32 {
        self.y + self.h
    }
    pub(super) fn arr(self) -> [f32; 4] {
        [self.x, self.y, self.w, self.h]
    }
}

/// Estimated text width, points: text is placed before it's shaped, at [`CHAR_W`] a character.
pub(in super::super) fn text_w(s: &str, size: f32) -> f32 {
    s.chars().count() as f32 * size * CHAR_W
}

/// `s`, cut short with an ellipsis to fit `width` points by the [`text_w`] estimate.
pub(super) fn clip_text(s: &str, width: f32, size: f32) -> String {
    let fit = (width / (size * CHAR_W)).floor().max(0.0) as usize;
    if s.chars().count() <= fit {
        return s.to_string();
    }
    let mut out: String = s.chars().take(fit.saturating_sub(1)).collect();
    out.push('…');
    out
}

/// A plain text in `rect` (the placeholders').
pub(super) fn text(out: &mut Vec<GraphicItem>, rect: Rect, s: &str, size: f32, align: TextAlign, bold: bool) {
    out.push(GraphicItem::Text { rect: rect.arr(), text: s.to_string(), size, color: TEXT, bold, align, font: None, angle: 0.0 });
}

/// Text in `rect`; `angle` degrees clockwise turns it about the rect's centre.
pub(super) fn put(out: &mut Vec<GraphicItem>, rect: Rect, s: &str, style: &Style, align: TextAlign, angle: f32) {
    if s.is_empty() {
        return;
    }
    let Style { size, color, bold, .. } = *style;
    out.push(GraphicItem::Text { rect: rect.arr(), text: s.to_string(), size, color, bold, align, font: style.font.clone(), angle });
}

/// Text centred on `cx` with its top at `y`.
pub(super) fn put_at(out: &mut Vec<GraphicItem>, cx: f32, y: f32, s: &str, style: &Style) {
    let w = style.width(s) + 4.0;
    put(out, Rect { x: cx - w / 2.0, y, w, h: style.line() }, s, style, TextAlign::Center, 0.0);
}

/// The fill and outline behind a text, a legend or the plot.
pub(super) fn ground(out: &mut Vec<GraphicItem>, r: Rect, g: &Ground) {
    if (g.fill.is_some() || g.stroke.is_some()) && r.w > 0.0 && r.h > 0.0 {
        out.push(GraphicItem::Shape { rect: r.arr(), kind: ShapeKind::Rectangle, fill: g.fill, stroke: g.stroke, stroke_width: g.width, alpha: 1.0 });
    }
}

pub(super) fn fill(out: &mut Vec<GraphicItem>, segs: Vec<PathSeg>, color: Rgb) {
    if !segs.is_empty() {
        out.push(GraphicItem::Path { segs, fill: Some(color), stroke: None, stroke_width: 0.0 });
    }
}

pub(super) fn stroke(out: &mut Vec<GraphicItem>, segs: Vec<PathSeg>, color: Rgb, width: f32) {
    if !segs.is_empty() {
        out.push(GraphicItem::Path { segs, fill: None, stroke: Some(color), stroke_width: width });
    }
}

/// A line through `pts` drawn one segment at a time, each in the colour of the point it ends at
/// (`colour(i)` for the segment into point `i`), as Word draws a series that varies colours by
/// point. A missing point breaks the line. `close` adds the segment from the last point back to
/// the first, in the first point's colour (radar). Word draws that one first, so with two points
/// it lies under the segment from the first point to the second.
pub(super) fn point_segments(out: &mut Vec<GraphicItem>, pts: &[Option<(f32, f32)>], close: bool, colour: impl Fn(usize) -> Rgb, width: f32) {
    let n = pts.len();
    let mut segment = |from: usize, to: usize| {
        if let (Some(Some((x0, y0))), Some(Some((x1, y1)))) = (pts.get(from), pts.get(to)) {
            stroke(out, vec![PathSeg::Move(*x0, *y0), PathSeg::Line(*x1, *y1)], colour(to), width);
        }
    };
    if close && n >= 2 {
        segment(n - 1, 0);
    }
    for k in 1..n {
        segment(k - 1, k);
    }
}

pub(super) fn seg(x0: f32, y0: f32, x1: f32, y1: f32) -> Vec<PathSeg> {
    vec![PathSeg::Move(x0, y0), PathSeg::Line(x1, y1)]
}

pub(super) fn rect_segs(x0: f32, y0: f32, x1: f32, y1: f32) -> Vec<PathSeg> {
    vec![PathSeg::Move(x0, y0), PathSeg::Line(x1, y0), PathSeg::Line(x1, y1), PathSeg::Line(x0, y1), PathSeg::Close]
}

/// Polyline pieces: a gap (`None`) starts a new sub-path.
pub(super) fn runs(pts: impl Iterator<Item = Option<(f32, f32)>>) -> Vec<PathSeg> {
    let mut segs = Vec::new();
    let mut open = false;
    for p in pts {
        match p {
            Some((x, y)) => {
                segs.push(if open { PathSeg::Line(x, y) } else { PathSeg::Move(x, y) });
                open = true;
            }
            None => open = false,
        }
    }
    segs
}

pub(super) const SWATCH: f32 = 7.0;
/// Length of the line a line series is keyed by, points.
pub(super) const LINE_KEY: f32 = 20.0;

/// What a legend entry's key is drawn as.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Key {
    Box,
    /// A line this wide (none when zero) with the series' marker: symbol, size and colour.
    Line {
        width: f32,
        mark: Option<(Symbol, f32, Rgb)>,
    },
}

/// One entry of a legend.
#[derive(Clone, Debug)]
pub(super) struct Entry {
    pub(super) text: String,
    pub(super) colour: Rgb,
    pub(super) key: Key,
}

impl Entry {
    fn key_w(&self) -> f32 {
        if self.key == Key::Box { SWATCH } else { LINE_KEY }
    }
}

/// Space between legend entries in a row, points.
const SEP: f32 = 10.0;

/// The legend, on its side of `area` or where the file puts it on a chart of `size`; returns the
/// area left for the plot.
pub(super) fn legend(out: &mut Vec<GraphicItem>, entries: &[Entry], l: &Legend, area: Rect, size: (f32, f32)) -> Rect {
    if entries.is_empty() {
        return area;
    }
    if let Some(layout) = &l.layout {
        let used = placed_legend(out, entries, l, layout, size);
        return if l.overlay { area } else { beside(area, used, l.pos) };
    }
    // Entry texts are cut to a share of the chart, so a long name can't push the legend out.
    let entries: Vec<Entry> = entries.iter().map(|e| Entry { text: l.style.clip(&e.text, area.w * LEGEND_SHARE), ..e.clone() }).collect();
    let rest = match l.pos {
        Pos::Right | Pos::Left => side_legend(out, &entries, l, area),
        Pos::Top | Pos::Bottom => row_legend(out, &entries, l, area),
    };
    if l.overlay { area } else { rest }
}

/// What `used`, on the side `pos`, leaves of `area`: all of it when it isn't on that side.
fn beside(area: Rect, used: Rect, pos: Pos) -> Rect {
    let mut a = area;
    match pos {
        Pos::Right if used.x > area.x + area.w / 2.0 => a.w = (used.x - PAD - a.x).min(a.w),
        Pos::Left if used.right() < area.x + area.w / 2.0 => {
            a.x = (used.right() + PAD).max(a.x);
            a.w = area.right() - a.x;
        }
        Pos::Bottom if used.y > area.y + area.h / 2.0 => a.h = (used.y - PAD - a.y).min(a.h),
        Pos::Top if used.bottom() < area.y + area.h / 2.0 => {
            a.y = (used.bottom() + PAD).max(a.y);
            a.h = area.bottom() - a.y;
        }
        _ => {}
    }
    a
}

/// A legend in the box the file gives it, its entries in the columns that fit there; returns
/// the box.
fn placed_legend(out: &mut Vec<GraphicItem>, entries: &[Entry], l: &Legend, layout: &Layout, (w, h): (f32, f32)) -> Rect {
    let lh = l.style.line();
    let tw = entries.iter().map(|e| l.style.width(&e.text)).fold(0.0, f32::max);
    let (x, y) = (layout.x.clamp(0.0, 1.0) * w, layout.y.clamp(0.0, 1.0) * h);
    let n = entries.len();
    let kw = entries.iter().map(Entry::key_w).fold(0.0, f32::max);
    let entry_w = kw + GAP + tw;
    let r = layout.rect(w, h).unwrap_or_else(|| {
        let cols = if matches!(l.pos, Pos::Left | Pos::Right) { 1 } else { (((w - x) / (entry_w + SEP)).floor() as usize).clamp(1, n) };
        Rect { x, y, w: (entry_w * cols as f32 + SEP * (cols - 1) as f32).min(w - x), h: (lh * n.div_ceil(cols) as f32).min(h - y) }
    });
    ground(out, r, &l.ground);
    // As few columns as the height allows: what doesn't fit one goes beside it.
    let fit = ((r.h / lh + 0.35).floor() as usize).clamp(1, n);
    let cols = n.div_ceil(fit);
    let rows = n.div_ceil(cols);
    let (cw, ch) = (r.w / cols as f32, r.h / rows as f32);
    // In a single row each entry takes what it needs, and the rest is shared between them.
    let need: f32 = entries.iter().map(|e| kw + GAP + l.style.width(&e.text)).sum();
    let spare = (r.w - need) / n as f32;
    let mut along = r.x + spare.max(0.0) / 2.0;
    for (k, e) in entries.iter().enumerate() {
        // Across for a legend above or below, down for one beside the plot.
        let (row, col) = if matches!(l.pos, Pos::Left | Pos::Right) { (k % rows, k / rows) } else { (k / cols, k % cols) };
        let (x, room) = if rows == 1 && n > 1 && spare >= 0.0 {
            let x = along;
            along += kw + GAP + l.style.width(&e.text) + spare;
            (x, f32::INFINITY)
        } else {
            (r.x + 2.0 + col as f32 * cw, (cw - kw - GAP + 4.0).max(1.0))
        };
        let y = r.y + (row as f32 + 0.5) * ch;
        draw_key(out, x, y, e);
        // A long name goes on to the lines its row has room for.
        let lines = l.style.wrap(&e.text, room, ((ch / lh + 0.2).floor() as usize).clamp(1, MAX_LEGEND_ROWS));
        let whole: usize = lines.iter().map(|s| s.split_whitespace().count()).sum();
        let lines = if whole < e.text.split_whitespace().count() { vec![e.text.clone()] } else { lines };
        let top = y - lh * lines.len() as f32 / 2.0;
        for (k, s) in lines.iter().enumerate() {
            let s = l.style.clip(s, room);
            put(out, Rect { x: x + kw + GAP, y: top + k as f32 * lh, w: l.style.width(&s) + 2.0, h: lh }, &s, &l.style, TextAlign::Left, 0.0);
        }
    }
    r
}

/// A legend in a column at the left or right of `area`, keeping only the entries that fit above
/// its bottom; returns the area left for the plot.
fn side_legend(out: &mut Vec<GraphicItem>, entries: &[Entry], l: &Legend, area: Rect) -> Rect {
    let left = l.pos == Pos::Left;
    let lh = l.style.line();
    let entries = entries.get(..((area.h / lh).floor().max(0.0) as usize).min(entries.len())).unwrap_or(&[]);
    if entries.is_empty() {
        return area;
    }
    let tw = entries.iter().map(|e| l.style.width(&e.text)).fold(0.0, f32::max);
    let kw = entries.iter().map(Entry::key_w).fold(0.0, f32::max);
    let block_w = kw + GAP + tw;
    let block_h = lh * entries.len() as f32;
    let x = if left { area.x } else { area.right() - block_w };
    let y0 = area.y + ((area.h - block_h) / 2.0).max(0.0);
    ground(out, Rect { x: x - 3.0, y: y0 - 2.0, w: block_w + 6.0, h: block_h + 4.0 }, &l.ground);
    for (k, e) in entries.iter().enumerate() {
        let y = y0 + lh * k as f32;
        draw_key(out, x, y + lh / 2.0, e);
        put(out, Rect { x: x + kw + GAP, y, w: tw + 2.0, h: lh }, &e.text, &l.style, TextAlign::Left, 0.0);
    }
    let used = block_w + PAD;
    let mut area = area;
    area.w = (area.w - used).max(1.0);
    if left {
        area.x += used;
    }
    area
}

/// A legend in centred rows the width of `area` above or below it (at most
/// [`MAX_LEGEND_ROWS`], and half its height); returns the area left for the plot.
fn row_legend(out: &mut Vec<GraphicItem>, entries: &[Entry], l: &Legend, area: Rect) -> Rect {
    let top = l.pos == Pos::Top;
    let lh = l.style.line();
    let max_rows = MAX_LEGEND_ROWS.min((area.h / 2.0 / lh).floor().max(1.0) as usize);
    let rows = legend_rows(entries, area.w, &l.style, max_rows);
    let y0 = if top { area.y } else { area.bottom() - lh * rows.len() as f32 };
    let total = |row: &[(&Entry, f32)]| row.iter().map(|(e, w)| e.key_w() + GAP + w).sum::<f32>() + SEP * row.len().saturating_sub(1) as f32;
    let widest = rows.iter().map(|r| total(r)).fold(0.0, f32::max);
    let left = |w: f32| area.x + ((area.w - w) / 2.0).max(0.0);
    ground(out, Rect { x: left(widest) - 3.0, y: y0 - 2.0, w: widest + 6.0, h: lh * rows.len() as f32 + 4.0 }, &l.ground);
    for (r, row) in rows.iter().enumerate() {
        let mut x = left(total(row));
        let y = y0 + lh * r as f32;
        for (e, w) in row {
            draw_key(out, x, y + lh / 2.0, e);
            x += e.key_w() + GAP;
            put(out, Rect { x, y, w: w + 2.0, h: lh }, &e.text, &l.style, TextAlign::Left, 0.0);
            x += w + SEP;
        }
    }
    let used = lh * rows.len() as f32 + PAD;
    let mut area = area;
    area.h = (area.h - used).max(1.0);
    if top {
        area.y += used;
    }
    area
}

/// Legend entries with their text widths, packed into at most `max_rows` rows of `width`
/// points; the entries past the last row are left out.
fn legend_rows<'a>(entries: &'a [Entry], width: f32, style: &Style, max_rows: usize) -> Vec<Vec<(&'a Entry, f32)>> {
    let mut rows: Vec<Vec<(&'a Entry, f32)>> = Vec::new();
    let mut row_w = 0.0;
    for e in entries {
        let w = style.width(&e.text);
        let entry_w = e.key_w() + GAP + w;
        let fits = !rows.is_empty() && row_w + SEP + entry_w <= width;
        if fits {
            row_w += SEP + entry_w;
        } else if rows.len() < max_rows {
            rows.push(Vec::new());
            row_w = entry_w;
        } else {
            break;
        }
        if let Some(row) = rows.last_mut() {
            row.push((e, w));
        }
    }
    rows
}
