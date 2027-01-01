//! What a chart part says about its texts and where it puts them: text properties (`c:txPr`,
//! `c:rich`), hand-made layouts (`c:manualLayout`), titles and data labels.

use std::collections::BTreeMap;

use super::canvas::Rect;
use super::model::LabelPos;
use super::parse::truthy;
use super::{El, FONT, LINE, Rgb, TITLE_SIZE, fill_colour, int, measure, slot};

/// Most data labels of one series that may differ from the others.
const MAX_OWN_LABELS: usize = 1000;
/// Most lines a title's own text keeps.
const MAX_TITLE_LINES: usize = 8;

/// How a text of the chart is drawn.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Style {
    pub(super) size: f32,
    pub(super) color: Rgb,
    pub(super) bold: bool,
    pub(super) font: Option<String>,
    /// `a:bodyPr/@rot`, degrees clockwise, when the file gives one.
    pub(super) rot: Option<f32>,
}

impl Style {
    /// The chart's own `c:txPr` over Word's 10 pt in the theme's text colour.
    pub(super) fn base(space: &El, theme: &[Rgb]) -> Style {
        Style { size: FONT, color: slot(theme, 0), bold: false, font: None, rot: None }.with(space.child("c:txPr"), theme)
    }

    /// A chart's title: 18 pt bold, or a fifth larger than the size the chart sets for its text.
    pub(super) fn title(&self, space: &El) -> Style {
        let own = space.child("c:txPr").and_then(|t| t.find("a:defRPr")).is_some_and(|d| d.attr("sz").is_some());
        Style { size: if own { self.size * 1.2 } else { TITLE_SIZE }, bold: true, ..self.clone() }
    }

    /// The default text, black.
    pub(super) fn plain() -> Style {
        Style { size: FONT, color: Rgb::BLACK, bold: false, font: None, rot: None }
    }

    pub(super) fn bold(&self) -> Style {
        Style { bold: true, ..self.clone() }
    }

    /// This style with what a `c:txPr` (or `c:rich`) states over it.
    pub(super) fn with(&self, tx: Option<&El>, theme: &[Rgb]) -> Style {
        let Some(tx) = tx else { return self.clone() };
        let mut s = self.clone();
        if let Some(r) = tx.child("a:bodyPr").and_then(|b| b.attr("rot")).and_then(|v| v.trim().parse::<i64>().ok()) {
            // (-1000 degrees stands for "automatic".)
            s.rot = (r != -60_000_000).then(|| (r as f64 / 60_000.0).clamp(-360.0, 360.0) as f32);
        }
        match tx.child("a:p").and_then(|p| p.child("a:pPr")).and_then(|p| p.child("a:defRPr")) {
            Some(d) => s.run(d, theme),
            None => s,
        }
    }

    /// This style with a run's properties (`a:rPr`, `a:defRPr`) over it.
    pub(super) fn run(&self, r: &El, theme: &[Rgb]) -> Style {
        let mut s = self.clone();
        if let Some(v) = r.attr("sz").and_then(int) {
            s.size = (v as f32 / 100.0).clamp(4.0, 72.0);
        }
        if let Some(b) = r.attr("b") {
            s.bold = truthy(b);
        }
        if let Some(c) = fill_colour(r, theme) {
            s.color = c;
        }
        // (`+mn-lt` and `+mj-lt` name the theme's fonts: the default.)
        if let Some(f) = r.child("a:latin").and_then(|f| f.attr("typeface")).map(str::trim).filter(|f| !f.is_empty()) {
            s.font = (!f.starts_with('+')).then(|| f.chars().take(64).collect());
        }
        s
    }

    /// Height of a line.
    pub(super) fn line(&self) -> f32 {
        self.size * LINE
    }

    /// Estimated width of `t`, points: the chart is laid out before its text is shaped.
    pub(super) fn width(&self, t: &str) -> f32 {
        let face = match self.font.as_deref() {
            None => 0.92,
            Some(f) if ["Calibri", "Carlito", "Times", "Garamond", "Gill"].iter().any(|n| f.starts_with(n)) => 0.92,
            Some(f) if f.contains("Narrow") || f.contains("Condensed") => 0.82,
            Some(f) if f.starts_with("Verdana") => 1.15,
            Some(_) => 1.0,
        };
        t.chars().map(char_em).sum::<f32>() * self.size * face * if self.bold { 1.07 } else { 1.0 }
    }

    /// `t`, cut short with an ellipsis to fit `width`.
    pub(super) fn clip(&self, t: &str, width: f32) -> String {
        if self.width(t) <= width {
            return t.to_string();
        }
        let mut out = String::new();
        let mut used = self.width("…");
        for c in t.chars() {
            used += self.width(c.encode_utf8(&mut [0; 4]));
            if used > width {
                break;
            }
            out.push(c);
        }
        out.push('…');
        out
    }

    /// The widest of `items`.
    pub(super) fn widest(&self, items: &[String]) -> f32 {
        items.iter().map(|s| self.width(s)).fold(0.0, f32::max)
    }

    /// The words of `t` in at most `most` lines of `width` (a wider word keeps its own line).
    pub(super) fn wrap(&self, t: &str, width: f32, most: usize) -> Vec<String> {
        let mut lines: Vec<String> = Vec::new();
        let mut cur = String::new();
        for word in t.split_whitespace() {
            let joined = if cur.is_empty() { word.to_string() } else { format!("{cur} {word}") };
            if cur.is_empty() || self.width(&joined) <= width {
                cur = joined;
            } else {
                lines.push(std::mem::replace(&mut cur, word.to_string()));
            }
        }
        if !cur.is_empty() || lines.is_empty() {
            lines.push(cur);
        }
        lines.truncate(most);
        lines
    }
}

/// How wide a character is in a plain sans serif face, em.
fn char_em(c: char) -> f32 {
    match c {
        'i' | 'j' | 'l' | '\'' | '|' => 0.22,
        ' ' | 'f' | 't' | 'I' | '.' | ',' | ':' | ';' | '!' | '/' | '\\' | '[' | ']' => 0.28,
        'r' | '(' | ')' | '-' | '`' => 0.33,
        'c' | 'k' | 's' | 'v' | 'x' | 'y' | 'z' | 'J' => 0.5,
        'm' | 'M' => 0.83,
        'W' | '@' => 0.95,
        'w' | 'C' | 'D' | 'H' | 'N' | 'R' | 'U' => 0.72,
        'G' | 'O' | 'Q' => 0.78,
        '%' => 0.89,
        'A' | 'B' | 'E' | 'K' | 'P' | 'S' | 'V' | 'X' | 'Y' | '&' => 0.67,
        'F' | 'L' | 'T' | 'Z' => 0.6,
        '\u{0300}'..='\u{036F}' => 0.0,
        '\u{1100}'..='\u{11FF}' | '\u{2E80}'..='\u{9FFF}' | '\u{AC00}'..='\u{D7FF}' | '\u{F900}'..='\u{FAFF}' | '\u{FF00}'..='\u{FF60}' => 1.0,
        _ => 0.56,
    }
}

/// The fill and outline behind a text or legend (`c:spPr`).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct Ground {
    pub(super) fill: Option<Rgb>,
    pub(super) stroke: Option<Rgb>,
    pub(super) width: f32,
}

impl Ground {
    pub(super) fn of(sp: Option<&El>, theme: &[Rgb]) -> Ground {
        let Some(sp) = sp else { return Ground::default() };
        let ln = sp.child("a:ln");
        Ground {
            fill: fill_colour(sp, theme),
            stroke: ln.and_then(|l| fill_colour(l, theme)),
            width: ln.and_then(|l| l.attr("w")).and_then(|v| measure(v, 12_700.0)).unwrap_or(0.75).clamp(0.0, 20.0),
        }
    }
}

/// Where the file puts a part of the chart (`c:layout/c:manualLayout`), as shares of the chart.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct Layout {
    pub(super) x: f32,
    pub(super) y: f32,
    pub(super) w: Option<f32>,
    pub(super) h: Option<f32>,
    /// The plot area's box is the plot itself, its axis labels outside it.
    pub(super) inner: bool,
}

impl Layout {
    /// The layout of `e` when it gives a place on the chart (`edge`); one that only moves it from
    /// its automatic place is left there.
    pub(super) fn of(e: &El) -> Option<Layout> {
        let m = e.child("c:layout")?.child("c:manualLayout")?;
        let mode = |n: &str| m.child(n).and_then(|c| c.attr("val")) == Some("edge");
        let num = |n: &str| share(m, n);
        if !(mode("c:xMode") && mode("c:yMode")) {
            return None;
        }
        let (x, y) = (num("c:x")?, num("c:y")?);
        let end = |v: Option<f32>, start: f32, edge: bool| v.map(|v| if edge { v - start } else { v }).filter(|v| *v > 0.0);
        Some(Layout {
            x,
            y,
            w: end(num("c:w"), x, mode("c:wMode")),
            h: end(num("c:h"), y, mode("c:hMode")),
            inner: m.child("c:layoutTarget").and_then(|c| c.attr("val")) == Some("inner"),
        })
    }

    /// Its box on a chart of `w` x `h` points, when it has a size, inside the chart.
    pub(super) fn rect(&self, w: f32, h: f32) -> Option<Rect> {
        let (x, y) = (self.x.clamp(0.0, 1.0) * w, self.y.clamp(0.0, 1.0) * h);
        let r = Rect { x, y, w: (self.w? * w).min(w - x), h: (self.h? * h).min(h - y) };
        (r.w >= 1.0 && r.h >= 1.0).then_some(r)
    }
}

/// A `c:x`-style share of the chart, within a sane range.
fn share(m: &El, n: &str) -> Option<f32> {
    m.child(n)?.attr("val")?.trim().parse::<f32>().ok().filter(|v| v.is_finite()).map(|v| v.clamp(-2.0, 2.0))
}

/// The title of a chart or an axis.
#[derive(Clone, Debug)]
pub(super) struct Title {
    /// Its paragraphs, each in the style of its first run.
    pub(super) lines: Vec<(String, Style)>,
    pub(super) ground: Ground,
    pub(super) layout: Option<Layout>,
    /// It is drawn over the plot, which leaves it no room.
    pub(super) overlay: bool,
}

impl Title {
    /// A `c:title`, in `style` where it states nothing; with the text `auto` when it has none.
    pub(super) fn parse(t: &El, style: &Style, auto: Option<String>, theme: &[Rgb]) -> Option<Title> {
        let style = style.with(t.child("c:txPr"), theme);
        let mut lines = Vec::new();
        if let Some(rich) = t.child("c:tx").and_then(|x| x.child("c:rich")) {
            let style = style.with(Some(rich), theme);
            for p in rich.children("a:p").take(MAX_TITLE_LINES) {
                let own = p.child("a:pPr").and_then(|p| p.child("a:defRPr")).map_or_else(|| style.clone(), |d| style.run(d, theme));
                let mut line = String::new();
                let mut look = None;
                for r in p.els() {
                    match r.name.as_str() {
                        "a:r" | "a:fld" => {
                            let text = r.child("a:t").map(|t| t.text()).unwrap_or_default();
                            if !text.trim().is_empty() && look.is_none() {
                                look = Some(r.child("a:rPr").map_or_else(|| own.clone(), |r| own.run(r, theme)));
                            }
                            line.push_str(&text);
                        }
                        "a:br" => lines.push((super::plot::label(std::mem::take(&mut line).trim()), look.clone().unwrap_or_else(|| own.clone()))),
                        _ => {}
                    }
                }
                lines.push((super::plot::label(line.trim()), look.unwrap_or(own)));
            }
        } else if let Some(v) = t.child("c:tx").and_then(|x| x.find("c:v")) {
            lines.push((super::plot::label(v.text().trim()), style.clone()));
        }
        lines.truncate(MAX_TITLE_LINES);
        if lines.iter().all(|(l, _)| l.is_empty()) {
            lines = vec![(auto?, style)];
        }
        // Empty lines at the end only take room.
        while lines.last().is_some_and(|(l, _)| l.is_empty()) {
            lines.pop();
        }
        Some(Title {
            lines,
            ground: Ground::of(t.child("c:spPr"), theme),
            layout: Layout::of(t),
            overlay: t.child("c:overlay").is_some_and(|o| o.attr("val").is_none_or(truthy)),
        })
    }

    /// Its paragraphs in lines of at most `width`.
    pub(super) fn wrapped(&self, width: f32) -> Vec<(String, &Style)> {
        self.lines.iter().flat_map(|(l, s)| s.wrap(l, width, 4).into_iter().map(move |l| (l, s))).collect()
    }
}

/// What the data labels of a series (`c:dLbls`) or of one point (`c:dLbl`) show, and how.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Labels {
    pub(super) value: bool,
    pub(super) percent: bool,
    pub(super) category: bool,
    pub(super) series: bool,
    pub(super) separator: Option<String>,
    pub(super) pos: Option<LabelPos>,
    /// Number format: `None` when not given, `Some(None)` when linked to the source.
    pub(super) fmt: Option<Option<String>>,
    pub(super) style: Style,
    pub(super) ground: Ground,
    /// Text typed over the label, and how far it was dragged from its place (shares of the chart).
    pub(super) text: Option<String>,
    pub(super) moved: (f32, f32),
    pub(super) own: BTreeMap<usize, Labels>,
}

impl Labels {
    pub(super) fn none(style: &Style) -> Labels {
        Labels {
            value: false,
            percent: false,
            category: false,
            series: false,
            separator: None,
            pos: None,
            fmt: None,
            style: style.clone(),
            ground: Ground::default(),
            text: None,
            moved: (0.0, 0.0),
            own: BTreeMap::new(),
        }
    }

    pub(super) fn shows(&self) -> bool {
        self.value || self.percent || self.category || self.series || self.text.is_some()
    }

    /// These labels with a `c:dLbls` over them.
    pub(super) fn with(&self, d: Option<&El>, theme: &[Rgb]) -> Labels {
        let Some(d) = d else { return self.clone() };
        let mut l = self.group(d, theme);
        for p in d.children("c:dLbl").take(MAX_OWN_LABELS) {
            let Some(i) = p.child("c:idx").and_then(|e| e.attr("val")).and_then(int).and_then(|i| usize::try_from(i).ok()) else { continue };
            let mut own = l.group(p, theme);
            own.own.clear();
            if let Some(rich) = p.child("c:tx").and_then(|t| t.child("c:rich")) {
                own.style = own.style.with(Some(rich), theme);
                if let Some(r) = rich.child("a:p").and_then(|p| p.child("a:r")).and_then(|r| r.child("a:rPr")) {
                    own.style = own.style.run(r, theme);
                }
                let lines: Vec<String> = rich
                    .children("a:p")
                    .map(|p| {
                        p.els().filter(|r| matches!(r.name.as_str(), "a:r" | "a:fld")).filter_map(|r| r.child("a:t")).map(|t| t.text()).collect()
                    })
                    .collect();
                own.text = Some(lines.iter().map(|l| super::plot::label(l.trim())).collect::<Vec<_>>().join("\n").trim().to_string())
                    .filter(|t| !t.is_empty());
            }
            if let Some(m) = p.child("c:layout").and_then(|l| l.child("c:manualLayout")) {
                own.moved = (share(m, "c:x").unwrap_or(0.0), share(m, "c:y").unwrap_or(0.0));
            }
            l.own.insert(i, own);
        }
        l
    }

    /// What `d` itself says over these labels: a deleted group shows nothing.
    fn group(&self, d: &El, theme: &[Rgb]) -> Labels {
        let mut l = self.clone();
        let flag = |n: &str| d.child(n).map(|v| v.attr("val").is_none_or(truthy));
        if flag("c:delete") == Some(true) {
            (l.value, l.percent, l.category, l.series) = (false, false, false, false);
            return l;
        }
        l.value = flag("c:showVal").unwrap_or(l.value);
        l.percent = flag("c:showPercent").unwrap_or(l.percent);
        l.category = flag("c:showCatName").unwrap_or(l.category);
        l.series = flag("c:showSerName").unwrap_or(l.series);
        if let Some(s) = d.child("c:separator") {
            l.separator = Some(s.text().chars().take(8).collect());
        }
        l.pos = d.child("c:dLblPos").and_then(|p| p.attr("val")).and_then(LabelPos::parse).or(l.pos);
        if let Some(f) = d.child("c:numFmt") {
            l.fmt = if f.attr("sourceLinked").is_some_and(truthy) {
                Some(None)
            } else {
                f.attr("formatCode").filter(|f| f.chars().count() <= craft_wordmodel::chart::MAX_FMT).map(|f| Some(f.to_string())).or(l.fmt)
            };
        }
        l.style = l.style.with(d.child("c:txPr"), theme);
        if let Some(sp) = d.child("c:spPr") {
            l.ground = Ground::of(Some(sp), theme);
        }
        l
    }

    /// The label of point `i`: its own, else the series'.
    pub(super) fn of(&self, i: usize) -> &Labels {
        self.own.get(&i).unwrap_or(self)
    }
}
