//! Optional audit of ordering and grouping with real documents; not a test or release gate.
//! `arrange_documents FILE...` prints one JSON line for each file with what went wrong, and
//! leaves the page of each step in the folder that `ARRANGE_PNG` names.
use serde_json::{Map, Value, json};
use std::path::Path;
use wordcraft_doc::{InlineObject, Pos, StoryRef};
use wordcraft_engine::{Session, layout::Placed};
use wordcraft_gnome::drawings;

type Rect = [f32; 4];
/// Something drawn: a picture or shape on its own or in a group, and where it is.
#[derive(Clone, Debug)]
struct Drawn {
    kind: &'static str,
    /// The text in it.
    text: String,
    rect: Rect,
}

fn object<'a>(s: &'a Session, pos: &Pos) -> Option<&'a InlineObject> {
    s.doc.para_at(pos)?.object_at(pos.off)
}

fn drawn(s: &Session, object: &InlineObject, rect: Rect, out: &mut Vec<Drawn>) {
    let text = |id: &Option<u32>| {
        id.map(|id| s.doc.plain_text(StoryRef::Part(id)))
            .unwrap_or_default()
    };
    match object {
        InlineObject::Group { .. } => {
            let [x, y, w, h] = rect;
            for (rect, child) in object.group_rects(x, y, w, h) {
                drawn(s, child, rect, out);
            }
        }
        InlineObject::Shape { story, .. } => out.push(Drawn {
            kind: "shape",
            text: text(story),
            rect,
        }),
        InlineObject::Image { .. } => out.push(Drawn {
            kind: "image",
            text: String::new(),
            rect,
        }),
        _ => out.push(Drawn {
            kind: "other",
            text: String::new(),
            rect,
        }),
    }
}

/// The floating objects of a page, bottom first.
fn objects(s: &mut Session, page: usize) -> Vec<(Pos, Rect)> {
    let layout = s.layout();
    let items = layout.pages.get(page).map(|p| &p.items[..]).unwrap_or(&[]);
    let placed = items.iter().filter_map(|it| match it {
        Placed::Object {
            rect,
            story: StoryRef::Body,
            path,
            off,
            ..
        } => Some((
            Pos {
                story: StoryRef::Body,
                path: path.clone(),
                off: *off,
            },
            [rect.x, rect.y, rect.w, rect.h],
        )),
        _ => None,
    });
    placed
        .filter(|(pos, _)| object(s, pos).is_some_and(InlineObject::is_floating))
        .collect()
}

fn all_drawn(s: &mut Session, page: usize) -> Vec<Drawn> {
    let mut out = Vec::new();
    for (pos, rect) in objects(s, page) {
        if let Some(object) = object(s, &pos).cloned() {
            drawn(s, &object, rect, &mut out);
        }
    }
    out
}

/// What is different between two pages of objects, if anything.
fn differ(a: &[Drawn], b: &[Drawn], place: bool) -> Option<String> {
    if a.len() != b.len() {
        return Some(format!("{} objects, then {}", a.len(), b.len()));
    }
    for (i, (a, b)) in a.iter().zip(b).enumerate() {
        if a.kind != b.kind || a.text != b.text {
            return Some(format!("object {i}: {a:?} then {b:?}"));
        }
        let from = if place { 0 } else { 2 };
        if (from..4).any(|k| (a.rect[k] - b.rect[k]).abs() > 1.) {
            return Some(format!("object {i} moved: {:?} {:?}", a.rect, b.rect));
        }
    }
    None
}

/// The share of a page's pixels that are different.
fn pixels(a: &mut Session, b: &mut Session, page: usize) -> f64 {
    let draw = |s: &mut Session| {
        let layout = s.layout();
        let page = layout.pages.get(page)?;
        Some(wordcraft_render::render_page(&s.doc, page, 0.6, &Default::default()).pixels)
    };
    let (Some(a), Some(b)) = (draw(a), draw(b)) else {
        return 1.;
    };
    if a.len() != b.len() {
        return 1.;
    }
    let (a, b) = (a.chunks_exact(4), b.chunks_exact(4));
    let total = a.len() as f64;
    let far = |(a, b): (&[u8], &[u8])| a.iter().zip(b).any(|(a, b)| a.abs_diff(*b) > 40);
    a.zip(b).filter(|(a, b)| far((a, b))).count() as f64 / total
}

fn picture(s: &mut Session, page: usize, to: &Path) {
    let options = json!({"path": to.to_str(), "page": page + 1, "scale": 0.6});
    let _ = s.run("file.exportPng", &options);
}

fn reopened(s: &mut Session, dir: &Path, kind: &str) -> Result<Session, String> {
    let path = dir.join(format!("{}.{kind}", std::process::id()));
    let snapshot = s.edit_snapshot();
    wordcraft_gnome::saving::save(s, &path)?;
    s.restore(snapshot);
    let again = wordcraft_gnome::open_document(&path);
    let _ = std::fs::remove_file(&path);
    again
}

fn text(s: &Session) -> Vec<String> {
    let mut all: Vec<String> = vec![s.doc.plain_text(StoryRef::Body)];
    let mut parts: Vec<String> = (s.doc.parts.keys())
        .map(|id| s.doc.plain_text(StoryRef::Part(*id)))
        .collect();
    parts.sort();
    all.append(&mut parts);
    // The places of the objects do not count.
    all.iter_mut().for_each(|t| t.retain(|c| c != '\u{fffc}'));
    all.retain(|t| !t.trim().is_empty());
    all
}

/// The document as it is now against what its file gives back.
fn check(
    s: &mut Session,
    page: usize,
    dir: &Path,
    step: &str,
    report: &mut Map<String, Value>,
) -> Result<(), String> {
    let now = all_drawn(s, page);
    if let Some(to) = std::env::var_os("ARRANGE_PNG") {
        picture(s, page, &Path::new(&to).join(format!("{step}.png")));
    }
    for kind in ["docx", "odt"] {
        let mut again = match reopened(s, dir, kind) {
            Ok(again) => again,
            Err(_) if kind == "odt" => continue,
            Err(e) => return Err(e),
        };
        let then = all_drawn(&mut again, page);
        if let Some(to) = std::env::var_os("ARRANGE_PNG") {
            let name = format!("{step}-{kind}.png");
            picture(&mut again, page, &Path::new(&to).join(name));
        }
        // What saving the document does without arranging anything.
        let before = |what: &str| report.contains_key(&format!("open_{kind}_{what}"));
        let known = (before("objects"), before("pixels"), before("text"));
        if let Some(why) = differ(&now, &then, true).filter(|_| !known.0) {
            report.insert(format!("{step}_{kind}_objects"), json!(why));
        }
        let share = pixels(s, &mut again, page);
        if share > 0.002 && !known.1 {
            report.insert(format!("{step}_{kind}_pixels"), json!(share));
        }
        if !known.2 && text(s) != text(&again) {
            let (now, then) = (text(s), text(&again));
            let one = |a: &[String], b: &[String]| -> Vec<String> {
                let lost = a.iter().filter(|t| !b.contains(t));
                lost.map(|t| t.chars().take(300).collect()).collect()
            };
            let why = json!({"lost": one(&now, &then), "new": one(&then, &now)});
            report.insert(format!("{step}_{kind}_text"), why);
        }
    }
    Ok(())
}

fn run(input: &Path, dir: &Path, report: &mut Map<String, Value>) -> Result<(), String> {
    let mut s = wordcraft_gnome::open_document(input)?;
    let pages = s.layout().pages.len();
    // The first page with several objects that can be grouped.
    let found = (0..pages).find_map(|page| {
        let mut found: Vec<Pos> = objects(&mut s, page).into_iter().map(|(p, _)| p).collect();
        found.retain(|p| {
            p.path.depth() == 0
                && object(&s, p)
                    .is_some_and(|o| !matches!(o, InlineObject::Graphic { .. }) && !o.is_canvas())
        });
        (found.len() > 1).then_some((page, found))
    });
    let Some((page, found)) = found else {
        report.insert("skipped".into(), json!(true));
        return Ok(());
    };
    report.insert("page".into(), json!(page));
    report.insert("objects".into(), json!(found.len()));
    s.page_hint = page;
    check(&mut s, page, dir, "open", report)?;
    let start = all_drawn(&mut s, page);
    let words = text(&s);

    // The lowest that can go up goes to the top.
    let mut ordered = false;
    if wordcraft_engine::cmd::protect::enforced(&s.doc) {
        report.insert("protected".into(), json!(true));
        return Ok(());
    }
    for pos in &found {
        drawings::select(&mut s, pos)?;
        if !drawings::arrange_state(&mut s).up {
            continue;
        }
        drawings::order(&mut s, "front")?;
        if drawings::arrange_state(&mut s).up {
            report.insert("front_not_on_top".into(), json!(true));
        }
        ordered = true;
        break;
    }
    report.insert("ordered".into(), json!(ordered));
    if ordered {
        check(&mut s, page, dir, "order", report)?;
        s.run("edit.undo", &json!({})).map_err(|e| e.to_string())?;
        if let Some(why) = differ(&start, &all_drawn(&mut s, page), true) {
            report.insert("order_undo".into(), json!(why));
        }
    }

    let mut before = wordcraft_gnome::open_document(input)?;
    s.page_hint = page;
    drawings::pick(&mut s, &found)?;
    if let Err(why) = drawings::group(&mut s) {
        report.insert("not_grouped".into(), json!(why));
        return Ok(());
    }
    report.insert(
        "group_pixels".into(),
        json!(pixels(&mut before, &mut s, page)),
    );
    // Each one beside what it was: the same kind and text, the nearest.
    let beside = |now: Vec<Drawn>| {
        let mut left = now;
        let mut out = Vec::new();
        for was in &start {
            let far = |d: &Drawn| -> f32 {
                let other = d.kind != was.kind || d.text != was.text;
                let apart = d.rect.iter().zip(was.rect).map(|(a, b)| (a - b).abs());
                apart.sum::<f32>() + if other { 1e6 } else { 0. }
            };
            let best = (0..left.len()).min_by(|a, b| far(&left[*a]).total_cmp(&far(&left[*b])));
            out.extend(best.map(|i| left.swap_remove(i)));
        }
        out.append(&mut left);
        out
    };
    let grouped = all_drawn(&mut s, page);
    if let Some(why) = differ(&start, &beside(grouped), true) {
        report.insert("group_objects".into(), json!(why));
    }
    if text(&s) != words {
        report.insert("group_text".into(), json!(true));
    }
    check(&mut s, page, dir, "group", report)?;
    let (pos, _) = drawings::shape(&s).ok_or("the group is not selected")?;
    if !drawings::arrange_state(&mut s).ungroup {
        report.insert("not_ungrouped".into(), json!(true));
        return Ok(());
    }
    drawings::select(&mut s, &pos)?;
    drawings::ungroup(&mut s)?;
    let parted = all_drawn(&mut s, page);
    if let Some(why) = differ(&start, &beside(parted), true) {
        report.insert("ungroup_objects".into(), json!(why));
    }
    if text(&s) != words {
        report.insert("ungroup_text".into(), json!(true));
    }
    check(&mut s, page, dir, "ungroup", report)?;
    for _ in 0..2 {
        s.run("edit.undo", &json!({})).map_err(|e| e.to_string())?;
    }
    if let Some(why) = differ(&start, &all_drawn(&mut s, page), true) {
        report.insert("undo".into(), json!(why));
    }
    Ok(())
}

fn main() {
    let dir = std::env::temp_dir();
    for file in std::env::args().skip(1) {
        let path = Path::new(&file);
        let mut report = Map::new();
        report.insert("f".into(), json!(path.file_name().unwrap().to_str()));
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            run(path, &dir, &mut report)
        }));
        match result {
            Ok(Ok(())) => {}
            Ok(Err(e)) => drop(report.insert("error".into(), json!(e))),
            Err(_) => drop(report.insert("crash".into(), json!(true))),
        }
        println!("{}", Value::Object(report));
    }
}
