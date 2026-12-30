use super::canvas::{Entry, Key, LINE_KEY, Rect, SWATCH, fill, ground, point_segments, put, put_at, rect_segs, runs, seg, stroke};
use super::format::format_value;
use super::model::{Cross, DataLabel, DataTable, Grouping, Kind, LabelPos, LabelSide, Series, Symbol};
use super::parse::category_text;
use super::polar::{draw_data_labels, label_of, value_text};
use super::style::{Style, Title};
use super::{Chart, El, GAP, GraphicItem, LINE_W, MAX_LABEL, MAX_TICKS, PAD, PathSeg, Rgb, ShapeKind, TextAlign, fill_colour, measure};

/// How far a tick mark reaches from its axis, points.
const TICK: f32 = 3.5;
/// Most lines of a category label.
const MAX_CAT_LINES: usize = 4;
/// Widest share of the chart category labels take beside or under the plot.
const CAT_SHARE: f32 = 0.4;
/// Steps an automatic scale aims for.
const STEPS: f64 = 7.5;

/// Line width of the stroked marker symbols (x, plus, star), points.
const MARKER_STROKE: f32 = 1.5;

/// A name or number as a chart shows it, on one line: a break or tab inside it is a space.
pub(super) fn label(s: &str) -> String {
    s.chars().take(MAX_LABEL).map(|c| if c.is_control() { ' ' } else { c }).collect()
}

/// Chart area: the chart space's fill and border (white and borderless by default).
pub(super) fn backdrop(out: &mut Vec<GraphicItem>, space: &El, theme: &[Rgb], w: f32, h: f32) {
    let sp = space.child("c:spPr");
    let fill = match sp {
        Some(p) if p.child("a:noFill").is_some() => None,
        Some(p) => fill_colour(p, theme).or(Some(Rgb::WHITE)),
        None => Some(Rgb::WHITE),
    };
    let ln = sp.and_then(|p| p.child("a:ln"));
    let stroke = ln.and_then(|l| fill_colour(l, theme));
    let stroke_width = ln.and_then(|l| l.attr("w")).and_then(|v| measure(v, 12_700.0)).unwrap_or(0.75).clamp(0.0, 20.0);
    if fill.is_some() || stroke.is_some() {
        out.push(GraphicItem::Shape { rect: [0.0, 0.0, w, h], kind: ShapeKind::Rectangle, fill, stroke, stroke_width, alpha: 1.0 });
    }
}

/// An axis scale: `lo` to `hi` in steps of `step`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Scale {
    pub(super) lo: f64,
    pub(super) hi: f64,
    pub(super) step: f64,
}

impl Scale {
    pub(super) fn ticks(&self) -> Vec<f64> {
        let n = (((self.hi - self.lo) / self.step + 1e-9).floor().max(0.0) as usize).min(MAX_TICKS);
        (0..=n).map(|k| self.lo + k as f64 * self.step).filter(|t| *t <= self.hi + 1e-9).collect()
    }
}

/// A scale for data `dlo..dhi` (zero included when `zero`), as Excel and Word pick it: an end
/// away from zero sits 5% of the data span beyond the data (an end at zero stays there), rounded
/// out to a step of 1, 2, 2.5, 5 or 10 times a power of ten (about seven steps). `min`/`max`
/// from the file replace the ends.
pub(super) fn nice_scale(dlo: f64, dhi: f64, zero: bool, min: Option<f64>, max: Option<f64>) -> Scale {
    stepped_scale(dlo, dhi, zero, min, max, STEPS)
}

/// [`nice_scale`] with about `steps` steps.
fn stepped_scale(dlo: f64, dhi: f64, zero: bool, min: Option<f64>, max: Option<f64>, steps: f64) -> Scale {
    let (dlo, dhi) = if dhi > dlo { (dlo, dhi) } else { (dlo, dlo + 1.0) };
    let span = dhi - dlo;
    // With zero, the ends reach it: all-negative data still starts its bars at zero.
    let (ends_lo, ends_hi) = if zero { (dlo.min(0.0), dhi.max(0.0)) } else { (dlo, dhi) };
    let auto_lo = if ends_lo < 0.0 { ends_lo - 0.05 * span } else { ends_lo };
    let auto_hi = if ends_hi > 0.0 { ends_hi + 0.05 * span } else { ends_hi };
    let (mut lo, mut hi) = (min.unwrap_or(auto_lo), max.unwrap_or(auto_hi));
    // A fixed end past all the data keeps its place: the automatic end moves to the data's width
    // beyond it, so the axis shows the fixed range and the points outside it aren't drawn.
    if hi <= lo {
        let width = auto_hi - auto_lo;
        match (min, max) {
            (Some(_), None) => hi = lo + width,
            (None, Some(_)) => lo = hi - width,
            _ => {}
        }
    }
    if !(hi > lo && hi.is_finite() && lo.is_finite()) {
        return Scale { lo: 0.0, hi: 1.0, step: 0.2 };
    }
    let raw = (hi - lo) / steps;
    let mag = 10f64.powf(raw.log10().floor());
    let step = [1.0, 2.0, 2.5, 5.0, 10.0].iter().map(|m| m * mag).find(|s| *s >= raw).unwrap_or(10.0 * mag);
    let lo_r = if min.is_some() { lo } else { ((lo / step) + 1e-9).floor() * step };
    let hi_r = if max.is_some() { hi } else { ((hi / step) - 1e-9).ceil() * step };
    if !(step.is_finite() && step > 0.0 && lo_r.is_finite() && hi_r.is_finite() && hi_r > lo_r) {
        return Scale { lo: 0.0, hi: 1.0, step: 0.2 };
    }
    Scale { lo: lo_r, hi: hi_r, step }
}

/// The plot rectangle and the scales that map values and categories onto it.
struct Frame {
    plot: Rect,
    horiz: bool,
    n: usize,
    vs: Scale,
    xs: Option<Scale>,
    mid: bool,
    /// The category axis (the x axis of a scatter chart) and the value axis run backwards.
    rev_cat: bool,
    rev_val: bool,
    /// The value the category axis crosses at, where bars start.
    cross: f64,
}

impl Frame {
    /// Width of one category band.
    fn band(&self) -> f32 {
        let len = if self.horiz { self.plot.h } else { self.plot.w };
        len / self.n.max(1) as f32
    }

    /// The point a share `t` of the way along the category axis: x, or y for bars (from the
    /// bottom up).
    fn along(&self, t: f32) -> f32 {
        let t = if self.rev_cat != self.horiz { 1.0 - t } else { t };
        if self.horiz { self.plot.y + t * self.plot.h } else { self.plot.x + t * self.plot.w }
    }

    /// Start of category `i`'s band: its left edge, or for bars its top edge (category 0 at the
    /// bottom).
    fn band_start(&self, i: usize) -> f32 {
        let n = self.n.max(1) as f32;
        self.along(i as f32 / n).min(self.along((i as f32 + 1.0) / n))
    }

    /// A value's position along the value direction: y for columns, x for bars.
    fn val(&self, v: f64) -> f32 {
        let t = ((v - self.vs.lo) / (self.vs.hi - self.vs.lo)).clamp(0.0, 1.0) as f32;
        let t = if self.rev_val { 1.0 - t } else { t };
        if self.horiz { self.plot.x + t * self.plot.w } else { self.plot.bottom() - t * self.plot.h }
    }

    /// x of category `i` for line and area points.
    fn cat_x(&self, i: usize) -> f32 {
        if !self.mid {
            return self.band_start(i) + 0.5 * self.band();
        }
        if self.n <= 1 { self.plot.x + self.plot.w / 2.0 } else { self.along(i as f32 / (self.n - 1) as f32) }
    }

    /// x of a scatter point.
    fn scat_x(&self, x: f64) -> f32 {
        match self.xs {
            Some(s) => self.along(((x - s.lo) / (s.hi - s.lo)).clamp(0.0, 1.0) as f32),
            None => self.plot.x,
        }
    }

    /// Where the value axis stands: x, or y for bars.
    fn val_axis(&self, cross: Cross) -> f32 {
        if let Some(s) = self.xs {
            return self.scat_x(crossing(cross, s));
        }
        let bands = if self.mid { self.n.saturating_sub(1) } else { self.n }.max(1) as f64;
        self.along(match cross {
            Cross::Auto | Cross::Min => 0.0,
            Cross::Max => 1.0,
            Cross::At(k) => ((k - 1.0) / bands).clamp(0.0, 1.0) as f32,
        })
    }
}

/// The value on `s` an axis crosses it at: zero, or the end nearest to it, unless the file says.
fn crossing(cross: Cross, s: Scale) -> f64 {
    match cross {
        Cross::Auto => 0f64.max(s.lo).min(s.hi),
        Cross::Min => s.lo,
        Cross::Max => s.hi,
        Cross::At(v) => v.max(s.lo).min(s.hi),
    }
}

/// The value scale and, for scatter charts, the x scale, with their ticks and tick texts.
pub(super) struct Axes {
    pub(super) vs: Scale,
    vticks: Vec<(f64, String)>,
    xs: Option<Scale>,
    xticks: Vec<(f64, String)>,
}

impl Axes {
    /// The value scale of `c` and, for scatter and bubble charts, its x scale, with their ticks and
    /// tick texts.
    pub(super) fn of(c: &Chart) -> Axes {
        Axes::fitting(c, &[], 0.0, 0.0)
    }

    /// [`Axes::of`], with automatic axis ends widened so that `bubbles` fit whole in a plot
    /// `w` x `h` points ([`fit_scale`] says when they may not), as Word widens them (measured: x 1..3 with sizes 1, 4 and 16 at
    /// 432 x 252 gets 0..3.5, and data 1..10 with the largest bubble at the top gets y -2..12).
    fn fitting(c: &Chart, bubbles: &[Bubble], w: f32, h: f32) -> Axes {
        let (dlo, dhi) = extent(c);
        let (vmin, vmax) = if c.grouping == Grouping::Percent { (Some(0.0), Some(1.0)) } else { (c.val.min, c.val.max) };
        // Lines, scatters and bubbles don't need zero for a narrow range: 1000..1050 stays on its
        // own scale, on both axes of a bubble chart too (Word). Otherwise Word's bubble charts
        // take zero on both axes, and for a single value too (x = 3 gets 0..3.5).
        let bubble = c.kind == Kind::Bubble;
        let zero_for = |lo: f64, hi: f64| (bubble && lo == hi) || !narrow(lo, hi);
        let zero = !(c.kind == Kind::Line || c.kind.xy()) || zero_for(dlo, dhi);
        let radius = |b: &Bubble| f64::from(b.d) / 2.0;
        let ys: Vec<(f64, f64)> = bubbles.iter().map(|b| (b.y, radius(b))).collect();
        let vs = with_unit(fit_scale((dlo, dhi), zero, (vmin, vmax), &ys, f64::from(h)), c.val_look.unit, (vmin, vmax));
        let vticks = value_ticks(c, &vs);
        let xs = c.kind.xy().then(|| {
            let (xl, xh) = x_extent(c);
            let xs: Vec<(f64, f64)> = bubbles.iter().map(|b| (b.x, radius(b))).collect();
            let ends = (c.cat.min, c.cat.max);
            with_unit(fit_scale((xl, xh), bubble && zero_for(xl, xh), ends, &xs, f64::from(w)), c.cat_look.unit, ends)
        });
        // Scatter x values show in the axis's own format, else their cache's (dates included).
        let xfmt = c.cat.fmt.clone().or_else(|| c.series.iter().find_map(|s| s.x_fmt.clone())).unwrap_or_else(|| "General".to_string());
        let xticks = xs.map(|s| s.ticks().into_iter().map(|t| (t, category_text(t, &xfmt, s.step, c.date1904))).collect()).unwrap_or_default();
        Axes { vs, vticks, xs, xticks }
    }
}

/// The ticks of a value scale with their texts.
fn value_ticks(c: &Chart, vs: &Scale) -> Vec<(f64, String)> {
    vs.ticks().into_iter().map(|t| (t, format_value(t, &c.val_fmt, vs.step))).collect()
}

/// `s` in steps of the file's own `unit`, its automatic ends rounded out to it. A unit that would
/// make more ticks than are drawn is left out.
fn with_unit(s: Scale, unit: Option<f64>, (min, max): (Option<f64>, Option<f64>)) -> Scale {
    let Some(step) = unit else { return s };
    let lo = if min.is_some() { s.lo } else { (s.lo / step + 1e-9).floor() * step };
    let hi = if max.is_some() { s.hi } else { (s.hi / step - 1e-9).ceil() * step };
    if hi > lo && (hi - lo) / step <= MAX_TICKS as f64 { Scale { lo, hi, step } } else { s }
}

/// [`nice_scale`] for data `dlo..dhi`, widened so that discs (centre in axis units, radius in
/// points) fit whole on an axis `len` points long: first the least room that fits them at the
/// data's own span, then, while one still sticks out of the rounded scale, room at that scale's
/// span, for a bounded number of rounds each. Discs nearly as large as the axis may still stick
/// out after them, and the drawing cuts them (what Word does there isn't recorded). An end the
/// file fixes (`min`, `max`) stays put; the drawing cuts what crosses it.
fn fit_scale((dlo, dhi): (f64, f64), zero: bool, (min, max): (Option<f64>, Option<f64>), discs: &[(f64, f64)], len: f64) -> Scale {
    const ROUNDS: usize = 8;
    let plain = nice_scale(dlo, dhi, zero, min, max);
    if discs.is_empty() || !(len.is_finite() && len > 0.0) {
        return plain;
    }
    // The ends every disc needs when the axis spans `span` units.
    let room = |span: f64| {
        let k = span / len;
        discs.iter().fold((dlo, dhi), |(lo, hi), (v, r)| (lo.min(v - r * k), hi.max(v + r * k)))
    };
    let finite = |(l, h): (f64, f64)| l.is_finite() && h.is_finite();
    let (mut lo, mut hi) = (dlo, dhi);
    for _ in 0..ROUNDS {
        let next = room(hi - lo);
        if !finite(next) {
            return plain;
        }
        (lo, hi) = next;
    }
    let mut s = nice_scale(lo, hi, zero, min, max);
    for _ in 0..ROUNDS {
        let (l, h) = room(s.hi - s.lo);
        if !finite((l, h)) || ((min.is_some() || l >= s.lo) && (max.is_some() || h <= s.hi)) {
            break;
        }
        (lo, hi) = (lo.min(l), hi.max(h));
        s = nice_scale(lo, hi, zero, min, max);
    }
    s
}

/// Which edge of the plot the labels of an axis are at.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Edge {
    /// The bottom or the left.
    Near,
    /// The top or the right.
    Far,
    /// Beside the axis, which stands this share of the plot from the near edge.
    At(f32),
}

impl Edge {
    /// The edge for labels on `side` of a plot whose axis stands `t` of the way from the near
    /// edge; `flipped` when the axis it crosses runs backwards.
    fn of(side: LabelSide, t: f32, flipped: bool) -> Edge {
        match side {
            LabelSide::Low if flipped => Edge::Far,
            LabelSide::High if !flipped => Edge::Far,
            LabelSide::Low | LabelSide::High => Edge::Near,
            LabelSide::Axis if t >= 0.999 => Edge::Far,
            LabelSide::Axis if t <= 0.001 => Edge::Near,
            LabelSide::Axis => Edge::At(t),
        }
    }

    /// The room (near, far) that labels of `size` need outside a plot about `len` long.
    fn room(self, size: f32, len: f32) -> (f32, f32) {
        match self {
            Edge::Near => (size, 0.0),
            Edge::Far => (0.0, size),
            Edge::At(t) => ((size - t * len).max(0.0), 0.0),
        }
    }
}

/// The category labels as they'll be drawn.
#[derive(Default)]
struct CatText {
    lines: Vec<Vec<String>>,
    /// Degrees clockwise.
    angle: f32,
    /// Every `skip`-th label is shown.
    skip: usize,
    /// How far they reach from the axis, points.
    size: f32,
}

/// The labels of `c`'s categories in bands `band` points long, reaching `room` points from the
/// axis at most. Under columns they wrap to their band; when a word doesn't fit it they are
/// turned, as the file says or half and then a quarter turn, and shown one in so many when even
/// so they'd touch.
fn cat_text(c: &Chart, band: f32, room: f32) -> CatText {
    let look = &c.cat_look;
    let st = &look.style;
    let lh = st.line();
    let every = |need: f32| look.skip.unwrap_or(((need / band.max(0.01)).ceil().max(1.0)) as usize);
    if c.horizontal {
        let most = ((band / lh).floor() as usize).clamp(1, MAX_CAT_LINES);
        let lines: Vec<Vec<String>> =
            c.cats.iter().map(|s| st.wrap(s, room, MAX_CAT_LINES).into_iter().take(most).map(|l| st.clip(&l, room)).collect()).collect();
        let size = lines.iter().map(|l| st.widest(l)).fold(0.0, f32::max);
        return CatText { lines, angle: 0.0, skip: every(lh * 0.8), size };
    }
    let width = band * look.skip.unwrap_or(1) as f32;
    let asked = st.rot.filter(|r| r.abs() <= 90.0);
    if asked.is_none_or(|r| r.abs() < 1.0) {
        let lines: Vec<Vec<String>> = c.cats.iter().map(|s| st.wrap(s, width, MAX_CAT_LINES)).collect();
        let widest = lines.iter().map(|l| st.widest(l)).fold(0.0, f32::max);
        if asked.is_some() || widest <= width * 1.03 {
            let size = lines.iter().map(Vec::len).max().unwrap_or(1) as f32 * lh;
            // One long word may run into its neighbours; many of them would touch.
            let usual = lines.iter().map(|l| st.widest(l)).sum::<f32>() / lines.len().max(1) as f32;
            return CatText { lines, angle: 0.0, skip: every(usual), size };
        }
    }
    let angle = asked.unwrap_or(if width >= lh * 1.3 { -45.0 } else { -90.0 });
    let (sin, cos) = angle.abs().to_radians().sin_cos();
    let long = ((room - lh * cos) / sin.max(0.05)).max(lh);
    let lines: Vec<Vec<String>> = c.cats.iter().map(|s| vec![st.clip(s, long)]).collect();
    let size = lines.iter().map(|l| st.widest(l)).fold(0.0, f32::max) * sin + lh * cos;
    CatText { lines, angle, skip: every(lh * 0.9 / sin.max(0.3)), size }
}

/// The room around the plot for what is written outside it, and the category labels.
struct Margins {
    left: f32,
    right: f32,
    top: f32,
    bottom: f32,
    cat: CatText,
    cat_edge: Edge,
    val_edge: Edge,
    /// How far from the plot the labels of the vertical and of the horizontal axis reach: their
    /// titles start there.
    side: f32,
    under: f32,
}

/// The margins what is written around the plot needs in `area`, for a plot of `plot` when the
/// file fixes it. Labels that aren't drawn take no room; an axis title adds its lines on its side.
fn axis_margins(c: &Chart, ax: &Axes, area: Rect, plot: Option<Rect>) -> Margins {
    let scatter = c.kind.xy();
    let (cat_on, val_on) = (!c.cat.deleted, !c.val.deleted);
    let (cat_labels, val_labels) = (cat_on && c.cat.labels, val_on && c.val.labels);
    let tick = |on: bool, out: bool| if on && out { TICK } else { 0.0 };
    // The axes' places, on a frame of unit size.
    let g = frame(c, ax, Rect { x: 0.0, y: 0.0, w: 1.0, h: 1.0 });
    let from_near = |p: f32, vertical: bool| if vertical { 1.0 - p } else { p };
    let cat_at = from_near(g.val(g.cross), !c.horizontal);
    let val_at = from_near(g.val_axis(c.val_look.cross), c.horizontal);
    let cat_edge = Edge::of(c.cat_look.side, cat_at, c.val_look.reversed);
    let val_edge = Edge::of(c.val_look.side, val_at, c.cat_look.reversed);
    let vst = &c.val_look.style;
    let val_size = if !val_labels {
        0.0
    } else if c.horizontal {
        vst.line() + GAP + tick(val_on, c.val_look.ticks.1)
    } else {
        ax.vticks.iter().map(|(_, s)| vst.width(s)).fold(0.0, f32::max) + GAP + tick(val_on, c.val_look.ticks.1)
    };
    let (inner_w, inner_h) = plot.map_or((area.w, area.h), |p| (p.w, p.h));
    let title = |edge: Edge, t: f32| if edge == Edge::Far { (0.0, t) } else { (t, 0.0) };
    let cat_tick = tick(cat_on, c.cat_look.ticks.1);
    let (vtitle, htitle) = (side_title(c, area.w).map_or(0.0, |t| t.room), under_title(c, area.w).map_or(0.0, |t| t.room));
    let mut m = if c.horizontal {
        let band = plot.map_or((area.h - val_size - htitle).max(1.0), |p| p.h) / c.n.max(1) as f32;
        let cat = if cat_labels { cat_text(c, band, (area.w * CAT_SHARE - vtitle - GAP).max(1.0)) } else { CatText::default() };
        let cat_size = if cat_labels { cat.size + GAP + cat_tick } else { 0.0 };
        let (l, r) = cat_edge.room(cat_size, inner_w);
        let (b, t) = val_edge.room(val_size, inner_h);
        let (tl, tr) = title(cat_edge, vtitle);
        let (tb, tt) = title(val_edge, htitle);
        // Half of the last value's text passes the plot's end.
        let half = if val_labels { ax.vticks.last().map_or(0.0, |(_, s)| vst.width(s) / 2.0) } else { 0.0 };
        let (l, r) = if c.val_look.reversed { ((l + tl).max(half), r + tr) } else { (l + tl, (r + tr).max(half)) };
        Margins {
            left: l,
            right: r,
            top: t + tt,
            bottom: b + tb,
            cat,
            cat_edge,
            val_edge,
            side: cat_edge.room(cat_size, inner_w).0.max(r - tr),
            under: b.max(t),
        }
    } else {
        let (l, r) = val_edge.room(val_size, inner_w);
        let (tl, tr) = title(val_edge, vtitle);
        let band = plot.map_or((area.w - l - r - vtitle).max(1.0), |p| p.w) / c.n.max(1) as f32;
        let cat = if !cat_labels {
            CatText::default()
        } else if scatter {
            CatText { size: c.cat_look.style.line(), skip: 1, ..Default::default() }
        } else if let Some(t) = &c.table {
            // The categories head the columns of the data table.
            let lines: Vec<Vec<String>> = c.cats.iter().map(|s| t.style.wrap(s, band - 2.0, MAX_CAT_LINES)).collect();
            let head = lines.iter().map(Vec::len).max().unwrap_or(1) as f32 * t.style.line();
            CatText { lines, angle: 0.0, skip: 1, size: head + t.style.line() * c.series.len() as f32 }
        } else {
            cat_text(c, band, (area.h * CAT_SHARE - htitle - GAP).max(1.0))
        };
        let cat_size = if cat_labels { cat.size + GAP + cat_tick } else { 0.0 };
        let (b, t) = cat_edge.room(cat_size, inner_h);
        let (tb, tt) = title(cat_edge, htitle);
        // The value axis of what is drawn over it stands on the right.
        let r = r + c.over.iter().find_map(second_labels).map_or(0.0, |(size, _)| size);
        let l = c.table.as_ref().map_or(l, |t| l.max((t.names(c) + 6.0).min(area.w * CAT_SHARE)));
        // Half a line of the last value's text passes the plot's end.
        let half = if val_labels { vst.line() / 2.0 } else { 0.0 };
        Margins {
            left: l + tl,
            right: r + tr,
            top: (t + tt).max(half),
            bottom: (b + tb).max(half),
            cat,
            cat_edge,
            val_edge,
            side: l.max(r),
            under: b.max(t),
        }
    };
    // A chart too small for its labels keeps a little plot.
    m.left = m.left.min(area.w);
    m
}

/// The room the labels of a chart drawn over another take on their own axis, and the axis; none
/// when it shares the other's or shows no labels.
fn second_labels(o: &Chart) -> Option<(f32, Axes)> {
    let ax = (o.second && !o.val.deleted && o.val.labels).then(|| Axes::of(o))?;
    let wide = ax.vticks.iter().map(|(_, s)| o.val_look.style.width(s)).fold(0.0, f32::max);
    Some((wide + GAP + if o.val_look.ticks.1 { TICK } else { 0.0 }, ax))
}

/// An axis title as it is drawn: its lines, turned `angle` degrees clockwise, in `room` points
/// beside the plot.
struct AxisTitle<'a> {
    title: &'a Title,
    lines: Vec<(String, &'a Style)>,
    angle: f32,
    room: f32,
}

/// The title of the vertical axis (the value axis for columns, the category axis for bars), when
/// it has one. Word turns it counter-clockwise (reading upwards) unless the file turns it the other
/// way or keeps it horizontal (`rot="0"`, wrapped in a strip of its own, at most a quarter of
/// `area_w`, so the plot keeps its room); any other rotation is read as counter-clockwise.
fn side_title(c: &Chart, area_w: f32) -> Option<AxisTitle<'_>> {
    let (axis, look) = if c.horizontal { (&c.cat, &c.cat_look) } else { (&c.val, &c.val_look) };
    let title = look.title.as_ref()?;
    let r = axis.title_rot.unwrap_or(-90.0).rem_euclid(360.0);
    if r.is_finite() && !(1.0..=359.0).contains(&r) {
        let lines = title.wrapped(if area_w.is_finite() { (area_w * 0.18).max(1.0) } else { 1.0 });
        let wide = lines.iter().map(|(l, s)| s.width(l)).fold(0.0, f32::max);
        return Some(AxisTitle { title, lines, angle: 0.0, room: wide.min((area_w * 0.25).max(0.0)) + GAP });
    }
    let angle = if (r - 90.0).abs() < 1.0 { 90.0 } else { -90.0 };
    let lines = title.wrapped(c.size.1 * 0.9);
    let room = lines.iter().map(|(_, s)| s.line()).sum();
    Some(AxisTitle { title, lines, angle, room })
}

/// The title of the horizontal axis, when it has one.
fn under_title(c: &Chart, area_w: f32) -> Option<AxisTitle<'_>> {
    let look = if c.horizontal { &c.val_look } else { &c.cat_look };
    let title = look.title.as_ref()?;
    let lines = title.wrapped(area_w * 0.9);
    let room = lines.iter().map(|(_, s)| s.line()).sum();
    Some(AxisTitle { title, lines, angle: 0.0, room })
}

fn frame(c: &Chart, ax: &Axes, plot: Rect) -> Frame {
    Frame {
        plot,
        horiz: c.horizontal,
        n: c.n,
        vs: ax.vs,
        xs: ax.xs,
        mid: c.val.mid && c.kind != Kind::Bar,
        rev_cat: c.cat_look.reversed,
        rev_val: c.val_look.reversed,
        cross: crossing(c.cat_look.cross, ax.vs),
    }
}

/// A bar, column, line, area, scatter or bubble chart in `area`: gridlines, series, axes, then labels.
pub(super) fn cartesian(out: &mut Vec<GraphicItem>, c: &Chart, area: Rect) {
    if c.n == 0 {
        return;
    }
    // The file's own place for the plot, or for the plot with its labels.
    let given = c.plot_layout.as_ref().and_then(|l| l.rect(c.size.0, c.size.1).map(|r| (r, l.inner)));
    let fixed = given.filter(|(_, inner)| *inner).map(|(r, _)| r);
    let area = given.filter(|(_, inner)| !*inner).map_or(area, |(r, _)| r);
    let inner =
        |m: &Margins| fixed.unwrap_or(Rect { x: area.x + m.left, y: area.y + m.top, w: area.w - m.left - m.right, h: area.h - m.top - m.bottom });
    let bubbles = if c.kind == Kind::Bubble { bubble_list(c, area) } else { Vec::new() };
    let mut ax = Axes::of(c);
    let mut m = axis_margins(c, &ax, area, fixed);
    // Room for the bubbles at this plot's size, then the margins the new tick labels need, until
    // the plot keeps its size (a few rounds; what still crosses the plot's edge is cut).
    let mut fitted = (0.0, 0.0);
    for _ in 0..if bubbles.is_empty() { 0 } else { 4 } {
        let p = inner(&m);
        if (p.w, p.h) == fitted {
            break;
        }
        fitted = (p.w, p.h);
        ax = Axes::fitting(c, &bubbles, p.w, p.h);
        m = axis_margins(c, &ax, area, fixed);
    }
    if bubbles.is_empty() && ax.thin_out(c, inner(&m)) {
        m = axis_margins(c, &ax, area, fixed);
    }
    let plot = inner(&m);
    if plot.w < 1.0 || plot.h < 1.0 {
        return;
    }
    let g = frame(c, &ax, plot);
    ground(out, plot, &super::style::Ground { stroke: None, ..c.plot_ground });
    if let Some(look) = c.val_look.minor {
        draw_minor_grid(out, &g, c.val_look.minor_unit, look);
    }
    if c.val.grid {
        draw_grid(out, &g, &ax.vticks, c.val_look.grid);
    }
    if c.cat.grid {
        draw_cat_grid(out, &g, &ax.xticks, c.kind, c.cat_look.grid);
    }
    let mut labels = Vec::new();
    match c.kind {
        Kind::Bar => bars(out, c, &g, &mut labels),
        Kind::Line => lines(out, c, &g, &mut labels),
        Kind::Area => areas(out, c, &g, &mut labels),
        Kind::Scatter => draw_scatter(out, c, &g, &mut labels),
        Kind::Bubble => draw_bubbles(out, c, &g, &bubbles, &mut labels),
        Kind::Pie | Kind::Doughnut | Kind::Radar => {}
    }
    for o in &c.over {
        let own = o.second.then(|| Axes::of(o));
        let g = Frame { n: c.n, mid: g.mid && c.kind != Kind::Bar, ..frame(if o.second { o } else { c }, own.as_ref().unwrap_or(&ax), plot) };
        match o.kind {
            Kind::Bar => bars(out, o, &g, &mut labels),
            Kind::Area => areas(out, o, &g, &mut labels),
            _ => lines(out, o, &g, &mut labels),
        }
    }
    draw_axes(out, c, &g, &ax);
    if let Some((o, (_, ax))) = c.over.iter().find_map(|o| Some((o, second_labels(o)?))) {
        draw_value_labels(out, o, &Frame { rev_cat: false, ..frame(o, &ax, plot) }, &ax.vticks, Edge::Far);
    }
    draw_data_labels(out, &labels, c.size);
    if !c.val.deleted && c.val.labels {
        draw_value_labels(out, c, &g, &ax.vticks, m.val_edge);
    }
    if !c.cat.deleted && c.cat.labels {
        draw_category_labels(out, c, &g, &ax.xticks, &m);
    }
    draw_axis_titles(out, c, &g, &m, area);
}

impl Axes {
    /// Fewer value ticks when their texts would touch in `plot`; whether it changed them.
    fn thin_out(&mut self, c: &Chart, plot: Rect) -> bool {
        if c.val_look.unit.is_some() || c.val.deleted || !c.val.labels || !(plot.w > 1.0 && plot.h > 1.0) {
            return false;
        }
        let st = &c.val_look.style;
        let need = if c.horizontal { self.vticks.iter().map(|(_, s)| st.width(s)).fold(0.0, f32::max) + st.size * 0.6 } else { st.line() };
        let len = if c.horizontal { plot.w } else { plot.h };
        if self.vticks.len() as f32 * need <= len * 1.1 {
            return false;
        }
        let steps = f64::from((len / need).floor().max(1.0));
        let (dlo, dhi) = extent(c);
        let ends = if c.grouping == Grouping::Percent { (Some(0.0), Some(1.0)) } else { (c.val.min, c.val.max) };
        let zero = !(c.kind == Kind::Line || c.kind.xy()) || !narrow(dlo, dhi);
        self.vs = stepped_scale(dlo, dhi, zero, ends.0, ends.1, steps);
        self.vticks = value_ticks(c, &self.vs);
        true
    }
}

/// The axis titles: that of the vertical axis on its side of the plot, turned to read along it;
/// that of the horizontal one under the plot (or above, with its labels). One the file places
/// itself goes there.
fn draw_axis_titles(out: &mut Vec<GraphicItem>, c: &Chart, g: &Frame, m: &Margins, area: Rect) {
    let p = g.plot;
    let (side_edge, under_edge) = if c.horizontal { (m.cat_edge, m.val_edge) } else { (m.val_edge, m.cat_edge) };
    let place = |t: &AxisTitle, x: f32, y: f32, w: f32, h: f32| match &t.title.layout {
        Some(l) => Rect { x: (l.x * c.size.0).min(c.size.0 - w).max(0.0), y: (l.y * c.size.1).min(c.size.1 - h).max(0.0), w, h },
        None => Rect { x, y, w, h },
    };
    if let Some(t) = side_title(c, area.w) {
        let upright = t.angle == 0.0;
        let tall: f32 = t.lines.iter().map(|(_, s)| s.line()).sum();
        // (A title the plot leaves no room beside stays on the chart.)
        let x = if side_edge == Edge::Far { p.right() + m.side } else { (p.x - m.side - t.room).max(0.0) };
        if upright {
            let strip = (t.room - GAP).max(1.0);
            let r = place(&t, x, p.y + (p.h - tall) / 2.0, strip, tall);
            ground(out, r, &t.title.ground);
            stack(out, &t.lines, r, strip);
        } else {
            let long = t.lines.iter().map(|(l, s)| s.width(l)).fold(0.0, f32::max) + 4.0;
            let r = place(&t, x, p.y + (p.h - long) / 2.0, tall, long);
            // Along the plot, and still on the chart when longer than it.
            let r = Rect { y: r.y.min(c.size.1 - long).max(0.0), ..r };
            ground(out, r, &t.title.ground);
            let mut x = if t.angle < 0.0 { r.x } else { r.right() };
            for (l, s) in &t.lines {
                let lh = s.line();
                let l = s.clip(l, c.size.1);
                let left = if t.angle < 0.0 { x } else { x - lh };
                put(out, Rect { x: left, y: r.y, w: lh, h: r.h }, &l, s, TextAlign::Center, t.angle);
                x += if t.angle < 0.0 { lh } else { -lh };
            }
        }
    }
    if let Some(t) = under_title(c, area.w) {
        let long = t.lines.iter().map(|(l, s)| s.width(l)).fold(0.0, f32::max) + 4.0;
        let y = if under_edge == Edge::Far { p.y - m.under - t.room } else { (p.bottom() + m.under).min(c.size.1 - t.room) };
        let r = place(&t, p.x + (p.w - long) / 2.0, y, long, t.room);
        ground(out, r, &t.title.ground);
        stack(out, &t.lines, r, c.size.0);
    }
}

/// Lines of text one under another in `r`, each cut to `width`.
fn stack(out: &mut Vec<GraphicItem>, lines: &[(String, &Style)], r: Rect, width: f32) {
    let mut y = r.y;
    for (l, s) in lines {
        put(out, Rect { y, h: s.line(), ..r }, &s.clip(l, width), s, TextAlign::Center, 0.0);
        y += s.line();
    }
}

/// Minor gridlines between the value ticks: every `unit`, or five to a step.
fn draw_minor_grid(out: &mut Vec<GraphicItem>, g: &Frame, unit: Option<f64>, (colour, width): (Rgb, f32)) {
    const MOST: f64 = 200.0;
    let step = unit.unwrap_or(g.vs.step / 5.0);
    let n = ((g.vs.hi - g.vs.lo) / step + 1e-9).floor();
    if !(n.is_finite() && n > 0.0 && n <= MOST) {
        return;
    }
    let plot = g.plot;
    let segs = (0..=n as usize).flat_map(|k| {
        let p = g.val(g.vs.lo + k as f64 * step);
        if g.horiz { seg(p, plot.y, p, plot.bottom()) } else { seg(plot.x, p, plot.right(), p) }
    });
    stroke(out, segs.collect(), colour, width);
}

/// Major gridlines at the value ticks.
fn draw_grid(out: &mut Vec<GraphicItem>, g: &Frame, ticks: &[(f64, String)], (colour, width): (Rgb, f32)) {
    let plot = g.plot;
    for (t, _) in ticks {
        let p = g.val(*t);
        let segs = if g.horiz { seg(p, plot.y, p, plot.bottom()) } else { seg(plot.x, p, plot.right(), p) };
        stroke(out, segs, colour, width);
    }
}

/// Gridlines along the category axis: across the plot at each category's centre (where line and
/// area points sit, on the tick marks when the axis crosses "midCat"), at the x ticks of a
/// scatter chart.
fn draw_cat_grid(out: &mut Vec<GraphicItem>, g: &Frame, xticks: &[(f64, String)], kind: Kind, (colour, width): (Rgb, f32)) {
    let plot = g.plot;
    // Scatter and bubble charts put their x gridlines on the numeric x axis' ticks.
    if kind.xy() {
        for (t, _) in xticks {
            let p = g.scat_x(*t);
            stroke(out, seg(p, plot.y, p, plot.bottom()), colour, width);
        }
        return;
    }
    for i in 0..g.n {
        let segs = if g.horiz {
            let p = g.band_start(i) + g.band() / 2.0;
            seg(plot.x, p, plot.right(), p)
        } else {
            // Bars stay in their bands; only line and area points move onto the ticks.
            let p = if matches!(kind, Kind::Line | Kind::Area) { g.cat_x(i) } else { g.band_start(i) + g.band() / 2.0 };
            seg(p, plot.y, p, plot.bottom())
        };
        stroke(out, segs, colour, width);
    }
}

/// The category axis line, the plot area's outline and the value axis line, as the file shows
/// them, each axis with its tick marks where it crosses the other.
fn draw_axes(out: &mut Vec<GraphicItem>, c: &Chart, g: &Frame, ax: &Axes) {
    let plot = g.plot;
    let (cat_at, val_at) = (g.val(g.cross), g.val_axis(c.val_look.cross));
    // A tick mark across a vertical line at `at`, or a horizontal one; `out` is towards the near edge.
    let mark = |upright: bool, at: f32, p: f32, (inward, outward): (bool, bool)| {
        let (i, o) = (if inward { TICK } else { 0.0 }, if outward { TICK } else { 0.0 });
        if upright {
            let far = at > plot.x + plot.w * 0.999;
            if far { seg(at - i, p, at + o, p) } else { seg(at - o, p, at + i, p) }
        } else {
            let far = at < plot.y + plot.h * 0.001;
            if far { seg(p, at - o, p, at + i) } else { seg(p, at - i, p, at + o) }
        }
    };
    if !c.cat.deleted && c.cat.line {
        let segs = if g.horiz { seg(cat_at, plot.y, cat_at, plot.bottom()) } else { seg(plot.x, cat_at, plot.right(), cat_at) };
        let (colour, width) = c.cat_look.line;
        stroke(out, segs, colour, width);
        // Category ticks stand between the bands, or at the points.
        let bands = if g.mid { g.n.saturating_sub(1) } else { g.n };
        let marks: Vec<f32> = if c.kind.xy() {
            ax.xticks.iter().map(|(t, _)| g.scat_x(*t)).collect()
        } else if bands == 0 || g.band() < 2.0 {
            Vec::new()
        } else {
            (0..=bands).map(|k| g.along(k as f32 / bands as f32)).collect()
        };
        if c.cat_look.ticks != (false, false) {
            stroke(out, marks.into_iter().flat_map(|p| mark(g.horiz, cat_at, p, c.cat_look.ticks)).collect(), colour, width);
        }
    }
    if let Some(color) = c.plot_ground.stroke {
        stroke(out, rect_segs(plot.x, plot.y, plot.right(), plot.bottom()), color, c.plot_ground.width);
    }
    if !c.val.deleted && c.val.line {
        let segs = if g.horiz { seg(plot.x, val_at, plot.right(), val_at) } else { seg(val_at, plot.y, val_at, plot.bottom()) };
        let (colour, width) = c.val_look.line;
        stroke(out, segs, colour, width);
        if c.val_look.ticks != (false, false) {
            stroke(out, ax.vticks.iter().flat_map(|(t, _)| mark(!g.horiz, val_at, g.val(*t), c.val_look.ticks)).collect(), colour, width);
        }
    }
}

/// Where labels at `edge` of a plot from `near` to `far` start, and whether they are on its far side.
fn label_line(edge: Edge, near: f32, far: f32, tick: bool) -> (f32, bool) {
    let gap = GAP / 2.0 + if tick { TICK } else { 0.0 };
    let out = (near - far).signum();
    match edge {
        Edge::Near => (near + out * gap, false),
        Edge::Far => (far - out * gap, true),
        Edge::At(t) => (near + (far - near) * t + out * gap, false),
    }
}

/// Value tick labels: under the plot for bars, else to the left of it (or on the other side, when
/// the axis or the file puts them there).
fn draw_value_labels(out: &mut Vec<GraphicItem>, c: &Chart, g: &Frame, ticks: &[(f64, String)], edge: Edge) {
    let st = &c.val_look.style;
    let lh = st.line();
    let p = g.plot;
    let ticked = c.val_look.ticks.1 && c.val.line;
    for (t, s) in ticks {
        let at = g.val(*t);
        if g.horiz {
            let (y, above) = label_line(edge, p.bottom(), p.y, ticked);
            put_at(out, at, if above { y - lh } else { y }, s, st);
        } else {
            let (x, right) = label_line(edge, p.x, p.right(), ticked);
            let w = st.width(s) + 4.0;
            let (x, align) = if right { (x, TextAlign::Left) } else { (x - w, TextAlign::Right) };
            put(out, Rect { x, y: at - lh / 2.0, w, h: lh }, s, st, align, 0.0);
        }
    }
}

/// Category labels: scatter x ticks, bar labels beside their bars, column labels under their
/// bands (every `skip`-th).
fn draw_category_labels(out: &mut Vec<GraphicItem>, c: &Chart, g: &Frame, xticks: &[(f64, String)], m: &Margins) {
    let st = &c.cat_look.style;
    let lh = st.line();
    let p = g.plot;
    let ticked = c.cat_look.ticks.1 && c.cat.line;
    let shown = m.cat.lines.iter().enumerate().filter(|(i, _)| i % m.cat.skip.max(1) == 0);
    if g.horiz {
        let (x, right) = label_line(m.cat_edge, p.x, p.right(), ticked);
        let w = m.cat.size;
        for (i, lines) in shown {
            let top = g.band_start(i) + g.band() / 2.0 - lines.len() as f32 * lh / 2.0;
            let (x, align) = if right { (x, TextAlign::Left) } else { (x - w, TextAlign::Right) };
            for (k, s) in lines.iter().enumerate() {
                put(out, Rect { x, y: top + k as f32 * lh, w, h: lh }, s, st, align, 0.0);
            }
        }
        return;
    }
    let (y, above) = label_line(m.cat_edge, p.bottom(), p.y, ticked);
    if c.kind.xy() {
        for (t, s) in xticks {
            put_at(out, g.scat_x(*t), if above { y - lh } else { y }, s, st);
        }
        return;
    }
    if let Some(t) = &c.table {
        draw_table(out, c, g, t, &m.cat.lines, m.side);
        return;
    }
    if m.cat.angle == 0.0 {
        let w = g.band() * m.cat.skip.max(1) as f32;
        for (i, lines) in shown {
            let top = if above { y - lines.len() as f32 * lh } else { y };
            for (k, s) in lines.iter().enumerate() {
                put(out, Rect { x: g.cat_x(i) - w / 2.0, y: top + k as f32 * lh, w, h: lh }, s, st, TextAlign::Center, 0.0);
            }
        }
        return;
    }
    // Turned labels end (or start) at their category: the end nearest to the axis.
    let (sin, cos) = m.cat.angle.abs().to_radians().sin_cos();
    let ends = (m.cat.angle < 0.0) != above;
    for (i, lines) in shown {
        for s in lines {
            let w = st.width(s) + 2.0;
            let dx = w / 2.0 * cos * if ends { -1.0 } else { 1.0 };
            let dy = (w / 2.0 * sin + lh / 2.0 * cos) * if above { -1.0 } else { 1.0 };
            let (cx, cy) = (g.cat_x(i) + dx, y + dy);
            let align = if ends { TextAlign::Right } else { TextAlign::Left };
            put(out, Rect { x: cx - w / 2.0, y: cy - lh / 2.0, w, h: lh }, s, st, align, m.cat.angle);
        }
    }
}

impl DataTable {
    /// The width of the series' names with their keys, points.
    fn names(&self, c: &Chart) -> f32 {
        let names = c.legend_entries().iter().map(|e| self.style.width(&e.text)).fold(0.0, f32::max);
        names + if self.keys { c.key_width() + GAP } else { 0.0 }
    }
}

/// The data table under the plot: the categories, then a row of values for each series, its name
/// in the `left` points beside the plot.
fn draw_table(out: &mut Vec<GraphicItem>, c: &Chart, g: &Frame, t: &DataTable, cats: &[Vec<String>], left: f32) {
    let (p, st, band) = (g.plot, &t.style, g.band());
    let lh = st.line();
    let head = cats.iter().map(Vec::len).max().unwrap_or(1) as f32 * lh;
    let top = p.bottom();
    let cell = |out: &mut Vec<GraphicItem>, i: usize, y: f32, s: &str| {
        let x = g.band_start(i);
        put(out, Rect { x, y, w: band, h: lh }, &st.clip(s, band), st, TextAlign::Center, 0.0);
    };
    for (i, lines) in cats.iter().enumerate() {
        for (k, s) in lines.iter().enumerate() {
            cell(out, i, top + k as f32 * lh, s);
        }
    }
    let names = c.series.iter().enumerate().map(|(j, _)| c.series_entry(j));
    let start = p.x - left;
    for (j, (s, name)) in c.series.iter().zip(names).enumerate() {
        let y = top + head + j as f32 * lh;
        let key = if t.keys { c.key_width() + GAP } else { 0.0 };
        if t.keys {
            draw_key(out, start + 2.0, y + lh / 2.0, &name);
        }
        let room = left - key - 4.0;
        put(out, Rect { x: start + 2.0 + key, y, w: room, h: lh }, &st.clip(&name.text, room), st, TextAlign::Left, 0.0);
        for (i, v) in s.raw.iter().enumerate().take(g.n) {
            if let Some(v) = v {
                cell(out, i, y, &value_text(*v, s.fmt.as_deref()));
            }
        }
    }
    let (colour, width) = t.line;
    let end = top + head + lh * c.series.len() as f32;
    let mut segs = Vec::new();
    if t.across {
        segs.extend((0..c.series.len()).flat_map(|k| {
            let y = top + head + lh * k as f32;
            seg(start, y, p.right(), y)
        }));
    }
    if t.down {
        segs.extend((1..g.n).flat_map(|k| {
            let x = p.x + k as f32 * band;
            seg(x, top, x, end)
        }));
    }
    if t.outline {
        segs.extend(seg(p.x, top, p.x, end));
        segs.extend(seg(p.right(), top, p.right(), end));
        segs.extend(seg(start, end, p.right(), end));
        segs.extend(seg(start, top + head, start, end));
        segs.extend(seg(p.x, top, p.right(), top));
    }
    stroke(out, segs, colour, width);
}

/// Whether data `lo..hi` is a narrow band away from zero: its span is under a sixth of the end
/// farther from zero (the mirror image for negative data).
pub(super) fn narrow(lo: f64, hi: f64) -> bool {
    if lo > 0.0 {
        (hi - lo) / hi < 1.0 / 6.0
    } else if hi < 0.0 {
        (hi - lo) / lo.abs() < 1.0 / 6.0
    } else {
        false
    }
}

/// Lowest and highest value of the plot; stacked series add up per category.
fn extent(c: &Chart) -> (f64, f64) {
    let mut pts: Vec<f64> = Vec::new();
    if c.stacked() {
        for i in 0..c.n {
            let (mut p, mut q) = (0.0, 0.0);
            for s in &c.series {
                match s.values.get(i).copied().flatten() {
                    Some(v) if v >= 0.0 => p += v,
                    Some(v) => q += v,
                    None => {}
                }
            }
            pts.push(p);
            pts.push(q);
        }
    } else {
        pts.extend(c.series.iter().flat_map(|s| s.values.iter().flatten().copied()));
    }
    for (lo, hi) in c.over.iter().filter(|o| !o.second).map(extent) {
        pts.extend([lo, hi]);
    }
    let lo = pts.iter().copied().fold(f64::INFINITY, f64::min);
    let hi = pts.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    if lo.is_finite() && hi.is_finite() { (lo, hi) } else { (0.0, 0.0) }
}

/// Range of scatter x values (index + 1 where missing).
fn x_extent(c: &Chart) -> (f64, f64) {
    let xs: Vec<f64> = c.series.iter().flat_map(|s| s.xs.iter().flatten().copied()).collect();
    let lo = xs.iter().copied().fold(f64::INFINITY, f64::min);
    let hi = xs.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    if lo.is_finite() && hi.is_finite() { (lo, hi) } else { (0.0, 1.0) }
}

fn bars(out: &mut Vec<GraphicItem>, c: &Chart, g: &Frame, labels: &mut Vec<DataLabel>) {
    let stacked = c.stacked();
    let slots = if stacked { 1 } else { c.series.len().max(1) };
    let ov = if stacked { 0.0 } else { c.overlap };
    let ns = slots as f32;
    let band = g.band();
    let thick = band / (ns - (ns - 1.0) * ov + c.gap);
    let group = thick * (ns - (ns - 1.0) * ov);
    let mut pos = vec![0.0f64; g.n];
    let mut neg = vec![0.0f64; g.n];
    for (j, s) in c.series.iter().enumerate().filter(|(_, s)| has_values(s)) {
        let slot = if stacked { 0 } else { j };
        let slot = (if g.horiz != g.rev_cat { slots.saturating_sub(1 + slot) } else { slot }) as f32;
        for i in 0..g.n {
            let Some(v) = s.values.get(i).copied().flatten() else { continue };
            let (v0, v1) = if !stacked {
                (g.cross, v)
            } else if v >= 0.0 {
                let Some(p) = pos.get_mut(i) else { continue };
                let b = *p;
                *p += v;
                (b, *p)
            } else {
                let Some(q) = neg.get_mut(i) else { continue };
                let b = *q;
                *q += v;
                (b, *q)
            };
            let a = g.band_start(i) + (band - group) / 2.0 + slot * thick * (1.0 - ov);
            let (p0, p1) = (g.val(v0), g.val(v1));
            let (p0, p1) = (p0.min(p1), p0.max(p1));
            let segs = if g.horiz { rect_segs(p0, a, p1, a + thick) } else { rect_segs(a, p0, a + thick, p1) };
            if !s.no_fill {
                fill(out, segs.clone(), c.point_colour(j, i));
            }
            // An explicit outline shows without a fill too, in the point's own line colour or the
            // series' (a varied accent only when neither sets one).
            let own = s.outlines.get(i).copied().flatten();
            if s.no_fill {
                if let (true, Some(w)) = (s.line, s.line_w) {
                    stroke(out, segs, own.unwrap_or_else(|| c.point_colour(j, i)), w);
                }
            } else if let Some(colour) = own {
                stroke(out, segs, colour, s.line_w.unwrap_or(0.75));
            }
            let mid = a + thick / 2.0;
            // The end of the bar its value is at, and the one at the axis.
            let (end, start) = (g.val(v1), g.val(v0));
            push_label(labels, c, j, i, |pos| {
                let pos = pos.unwrap_or(if stacked { LabelPos::Center } else { LabelPos::OutEnd });
                let rises = if v1 == v0 { true } else { v1 > v0 };
                // Towards larger values and back.
                let (on, back) = match (g.horiz, g.rev_val != rises) {
                    (true, true) => (LabelPos::Right, LabelPos::Left),
                    (true, false) => (LabelPos::Left, LabelPos::Right),
                    (false, true) => (LabelPos::Above, LabelPos::Below),
                    (false, false) => (LabelPos::Below, LabelPos::Above),
                };
                let (p, side) = match pos {
                    LabelPos::InEnd => (end, back),
                    LabelPos::InBase => (start, on),
                    LabelPos::Center => ((p0 + p1) / 2.0, LabelPos::Center),
                    _ => (end, on),
                };
                let off = if side == LabelPos::Center { 0.0 } else { 1.5 };
                if g.horiz { (p, mid, side, off) } else { (mid, p, side, off) }
            });
        }
    }
}

/// Adds the label of point `i` of series `j`, if it shows one, where `place` says: a point, the
/// side of it and how far, given the place the file asks for.
fn push_label(labels: &mut Vec<DataLabel>, c: &Chart, j: usize, i: usize, place: impl FnOnce(Option<LabelPos>) -> (f32, f32, LabelPos, f32)) {
    let Some((lines, l)) = label_of(c, j, i, None) else { return };
    let (x, y, pos, off) = place(l.pos);
    labels.push(DataLabel { x, y, lines, pos, off, style: l.style.clone(), ground: l.ground, moved: l.moved });
}

/// The side of a point its label goes on: one of the five plain ones, right when the file asks
/// for none.
fn point_side(pos: Option<LabelPos>) -> LabelPos {
    pos.filter(|p| matches!(p, LabelPos::Above | LabelPos::Below | LabelPos::Left | LabelPos::Right | LabelPos::Center)).unwrap_or(LabelPos::Right)
}

/// Whether a series has any point to draw.
pub(super) fn has_values(s: &Series) -> bool {
    s.values.iter().any(Option::is_some)
}

/// Line series; stacked ones are drawn at the running total of the series up to them.
fn lines(out: &mut Vec<GraphicItem>, c: &Chart, g: &Frame, labels: &mut Vec<DataLabel>) {
    let mut total = vec![0.0f64; g.n];
    for (j, s) in c.series.iter().enumerate().filter(|(_, s)| has_values(s)) {
        let pts: Vec<Option<(f32, f32)>> = (0..g.n)
            .map(|i| {
                let v = s.values.get(i).copied().flatten()?;
                let y = match total.get_mut(i) {
                    Some(t) if c.stacked() => {
                        *t += v;
                        *t
                    }
                    _ => v,
                };
                Some((g.cat_x(i), g.val(y)))
            })
            .collect();
        for (i, p) in pts.iter().enumerate() {
            if let Some((x, y)) = p {
                push_label(labels, c, j, i, |pos| (*x, *y, point_side(pos), marker_half(s, c.draws_markers(j)) + 2.0));
            }
        }
        if s.line {
            series_line(out, c, j, &pts);
        }
        if c.draws_markers(j) {
            markers(out, &pts, |i| c.marker_colour(j, i), s);
        }
    }
}

/// Series `j`'s line through `pts`: one path in the series colour, or, when the chart varies
/// colours by point or a point has its own line colour ([`Chart::segmented`]), one piece per
/// point (straight, or a piece of the smooth curve) in the line colour of the point it ends at.
fn series_line(out: &mut Vec<GraphicItem>, c: &Chart, j: usize, pts: &[Option<(f32, f32)>]) {
    let Some(s) = c.series.get(j) else { return };
    let w = s.line_w.unwrap_or(LINE_W);
    if c.segmented(j) && s.smooth {
        for (to, piece) in smooth_pieces(pts) {
            stroke(out, piece, c.line_colour(j, to), w);
        }
    } else if c.segmented(j) {
        point_segments(out, pts, false, |i| c.line_colour(j, i), w);
    } else {
        stroke(out, curve(pts.iter().copied(), s.smooth), c.series_colour(j), w);
    }
}

/// Default size of a marker, points.
const MARKER: f32 = 7.0;

/// The marker of series `j` as the legend shows it: its symbol, size and colour.
pub(super) fn key_mark(c: &Chart, j: usize) -> Option<(Symbol, f32, Rgb)> {
    let s = c.series.get(j).filter(|_| c.draws_markers(j))?;
    Some((s.symbol, 2.0 * marker_half(s, true), c.marker_colour(j, 0)))
}

/// Half a series' marker size, points; zero when it draws no markers.
fn marker_half(s: &Series, drawn: bool) -> f32 {
    if drawn { s.marker_size.filter(|v| v.is_finite()).unwrap_or(MARKER).clamp(2.0, 72.0) / 2.0 } else { 0.0 }
}

/// A series' point markers in the series' symbol and size, for lines and scatter charts; point
/// `i`'s marker is filled or stroked in `colour(i)`. Missing points have none.
fn markers(out: &mut Vec<GraphicItem>, pts: &[Option<(f32, f32)>], colour: impl Fn(usize) -> Rgb, s: &Series) {
    let size = 2.0 * marker_half(s, true);
    // Stroked symbols (x, plus, star) of one colour in a row share a path.
    let mut strokes: Vec<PathSeg> = Vec::new();
    let mut stroke_colour = None;
    for (i, p) in pts.iter().enumerate().filter_map(|(i, p)| p.map(|p| (i, p))) {
        let colour = colour(i);
        let segs = symbol(out, p, s.symbol, size, colour);
        if segs.is_empty() {
            continue;
        }
        if let Some(prev) = stroke_colour.filter(|c| *c != colour) {
            stroke(out, std::mem::take(&mut strokes), prev, MARKER_STROKE);
        }
        stroke_colour = Some(colour);
        strokes.extend(segs);
    }
    if let Some(c) = stroke_colour {
        stroke(out, strokes, c, MARKER_STROKE);
    }
}

/// Draws a filled symbol `size` points across, centred on (`x`, `y`); returns the lines of one
/// that is stroked instead.
fn symbol(out: &mut Vec<GraphicItem>, (x, y): (f32, f32), symbol: Symbol, size: f32, colour: Rgb) -> Vec<PathSeg> {
    let h = size / 2.0;
    let mut shape = |rect: [f32; 4], kind: ShapeKind| {
        out.push(GraphicItem::Shape { rect, kind, fill: Some(colour), stroke: None, stroke_width: 0.0, alpha: 1.0 });
    };
    let mut lines = Vec::new();
    match symbol {
        Symbol::Circle => shape([x - h, y - h, size, size], ShapeKind::Ellipse),
        Symbol::Square => shape([x - h, y - h, size, size], ShapeKind::Rectangle),
        Symbol::Dot => shape([x - h / 2.0, y - h / 2.0, h, h], ShapeKind::Ellipse),
        Symbol::Dash => shape([x - h, y - size / 6.0, size, size / 3.0], ShapeKind::Rectangle),
        Symbol::Diamond => fill(
            out,
            vec![PathSeg::Move(x, y - h), PathSeg::Line(x + h, y), PathSeg::Line(x, y + h), PathSeg::Line(x - h, y), PathSeg::Close],
            colour,
        ),
        Symbol::Triangle => {
            fill(out, vec![PathSeg::Move(x, y - h), PathSeg::Line(x + h, y + h), PathSeg::Line(x - h, y + h), PathSeg::Close], colour)
        }
        Symbol::X | Symbol::Plus | Symbol::Star => {
            if symbol != Symbol::Plus {
                lines.extend(seg(x - h, y - h, x + h, y + h));
                lines.extend(seg(x - h, y + h, x + h, y - h));
            }
            if symbol != Symbol::X {
                lines.extend(seg(x - h, y, x + h, y));
                lines.extend(seg(x, y - h, x, y + h));
            }
        }
    }
    lines
}

/// A legend's key at `x`, on the line `y`: a box, or the line and the marker the series is drawn
/// with.
pub(super) fn draw_key(out: &mut Vec<GraphicItem>, x: f32, y: f32, e: &Entry) {
    let mut bar = |w: f32, h: f32| {
        let rect = [x, y - h / 2.0, w, h];
        out.push(GraphicItem::Shape { rect, kind: ShapeKind::Rectangle, fill: Some(e.colour), stroke: None, stroke_width: 0.0, alpha: 1.0 });
    };
    match e.key {
        Key::Box => bar(SWATCH, SWATCH),
        Key::Line { width, .. } if width > 0.0 => bar(LINE_KEY, width.min(SWATCH)),
        Key::Line { .. } => {}
    }
    if let Key::Line { mark: Some((sym, size, colour)), .. } = e.key {
        let lines = symbol(out, (x + LINE_KEY / 2.0, y), sym, size.min(9.0), colour);
        stroke(out, lines, colour, MARKER_STROKE);
    }
}

/// A polyline through `pts`, a smooth curve (Catmull-Rom pieces) when `smooth` and there are at
/// least three points in a row; gaps (`None`) end a run.
fn curve(pts: impl Iterator<Item = Option<(f32, f32)>>, smooth: bool) -> Vec<PathSeg> {
    if !smooth {
        return runs(pts);
    }
    let pts: Vec<Option<(f32, f32)>> = pts.collect();
    let mut segs = Vec::new();
    let mut i = 0;
    while i < pts.len() {
        let Some(first) = pts[i] else {
            i += 1;
            continue;
        };
        // Collect one run of points.
        let mut run = vec![first];
        while let Some(p) = pts.get(i + 1).copied().flatten() {
            run.push(p);
            i += 1;
        }
        i += 1;
        if run.len() < 3 {
            segs.extend(runs(run.into_iter().map(Some)));
            continue;
        }
        segs.push(PathSeg::Move(run[0].0, run[0].1));
        segs.extend((0..run.len() - 1).map(|k| catmull_rom(&run, k)));
    }
    segs
}

/// The piece of a smooth curve through `run` from point `k` to point `k + 1`: Catmull-Rom, the
/// tangent at a point running from the point before it to the point after it (ends mirror their
/// own tangent).
fn catmull_rom(run: &[(f32, f32)], k: usize) -> PathSeg {
    let p0 = run[k.max(1) - 1];
    let p1 = run[k];
    let p2 = run[k + 1];
    let p3 = run.get(k + 2).copied().unwrap_or(p2);
    let c1 = (p1.0 + (p2.0 - p0.0) / 6.0, p1.1 + (p2.1 - p0.1) / 6.0);
    let c2 = (p2.0 - (p3.0 - p1.0) / 6.0, p2.1 - (p3.1 - p1.1) / 6.0);
    PathSeg::Cubic(c1.0, c1.1, c2.0, c2.1, p2.0, p2.1)
}

/// [`curve`] with `smooth` set, cut into one path per piece, each with the index of the point it
/// ends at, so a series that varies colours by point can draw each piece in its own colour. The
/// pieces are the same curves the single path draws; a run of two points is a straight segment.
fn smooth_pieces(pts: &[Option<(f32, f32)>]) -> Vec<(usize, Vec<PathSeg>)> {
    let mut out = Vec::new();
    let mut i = 0;
    while i < pts.len() {
        if pts[i].is_none() {
            i += 1;
            continue;
        }
        let start = i;
        while pts.get(i + 1).copied().flatten().is_some() {
            i += 1;
        }
        let run: Vec<(f32, f32)> = pts[start..=i].iter().flatten().copied().collect();
        for k in 0..run.len() - 1 {
            let (p1, p2) = (run[k], run[k + 1]);
            let to = if run.len() >= 3 { catmull_rom(&run, k) } else { PathSeg::Line(p2.0, p2.1) };
            out.push((start + k + 1, vec![PathSeg::Move(p1.0, p1.1), to]));
        }
        i += 1;
    }
    out
}

fn areas(out: &mut Vec<GraphicItem>, c: &Chart, g: &Frame, labels: &mut Vec<DataLabel>) {
    let mut base = vec![0.0f64; g.n];
    for (j, s) in c.series.iter().enumerate().filter(|(_, s)| has_values(s)) {
        let vals = (0..g.n).map(|i| s.values.get(i).copied().flatten().unwrap_or(0.0));
        let top: Vec<f64> = base.iter().zip(vals).map(|(b, v)| b + v).collect();
        let mut segs = Vec::with_capacity(2 * g.n + 1);
        for (i, t) in top.iter().enumerate() {
            let (x, y) = (g.cat_x(i), g.val(*t));
            segs.push(if i == 0 { PathSeg::Move(x, y) } else { PathSeg::Line(x, y) });
        }
        for (i, b) in base.iter().enumerate().rev() {
            segs.push(PathSeg::Line(g.cat_x(i), g.val(*b)));
        }
        segs.push(PathSeg::Close);
        if !s.no_fill {
            fill(out, segs, c.series_colour(j));
        }
        for (i, (t, b)) in top.iter().zip(&base).enumerate() {
            push_label(labels, c, j, i, |_| (g.cat_x(i), g.val((t + b) / 2.0), LabelPos::Center, 0.0));
        }
        if c.stacked() {
            base = top;
        }
    }
}

/// Scatter series as lines, and as small markers when the series asks for them.
fn draw_scatter(out: &mut Vec<GraphicItem>, c: &Chart, g: &Frame, labels: &mut Vec<DataLabel>) {
    for (j, s) in c.series.iter().enumerate() {
        let pts: Vec<Option<(f32, f32)>> =
            s.xs.iter()
                .zip(&s.values)
                .map(|(x, y)| match (x, y) {
                    (Some(x), Some(y)) => Some((g.scat_x(*x), g.val(*y))),
                    _ => None,
                })
                .collect();
        for (i, p) in pts.iter().enumerate() {
            if let Some((x, y)) = p {
                push_label(labels, c, j, i, |pos| (*x, *y, point_side(pos), marker_half(s, c.draws_markers(j)) + 2.0));
            }
        }
        if s.line {
            series_line(out, c, j, &pts);
        }
        if c.draws_markers(j) {
            markers(out, &pts, |i| c.marker_colour(j, i), s);
        }
    }
}

/// How far inside the chart's edge Word measures a bubble chart's size from, points.
const BUBBLE_INSET: f32 = 5.0;
/// How many plot areas a chart's bubbles may cover, all told.
pub(super) const BUBBLE_COVER: f32 = 256.0;
/// How many corners a chart's cut bubbles may have, all told.
const MAX_CUT_CORNERS: usize = 200_000;
/// Width of a bubble's outline, points: Word draws it this thin whatever the line's `w` (measured
/// in its PDF export with 1.5 and 3 pt lines).
const BUBBLE_OUTLINE: f32 = 0.25;

/// A bubble to draw: point `i` of series `j`, centred on (`x`, `y`) in axis units, of size `v`
/// and `d` points across.
pub(super) struct Bubble {
    j: usize,
    i: usize,
    x: f64,
    y: f64,
    v: f64,
    d: f32,
}

/// The bubbles of `c` in drawing order, sized as Word sizes bubbles (measured in Word for
/// Microsoft 365). The largest size of the chart gets a diameter of `L * 3s / (3s + 1000)`, where
/// `L` is the short side of the room the title and legend leave (the chart less 5 pt a side when
/// it has neither, `area` being [`PAD`] inside its edge) and `s` is the `c:bubbleScale`. Other
/// bubbles scale from the largest by area, or by width with `c:sizeRepresents="w"`. A size of 0
/// isn't drawn, nor a negative one unless `c:showNegBubbles` is on (then at its magnitude). Points
/// without a size, an x or a y are skipped, and don't count towards the largest (Word, measured
/// with a size-64 point missing its x or its y). A series with no `c:bubbleSize` at all sizes every
/// point 1 (not checked against Word); one whose `c:bubbleSize` has no cached values draws none.
fn bubble_list(c: &Chart, area: Rect) -> Vec<Bubble> {
    let Some(opts) = c.bubble else { return Vec::new() };
    let size = |s: &Series, i: usize| s.sizes.as_ref().map_or(Some(1.0), |v| v.get(i).copied().flatten());
    let shown = |v: f64| v > 0.0 || (opts.negative && v < 0.0);
    let mut out = Vec::new();
    for (j, s) in c.series.iter().enumerate() {
        for (i, (x, y)) in s.xs.iter().zip(&s.values).enumerate() {
            if let (Some(x), Some(y), Some(v)) = (*x, *y, size(s, i))
                && x.is_finite()
                && y.is_finite()
                && v.is_finite()
                && shown(v)
            {
                out.push(Bubble { j, i, x, y, v, d: 0.0 });
            }
        }
    }
    let largest = out.iter().map(|b| b.v.abs()).fold(0.0, f64::max);
    let side = f64::from((area.w.min(area.h) + 2.0 * (PAD - BUBBLE_INSET)).max(0.0));
    let d_max = side * 3.0 * opts.scale / (3.0 * opts.scale + 1000.0);
    if !(largest > 0.0 && largest.is_finite() && d_max > 0.0 && d_max.is_finite()) {
        return Vec::new();
    }
    for b in &mut out {
        let share = b.v.abs() / largest;
        b.d = (d_max * if opts.by_width { share } else { share.sqrt() }) as f32;
    }
    out.retain(|b| b.d.is_finite() && b.d > 0.0);
    out
}

/// Bubble series: a circle per point in [`bubble_list`], centred on its x and y.
///
/// Word keeps bubbles inside the plot area: automatic axes leave room for them (see
/// [`Axes::fitting`]), a bubble crossing an end the file fixes is cut at the plot's edge, and a
/// point outside a fixed range isn't drawn (all measured in Word's PDF export). A cut bubble is a
/// path, not an ellipse. Drawing stops once the bubbles cover [`BUBBLE_COVER`] plot areas, which
/// bounds the overdraw of a hostile file (100,000 points, each up to half the chart's short side),
/// and bubbles stop being cut after [`MAX_CUT_CORNERS`].
///
/// A bubble is outlined when its point or series has a visible line. A negative bubble is drawn
/// inverted, as Office always does (MS-OI29500 §21.2.2.86, whatever `c:invertIfNegative` says):
/// white, outlined in its line colour or else black.
fn draw_bubbles(out: &mut Vec<GraphicItem>, c: &Chart, g: &Frame, bubbles: &[Bubble], labels: &mut Vec<DataLabel>) {
    let Some(xs) = g.xs else { return };
    let plot = g.plot;
    let budget = f64::from(BUBBLE_COVER) * f64::from(plot.w) * f64::from(plot.h);
    let (mut covered, mut corners) = (0.0, 0);
    for b in bubbles {
        if b.x < xs.lo || b.x > xs.hi || b.y < g.vs.lo || b.y > g.vs.hi {
            continue;
        }
        let Some(s) = c.series.get(b.j) else { continue };
        let (cx, cy, d) = (g.scat_x(b.x), g.val(b.y), b.d);
        let line = s.outlines.get(b.i).copied().flatten();
        // A point's own fill or `a:noFill` wins; else a series with `a:noFill` leaves it hollow.
        let filled = match s.points.get(b.i) {
            Some(p) if p.fill.is_some() => true,
            Some(p) if p.no_fill => false,
            _ => !s.no_fill,
        };
        let (fill, stroke) =
            if b.v < 0.0 { (Some(Rgb::WHITE), Some(line.unwrap_or(Rgb::BLACK))) } else { (filled.then(|| c.point_colour(b.j, b.i)), line) };
        // Only a bubble that paints something counts against the budget; an empty one may
        // still have a label.
        let paints = fill.is_some() || stroke.is_some();
        if paints {
            covered += std::f64::consts::FRAC_PI_4 * f64::from(b.d) * f64::from(b.d);
            if covered > budget {
                break;
            }
        }
        let r = d / 2.0;
        let whole = cx - r >= plot.x && cy - r >= plot.y && cx + r <= plot.right() && cy + r <= plot.bottom();
        if paints && whole {
            let stroke_width = if stroke.is_some() { BUBBLE_OUTLINE } else { 0.0 };
            out.push(GraphicItem::Shape { rect: [cx - r, cy - r, d, d], kind: ShapeKind::Ellipse, fill, stroke, stroke_width, alpha: 1.0 });
        } else if paints {
            let ring = circle(cx, cy, r);
            corners += ring.len();
            if corners > MAX_CUT_CORNERS {
                continue;
            }
            let cut = clip_polygon(&ring, plot);
            if cut.len() < 3 {
                continue;
            }
            if let Some(fill) = fill {
                fill_poly(out, &cut, fill);
            }
            if let Some(col) = stroke {
                super::canvas::stroke(out, clip_ring(&ring, plot), col, BUBBLE_OUTLINE);
            }
        }
        if let Some((mut lines, l)) = label_of(c, b.j, b.i, None) {
            // At the bubble's edge on the side `c:dLblPos` names (right when it names none, as Word
            // places them), or its centre. For a bubble the plot cuts, the whole label is kept
            // inside the plot: cut short to the plot's width, and left out when the plot can't
            // hold it.
            let pos = point_side(l.pos);
            let (mut x, mut y) = match pos {
                LabelPos::Above => (cx, cy - r),
                LabelPos::Below => (cx, cy + r),
                LabelPos::Left => (cx - r, cy),
                LabelPos::Center => (cx, cy),
                _ => (cx + r, cy),
            };
            if !whole {
                // How far the label reaches left, right, up and down from (x, y), as
                // `draw_data_labels` places it.
                for t in &mut lines {
                    *t = l.style.clip(t, plot.w - 4.0);
                }
                let (w, lh) = (l.style.widest(&lines) + 4.0, l.style.line() * lines.len() as f32);
                if lh > plot.h || w > plot.w {
                    continue;
                }
                let (lf, rt, up, dn) = match pos {
                    LabelPos::Above => (w / 2.0, w / 2.0, lh, 0.0),
                    LabelPos::Below => (w / 2.0, w / 2.0, 0.0, lh),
                    LabelPos::Left => (w, 0.0, lh / 2.0, lh / 2.0),
                    LabelPos::Center => (w / 2.0, w / 2.0, lh / 2.0, lh / 2.0),
                    _ => (0.0, w, lh / 2.0, lh / 2.0),
                };
                x = x.min(plot.right() - rt).max(plot.x + lf);
                y = y.min(plot.bottom() - dn).max(plot.y + up);
            }
            labels.push(DataLabel { x, y, lines, pos, off: 0.0, style: l.style.clone(), ground: l.ground, moved: l.moved });
        }
    }
}

/// A circle as a closed polygon, with enough corners that it strays under 0.1 pt from the circle.
fn circle(cx: f32, cy: f32, r: f32) -> Vec<(f32, f32)> {
    let n = ((r.max(0.0).sqrt() * 8.0).ceil() as usize).clamp(8, 256);
    (0..n)
        .map(|k| {
            let t = k as f32 / n as f32 * std::f32::consts::TAU;
            (cx + r * t.cos(), cy + r * t.sin())
        })
        .collect()
}

/// The part of the convex polygon `poly` inside `rect` (Sutherland-Hodgman).
fn clip_polygon(poly: &[(f32, f32)], rect: Rect) -> Vec<(f32, f32)> {
    // How far a point is inside each edge (negative: outside).
    let edges: [fn((f32, f32), Rect) -> f32; 4] = [|p, r| p.0 - r.x, |p, r| r.right() - p.0, |p, r| p.1 - r.y, |p, r| r.bottom() - p.1];
    let mut pts = poly.to_vec();
    for inside in edges {
        let Some(&last) = pts.last() else { break };
        let mut next = Vec::with_capacity(pts.len() + 4);
        let mut prev = last;
        for &p in &pts {
            let (a, b) = (inside(prev, rect), inside(p, rect));
            if (a >= 0.0) != (b >= 0.0) {
                let t = a / (a - b);
                next.push((prev.0 + t * (p.0 - prev.0), prev.1 + t * (p.1 - prev.1)));
            }
            if b >= 0.0 {
                next.push(p);
            }
            prev = p;
        }
        pts = next;
    }
    pts
}

/// The parts of the closed polygon `ring`'s outline inside `rect`, as open paths.
fn clip_ring(ring: &[(f32, f32)], rect: Rect) -> Vec<PathSeg> {
    let mut segs = Vec::new();
    let mut pen: Option<(f32, f32)> = None;
    for (k, &p) in ring.iter().enumerate() {
        let q = ring.get(k + 1).or(ring.first()).copied().unwrap_or(p);
        let Some((a, b)) = clip_segment(p, q, rect) else {
            pen = None;
            continue;
        };
        if pen != Some(a) {
            segs.push(PathSeg::Move(a.0, a.1));
        }
        segs.push(PathSeg::Line(b.0, b.1));
        pen = Some(b);
    }
    segs
}

/// The part of the segment `p`..`q` inside `rect` (Liang-Barsky), if any.
fn clip_segment(p: (f32, f32), q: (f32, f32), rect: Rect) -> Option<((f32, f32), (f32, f32))> {
    let (dx, dy) = (q.0 - p.0, q.1 - p.1);
    let (mut t0, mut t1) = (0.0f32, 1.0f32);
    for (den, num) in [(-dx, p.0 - rect.x), (dx, rect.right() - p.0), (-dy, p.1 - rect.y), (dy, rect.bottom() - p.1)] {
        if den == 0.0 {
            if num < 0.0 {
                return None;
            }
            continue;
        }
        let t = num / den;
        if den < 0.0 {
            t0 = t0.max(t);
        } else {
            t1 = t1.min(t);
        }
    }
    (t0 <= t1).then_some(((p.0 + t0 * dx, p.1 + t0 * dy), (p.0 + t1 * dx, p.1 + t1 * dy)))
}

/// A filled polygon.
fn fill_poly(out: &mut Vec<GraphicItem>, pts: &[(f32, f32)], color: Rgb) {
    let mut segs: Vec<PathSeg> = pts.iter().enumerate().map(|(k, &(x, y))| if k == 0 { PathSeg::Move(x, y) } else { PathSeg::Line(x, y) }).collect();
    segs.push(PathSeg::Close);
    fill(out, segs, color);
}
