//! Freeform shapes (DrawingML custom geometry, `a:custGeom`; legacy VML paths) and ink strokes
//! drawn with them.

use craft_wordmodel::freeform::{FreePath, Freeform, InkTool, MAX_PATHS, MAX_POINTS};

use crate::units::int;
use crate::xml::El;

/// Straight pieces a Bézier curve is flattened into.
const CURVE_STEPS: usize = 8;
/// Largest path coordinate kept, in EMUs.
const MAX_EMU: f64 = 1.0e12;

/// How a shape's geometry is painted, as far as its paths need to know.
#[derive(Clone, Copy)]
pub struct Painted {
    pub outline: bool,
    pub fill: bool,
}

/// The paths of the custom geometry in `sppr` (`wps:spPr`), read by `craft-drawingml` (guides,
/// arcs as Bézier curves), mapped onto a `w` × `h` shape (points): each path in its own
/// coordinate space (EMUs of the shape's size when it gives none). Curves are flattened. `None`
/// when there is no `a:custGeom` or it has no points.
pub fn cust_geom(sppr: &El, w: f32, h: f32, painted: Painted) -> Option<Freeform> {
    let cg = sppr.child("a:custGeom")?;
    let (w_emu, h_emu) = (w as f64 * 12_700.0, h as f64 * 12_700.0);
    let mut paths = Vec::new();
    for p in craft_drawingml::custgeom::read_cust_geom(&crate::xml::to_craft(cg), w_emu, h_emu).into_iter().take(MAX_PATHS) {
        // Subpaths count too: stop once the shape has as many paths as it may keep.
        if paths.len() >= MAX_PATHS {
            break;
        }
        let (pw, ph) = (if p.w > 0.0 { p.w } else { w_emu }, if p.h > 0.0 { p.h } else { h_emu });
        let sx = if pw > 0.0 { w as f64 / pw } else { 1.0 / 12_700.0 };
        let sy = if ph > 0.0 { h as f64 / ph } else { 1.0 / 12_700.0 };
        let fill = p.fill != craft_drawingml::preset::FillMode::None;
        add_path(&mut paths, &p.d, (sx, sy), Painted { outline: p.stroke, fill }, painted);
    }
    let f = Freeform { w, h, paths, alpha: 1.0, ink: None, order: None }.sanitized();
    (!f.paths.is_empty()).then_some(f)
}

/// The geometry of the DrawingML preset `prst` (ECMA-376 Part 1 §20.1.10.56) on a `w` × `h`
/// shape (points), with the adjust values `adj` its file gives (the preset's own for the rest),
/// and how far in from each side it keeps its text (see `TextBody::area`). `None` for a name that
/// isn't a preset's.
pub fn preset_geom(prst: &str, adj: &[Option<i64>], w: f32, h: f32, painted: Painted) -> Option<(Freeform, [u32; 4])> {
    let defaults = craft_drawingml::preset::adjust_defaults(prst);
    let adj: Vec<f64> = (0..defaults.len().max(adj.len()))
        .map(|i| adj.get(i).copied().flatten().map(|v| v as f64).or_else(|| defaults.get(i).copied()).unwrap_or(0.0))
        .collect();
    let (dw, dh) = (w as f64, h as f64);
    let g = craft_drawingml::preset::build(prst, dw, dh, &adj)?;
    let mut paths = Vec::new();
    for p in g.paths.iter().take(MAX_PATHS) {
        let d = craft_drawingml::custgeom::CustomPath::from_bez(&p.path, dw, dh, true).d;
        let fill = p.fill != craft_drawingml::preset::FillMode::None;
        add_path(&mut paths, &d, (1.0, 1.0), Painted { outline: p.stroke, fill }, painted);
    }
    let f = Freeform { w, h, paths, alpha: 1.0, ink: None, order: None }.sanitized();
    let part = |v: f64, of: f64| if of > 0.0 { (v / of * 100_000.0).round().clamp(0.0, 100_000.0) as u32 } else { 0 };
    let r = g.text_rect;
    let area = [part(r.x0, dw), part(r.y0, dh), part(dw - r.x1, dw), part(dh - r.y1, dh)];
    // Too narrow to hold text (a thin shape, wild adjust values): the text keeps the whole frame.
    let area = if area[0] + area[2] < 95_000 && area[1] + area[3] < 95_000 { area } else { [0; 4] };
    (!f.paths.is_empty()).then_some((f, area))
}

/// The geometry of a shape drawn point by point, on a `w` × `h` frame (points): `paths` as
/// `craft_drawingml::custgeom::parse_path` reads them, in a `space` of its own stretched over the
/// frame, each with what it lets be painted. `None` when they have no points.
pub fn drawn_geom(paths: &[(String, Painted)], space: (f64, f64), w: f32, h: f32, painted: Painted) -> Option<Freeform> {
    let scale = |frame: f32, of: f64| if of > 0.0 { frame as f64 / of } else { 1.0 };
    let by = (scale(w, space.0), scale(h, space.1));
    let mut out = Vec::new();
    for (d, own) in paths {
        if out.len() >= MAX_PATHS {
            break;
        }
        add_path(&mut out, d, by, *own, painted);
    }
    let f = Freeform { w, h, paths: out, alpha: 1.0, ink: None, order: None }.sanitized();
    (!f.paths.is_empty()).then_some(f)
}

/// Add the subpaths of path `d` (as `craft_drawingml::custgeom::parse_path` reads it), scaled by
/// `sx`, `sy`, to a shape painted as `shape` says; `own` is what the path itself allows. They are
/// filled as one figure, in which a subpath inside another is a hole. A subpath left open is
/// filled too, as if closed, but its closing side has no outline.
fn add_path(paths: &mut Vec<FreePath>, d: &str, (sx, sy): (f64, f64), own: Painted, shape: Painted) {
    let scale = |[x, y]: [f64; 2]| -> [f32; 2] { [(x * sx) as f32, (y * sy) as f32] };
    let at = |a: &[f64], i: usize| -> Option<[f64; 2]> { Some([a.get(2 * i)?.clamp(-MAX_EMU, MAX_EMU), a.get(2 * i + 1)?.clamp(-MAX_EMU, MAX_EMU)]) };
    // Each subpath (from a move) becomes a path of its own.
    let mut cur: Vec<[f64; 2]> = Vec::new();
    let mut done: Vec<(Vec<[f64; 2]>, bool)> = Vec::new();
    for (op, args) in craft_drawingml::custgeom::parse_path(d) {
        if cur.len() >= MAX_POINTS || done.len() >= MAX_PATHS {
            break;
        }
        match op {
            'M' => {
                if !cur.is_empty() {
                    done.push((std::mem::take(&mut cur), false));
                }
                cur.extend(at(&args, 0));
            }
            'L' => cur.extend(at(&args, 0)),
            'C' | 'Q' => {
                let n = if op == 'C' { 3 } else { 2 };
                let pts: Vec<[f64; 2]> = (0..n).filter_map(|i| at(&args, i)).collect();
                let Some(&start) = cur.last() else {
                    cur.extend(pts.last());
                    continue;
                };
                let ctrl: Vec<[f64; 2]> = std::iter::once(start).chain(pts).collect();
                for i in 1..=CURVE_STEPS {
                    cur.push(bezier(&ctrl, i as f64 / CURVE_STEPS as f64));
                }
            }
            'Z' if !cur.is_empty() => done.push((std::mem::take(&mut cur), true)),
            _ => {}
        }
    }
    if !cur.is_empty() {
        // A path drawn back to where it started is closed, though it has no `a:close` (#743:
        // Word's cover pages), so it's filled.
        let back = cur.len() > 2 && cur.first() == cur.last();
        done.push((cur, back));
    }
    let mut subs: Vec<(Vec<[f32; 2]>, bool)> =
        done.into_iter().map(|(pts, closed)| (pts.into_iter().take(MAX_POINTS).map(scale).collect(), closed)).collect();
    let (fill, outline) = (own.fill && shape.fill, own.outline && shape.outline);
    // What is filled, as one figure: apart from the outline when a side of it has none.
    if fill && subs.iter().any(|(pts, _)| pts.len() > 2) {
        wind(&mut subs);
        let apart = outline && subs.iter().any(|(_, closed)| !closed);
        let mut joined = false;
        for (pts, _) in subs.iter().filter(|(pts, _)| pts.len() > 2) {
            if paths.len() >= MAX_PATHS {
                return;
            }
            paths.push(FreePath { pts: pts.clone(), closed: true, no_stroke: apart || !own.outline, joined, ..FreePath::default() });
            joined = true;
        }
        if !apart {
            return;
        }
    }
    if own.outline {
        for (pts, closed) in subs.into_iter().take(MAX_PATHS.saturating_sub(paths.len())) {
            // With an outline only: one that may be filled later still is.
            paths.push(FreePath { pts, closed, no_fill: closed && (fill || !own.fill), ..FreePath::default() });
        }
    }
}

/// Most subpaths of one path whose holes are worked out: each is compared with all the others.
const MAX_WOUND: usize = 64;

/// Turn the subpaths of a figure so that a hole in it (one inside an odd number of others) runs
/// the other way around: filled together, it stays empty.
fn wind(subs: &mut [(Vec<[f32; 2]>, bool)]) {
    if subs.len() < 2 || subs.len() > MAX_WOUND {
        return;
    }
    let area = |p: &[[f32; 2]]| -> f64 {
        let next = p.iter().cycle().skip(1);
        p.iter().zip(next).map(|(a, b)| a[0] as f64 * b[1] as f64 - b[0] as f64 * a[1] as f64).sum()
    };
    let inside = |poly: &[[f32; 2]], [x, y]: [f32; 2]| -> bool {
        let next = poly.iter().cycle().skip(1);
        poly.iter().zip(next).filter(|(a, b)| (a[1] > y) != (b[1] > y) && x < (b[0] - a[0]) * (y - a[1]) / (b[1] - a[1]) + a[0]).count() % 2 == 1
    };
    let odd: Vec<bool> = (0..subs.len())
        .map(|i| {
            let Some(at) = subs.get(i).and_then(|(p, _)| p.first()).copied() else { return false };
            subs.iter().enumerate().filter(|(j, (p, _))| *j != i && inside(p, at)).count() % 2 == 1
        })
        .collect();
    for ((pts, _), odd) in subs.iter_mut().zip(odd) {
        if (area(pts) < 0.0) != odd {
            pts.reverse();
        }
    }
}

/// Largest VML path coordinate kept (coordinate-space units).
const MAX_VML: f64 = 1.0e12;
/// Characters of a VML `path` attribute read; the rest is ignored.
const MAX_VML_PATH: usize = 1 << 20;
/// Parameters of a VML path kept, all commands together.
const MAX_VML_PARAMS: usize = MAX_POINTS * 8;

/// A legacy VML freeform (`v:shape` with a `path`, ECMA-376 Part 4 §14.1.2.19).
pub struct VmlPath {
    pub freeform: Freeform,
    /// `nf` in the path: no fill.
    pub no_fill: bool,
    /// `ns` in the path: no outline.
    pub no_stroke: bool,
}

/// The VML path commands that are two letters long.
const VML_TWO: [&str; 11] = ["nf", "ns", "ae", "al", "at", "ar", "wa", "wr", "qx", "qy", "qb"];

/// The VML `path` of a shape, mapped onto its `w` × `h` frame (points) through its `coordsize`
/// (default `1000,1000`) and `coordorigin` (default `0,0`). Commands: `m`/`t` move (absolute /
/// relative), `l`/`r` line, `c`/`v` cubic Bézier (flattened), `x` close, `e` end, `nf`/`ns` no
/// fill / no outline; arcs (`at`, `ar`, `wa`, `wr`) and quadrants (`qx`, `qy`) are drawn straight
/// to their end, `qb` straight to its last point, and ellipses (`ae`, `al`) are skipped. An empty
/// parameter is 0. `None` when the path has no points, or uses formulas (`@n`, from `v:formulas`,
/// which aren't evaluated): such a shape isn't drawn rather than drawn wrong.
pub fn vml_path(path: &str, coordsize: Option<&str>, coordorigin: Option<&str>, w: f32, h: f32) -> Option<VmlPath> {
    if path.contains('@') {
        return None;
    }
    let pair = |v: Option<&str>| -> Option<(f64, f64)> {
        let v = v?;
        let (a, b) = v.split_once(',').unwrap_or((v, ""));
        let n = |s: &str| int(s).map(|i| (i as f64).clamp(-MAX_VML, MAX_VML));
        Some((n(a)?, n(b).unwrap_or(0.0)))
    };
    let size = |v: f64| if v > 0.0 { v } else { 1000.0 };
    let (cw, ch) = pair(coordsize).map_or((1000.0, 1000.0), |(a, b)| (size(a), size(b)));
    let (ox, oy) = pair(coordorigin).unwrap_or((0.0, 0.0));
    let (sx, sy) = (w as f64 / cw, h as f64 / ch);
    let scale = |[x, y]: [f64; 2]| -> [f32; 2] { [((x - ox) * sx) as f32, ((y - oy) * sy) as f32] };

    let mut d = Draw::default();
    let (mut no_fill, mut no_stroke) = (false, false);
    for (cmd, params) in vml_commands(path) {
        if d.full() {
            break;
        }
        let pts: Vec<[f64; 2]> = params.as_chunks::<2>().0.to_vec();
        match cmd.as_str() {
            "m" | "t" => {
                for (i, &p) in pts.iter().enumerate() {
                    let p = if cmd == "t" { d.rel(p) } else { p };
                    if i == 0 {
                        d.move_to(p);
                    } else {
                        d.line_to(p);
                    }
                }
            }
            "l" | "r" | "qx" | "qy" => {
                for &p in &pts {
                    let p = if cmd == "r" { d.rel(p) } else { p };
                    d.line_to(p);
                }
            }
            "c" | "v" => {
                for c in pts.as_chunks::<3>().0 {
                    let start = d.at;
                    let ctrl: Vec<[f64; 2]> = std::iter::once(start).chain(c.iter().map(|&p| if cmd == "v" { d.rel(p) } else { p })).collect();
                    for i in 1..=CURVE_STEPS {
                        d.line_to(bezier(&ctrl, i as f64 / CURVE_STEPS as f64));
                    }
                }
            }
            "qb" => {
                if let Some(&p) = pts.last() {
                    d.line_to(p);
                }
            }
            // Bounding box, then start and end: `at`/`wa` draw a line to the start, `ar`/`wr` move there.
            "at" | "ar" | "wa" | "wr" => {
                for [_, _, s, e] in pts.as_chunks::<4>().0 {
                    if matches!(cmd.as_str(), "ar" | "wr") {
                        d.move_to(*s);
                    } else {
                        d.line_to(*s);
                    }
                    d.line_to(*e);
                }
            }
            "x" => d.end(true),
            "e" => d.end(false),
            "nf" => no_fill = true,
            "ns" => no_stroke = true,
            _ => {}
        }
    }
    d.end(false);
    let paths =
        d.done.into_iter().map(|(pts, closed)| FreePath { pts: pts.into_iter().map(scale).collect(), closed, ..FreePath::default() }).collect();
    let freeform = Freeform { w, h, paths, alpha: 1.0, ink: None, order: None }.sanitized();
    (!freeform.paths.is_empty()).then_some(VmlPath { freeform, no_fill, no_stroke })
}

/// The pen while a VML path is drawn: where it is, where the subpath began, the subpath being
/// drawn and those done (closed or not).
#[derive(Default)]
struct Draw {
    at: [f64; 2],
    start: [f64; 2],
    cur: Vec<[f64; 2]>,
    done: Vec<(Vec<[f64; 2]>, bool)>,
}

impl Draw {
    fn full(&self) -> bool {
        self.done.len() >= MAX_PATHS
    }

    fn rel(&self, [x, y]: [f64; 2]) -> [f64; 2] {
        [(self.at[0] + x).clamp(-MAX_VML, MAX_VML), (self.at[1] + y).clamp(-MAX_VML, MAX_VML)]
    }

    fn move_to(&mut self, p: [f64; 2]) {
        self.end(false);
        self.at = p;
        self.start = p;
        self.cur.push(p);
    }

    fn line_to(&mut self, p: [f64; 2]) {
        if self.cur.is_empty() {
            self.cur.push(self.at);
            self.start = self.at;
        }
        if self.cur.len() < MAX_POINTS {
            self.cur.push(p);
        }
        self.at = p;
    }

    /// Finish the subpath being drawn, closed back to its start or not.
    fn end(&mut self, closed: bool) {
        if !self.cur.is_empty() && !self.full() {
            self.done.push((std::mem::take(&mut self.cur), closed));
        }
        self.cur.clear();
        if closed {
            self.at = self.start;
        }
    }
}

/// The commands of a VML path with their parameters: a command is a letter (or one of
/// [`VML_TWO`]) followed by numbers separated by commas or spaces. An empty parameter (nothing
/// before a comma) is 0, and so is a formula reference (`@n`, not expected here: see
/// [`vml_path`]); fractions are dropped. Anything else is skipped.
fn vml_commands(path: &str) -> Vec<(String, Vec<f64>)> {
    let mut out: Vec<(String, Vec<f64>)> = Vec::new();
    let mut chars = path.chars().take(MAX_VML_PATH).peekable();
    // Whether a number was read since the command or the last comma.
    let mut has_num = true;
    let mut kept = 0usize;
    let mut push = |out: &mut Vec<(String, Vec<f64>)>, v: f64| {
        if kept < MAX_VML_PARAMS
            && let Some((_, p)) = out.last_mut()
        {
            p.push(v);
            kept += 1;
        }
    };
    while let Some(c) = chars.next() {
        if c.is_ascii_alphabetic() {
            // Cap the commands too, so a path of bare letters can't build a million entries.
            if out.len() >= MAX_VML_PARAMS {
                break;
            }
            if !has_num {
                push(&mut out, 0.0);
            }
            has_num = false;
            let lower = c.to_ascii_lowercase();
            let mut cmd = lower.to_string();
            if let Some(&n) = chars.peek() {
                let two: String = [lower, n.to_ascii_lowercase()].iter().collect();
                if VML_TWO.contains(&two.as_str()) {
                    chars.next();
                    cmd = two;
                }
            }
            out.push((cmd, Vec::new()));
        } else if c == ',' {
            if !has_num {
                push(&mut out, 0.0);
            }
            has_num = false;
        } else if matches!(c, '@' | '-' | '+' | '.') || c.is_ascii_digit() {
            let mut v = c.to_digit(10).map_or(0.0, f64::from);
            let mut frac = c == '.';
            while let Some(&n) = chars.peek() {
                if n == '.' {
                    frac = true;
                } else if n.is_ascii_digit() {
                    if !frac {
                        v = (v * 10.0 + n.to_digit(10).map_or(0.0, f64::from)).min(MAX_VML);
                    }
                } else {
                    break;
                }
                chars.next();
            }
            let v = match c {
                '@' => 0.0,
                '-' => -v,
                _ => v,
            };
            has_num = true;
            push(&mut out, v);
        }
        // Whitespace and anything else only separate numbers.
    }
    if !has_num {
        push(&mut out, 0.0);
    }
    out
}

/// The pen of an ink stroke written by WordCraft, from its drawing's name (`Ink Pen 3`,
/// `Ink Highlighter 4`).
pub fn ink_tool(name: &str) -> Option<InkTool> {
    let mut words = name.split_whitespace();
    if words.next() != Some("Ink") {
        return None;
    }
    words.next().and_then(InkTool::parse)
}

/// The drawing order of an ink stroke written by WordCraft, from its drawing's name
/// (`Ink Pen 3 #12`: the twelfth stroke drawn), for Ink Replay.
pub fn ink_order(name: &str) -> Option<u32> {
    name.split_whitespace().skip(3).find_map(|w| w.strip_prefix('#')?.parse().ok())
}

/// The outline opacity of `ln` (`a:ln`): its colour's `a:alpha`, 0–1.
pub fn line_alpha(ln: Option<&El>) -> f32 {
    ln.and_then(|l| l.child("a:solidFill"))
        .and_then(|f| f.els().next())
        .and_then(|c| c.child("a:alpha"))
        .and_then(|a| a.attr("val"))
        .and_then(int)
        .map_or(1.0, |v| (v.clamp(0, 100_000) as f32) / 100_000.0)
}

/// The point at `t` on the Bézier curve with control points `c` (de Casteljau).
fn bezier(c: &[[f64; 2]], t: f64) -> [f64; 2] {
    let mut p: Vec<[f64; 2]> = c.to_vec();
    while p.len() > 1 {
        p = p
            .windows(2)
            .filter_map(|w| match w {
                [a, b] => Some([a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t]),
                _ => None,
            })
            .collect();
    }
    p.first().copied().unwrap_or([0.0, 0.0])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sppr(seg: &str) -> crate::xml::El {
        let xml = format!(
            "<wps:spPr xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\" \
             xmlns:wps=\"http://schemas.microsoft.com/office/word/2010/wordprocessingShape\">\
             <a:custGeom><a:pathLst><a:path w=\"100\" h=\"100\">\
             <a:moveTo><a:pt x=\"0\" y=\"0\"/></a:moveTo>{seg}</a:path></a:pathLst></a:custGeom></wps:spPr>"
        );
        crate::xml::parse(xml.as_bytes()).expect("parse spPr")
    }

    #[test]
    fn a_vml_path_of_bare_letters_builds_a_bounded_command_list() {
        let path = "x".repeat(MAX_VML_PATH);
        let n = vml_commands(&path).len();
        assert!(n <= MAX_VML_PARAMS, "{n} commands");
    }

    #[test]
    fn a_bezier_segment_with_many_points_is_bounded() {
        // One cubicBezTo stuffed with 50 000 points must not make de Casteljau quadratic: the
        // control polygon is capped, so flattening stays a handful of points and returns at once.
        let pts = "<a:pt x=\"1\" y=\"1\"/>".repeat(50_000);
        let sppr = sppr(&format!("<a:cubicBezTo>{pts}</a:cubicBezTo>"));
        let f = cust_geom(&sppr, 100.0, 100.0, Painted { outline: true, fill: true }).expect("a path");
        assert!(f.paths.iter().all(|p| p.pts.len() <= 1 + CURVE_STEPS), "{:?}", f.paths.iter().map(|p| p.pts.len()).collect::<Vec<_>>());
    }

    #[test]
    fn a_conformant_cubic_still_flattens_to_a_curve() {
        let sppr = sppr("<a:cubicBezTo><a:pt x=\"0\" y=\"100\"/><a:pt x=\"100\" y=\"100\"/><a:pt x=\"100\" y=\"0\"/></a:cubicBezTo>");
        let f = cust_geom(&sppr, 100.0, 100.0, Painted { outline: true, fill: false }).expect("a path");
        assert_eq!(f.paths.len(), 1);
        assert!(f.paths[0].pts.len() >= 2 && f.paths[0].pts.len() <= 1 + CURVE_STEPS);
    }

    /// Arcs and guide-named points are read (craft-drawingml); they were drawn straight, and a
    /// point given by a guide was lost.
    #[test]
    fn arcs_and_guides_are_read() {
        let sppr = sppr("<a:arcTo wR=\"50\" hR=\"50\" stAng=\"10800000\" swAng=\"10800000\"/><a:close/>");
        let f = cust_geom(&sppr, 100.0, 100.0, Painted { outline: true, fill: true }).expect("a path");
        assert!(f.paths[0].pts.len() > 3, "the arc is curved: {:?}", f.paths[0].pts);
        assert!(f.paths[0].closed);
        // From (0,0), half a circle of radius 50 starting at 180 degrees ends at (100,0) and
        // passes through (50,-50).
        let pts = &f.paths[0].pts;
        assert!(pts.iter().any(|[x, y]| (x - 50.0).abs() < 1.0 && (y + 50.0).abs() < 1.0), "{pts:?}");
        let xml = "<wps:spPr xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\" xmlns:wps=\"http://schemas.microsoft.com/office/word/2010/wordprocessingShape\">\
            <a:custGeom><a:gdLst><a:gd name=\"mid\" fmla=\"val 50\"/></a:gdLst><a:pathLst><a:path w=\"100\" h=\"100\">\
            <a:moveTo><a:pt x=\"0\" y=\"0\"/></a:moveTo><a:lnTo><a:pt x=\"mid\" y=\"100\"/></a:lnTo></a:path></a:pathLst></a:custGeom></wps:spPr>";
        let f = cust_geom(&crate::xml::parse(xml.as_bytes()).unwrap(), 100.0, 100.0, Painted { outline: true, fill: true }).expect("a path");
        assert_eq!(f.paths[0].pts, vec![[0.0, 0.0], [50.0, 100.0]]);
    }

    const BOTH: Painted = Painted { outline: true, fill: true };

    /// A path left open is filled as if closed, and only the sides it draws have an outline.
    #[test]
    fn an_open_path_is_filled_and_its_missing_side_has_no_outline() {
        let sppr = sppr("<a:lnTo><a:pt x=\"100\" y=\"0\"/></a:lnTo><a:lnTo><a:pt x=\"100\" y=\"100\"/></a:lnTo>");
        let f = cust_geom(&sppr, 100.0, 100.0, BOTH).expect("a path");
        let [inside, line] = &f.paths[..] else { panic!("{:?}", f.paths) };
        assert!(inside.closed && inside.no_stroke && !inside.no_fill);
        assert!(!line.closed && !line.no_stroke && line.pts == inside.pts);
    }

    /// Every preset the library knows is built at any size, whatever adjust values the file gives.
    #[test]
    fn presets_are_built_whatever_their_size_and_adjust_values() {
        for info in craft_drawingml::preset::CATALOG {
            for (w, h) in [(120.0, 60.0), (0.0, 0.0), (0.0, 50.0), (1.0e6, 0.01)] {
                for adj in [vec![], vec![None, Some(i64::MAX)], vec![Some(i64::MIN); 16], vec![Some(0); 8]] {
                    let Some((f, area)) = preset_geom(info.name, &adj, w, h, BOTH) else { continue };
                    assert!(f.paths.iter().flat_map(|p| &p.pts).all(|[x, y]| x.is_finite() && y.is_finite()), "{}", info.name);
                    assert!(area[0] + area[2] < 100_000 && area[1] + area[3] < 100_000, "{} {area:?}", info.name);
                }
            }
        }
        assert!(preset_geom("noSuchShape", &[], 10.0, 10.0, BOTH).is_none());
    }

    /// The hole of a ring runs the other way around its outer edge, in the same figure.
    #[test]
    fn a_ring_keeps_its_hole() {
        let (f, _) = preset_geom("donut", &[], 100.0, 100.0, BOTH).expect("a donut");
        let turn = |p: &FreePath| p.pts.iter().zip(p.pts.iter().cycle().skip(1)).map(|(a, b)| a[0] * b[1] - b[0] * a[1]).sum::<f32>();
        let [outer, hole] = &f.paths[..] else { panic!("{} paths", f.paths.len()) };
        assert!(hole.joined && !outer.joined && turn(outer) * turn(hole) < 0.0);
    }
}
