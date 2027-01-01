//! Several images and shapes selected, moved, ordered and grouped with the real pointer.
use super::*;
use wordcraft_doc::{StoryRef, para::InlineObject};
use wordcraft_gnome::drawings;

async fn until(what: &str, done: impl Fn() -> bool) {
    for _ in 0..400 {
        if done() {
            return;
        }
        glib::timeout_future(std::time::Duration::from_millis(25)).await;
    }
    panic!("timed out waiting for {what}");
}
async fn pause(milliseconds: u64) {
    glib::timeout_future(std::time::Duration::from_millis(milliseconds)).await;
}
/// Ask the script to press at a point of the page, with a key held, and release it further on.
fn point(ui: &Ui, window: &ApplicationWindow, step: &str, (x, y): (f32, f32), by: (i32, i32)) {
    let current = ui.current.borrow();
    let doc = current.as_ref().unwrap();
    let frame = doc.page_frames[0].compute_bounds(window).unwrap();
    let (tx, ty) = window.surface_transform();
    let (z, scale) = (doc.page_zoom(0), window.scale_factor() as f32);
    let x = ((frame.x() + x * z + tx as f32) * scale).round() as i32;
    let y = ((frame.y() + y * z + ty as f32) * scale).round() as i32;
    let by = (by.0 * scale as i32, by.1 * scale as i32);
    eprintln!("ARRANGE03_POINT {step} {x} {y} {} {}", x + by.0, y + by.1);
}
fn with<T>(ui: &Ui, f: impl FnOnce(&mut Session) -> T) -> T {
    f(&mut ui.current.borrow_mut().as_mut().unwrap().session)
}
fn picked(ui: &Ui) -> usize {
    with(ui, |s| drawings::picked(s).len())
}
/// The fill and left side of what floats on the page, bottom first.
fn drawn(ui: &Ui) -> Vec<(String, f32)> {
    with(ui, |s| {
        let layout = s.layout();
        let mut out = Vec::new();
        for item in &layout.pages[0].items {
            if let wordcraft_engine::layout::Placed::Object {
                rect, path, off, ..
            } = item
            {
                let pos = Pos {
                    story: StoryRef::Body,
                    path: path.clone(),
                    off: *off,
                };
                let name = match s.doc.para_at(&pos).and_then(|p| p.object_at(*off)) {
                    Some(InlineObject::Shape { fill, .. }) => {
                        fill.as_ref().unwrap().main_color().hex()
                    }
                    Some(InlineObject::Group { .. }) => "group".into(),
                    _ => "other".into(),
                };
                out.push((name.trim_start_matches('#').to_lowercase(), rect.x));
            }
        }
        out
    })
}
fn names(ui: &Ui) -> Vec<String> {
    drawn(ui).into_iter().map(|(name, _)| name).collect()
}
const SHAPES: [(&str, &str, f32, f32); 3] = [
    ("rectangle", "3584e4", 120., 190.),
    ("ellipse", "f6d32d", 190., 220.),
    ("rounded", "e66100", 260., 180.),
];

pub(in crate::gnome) fn run(ui: &Rc<Ui>, window: &ApplicationWindow, _app: &Application) {
    let (ui, window) = (ui.clone(), window.clone());
    glib::spawn_future_local(async move {
        let line = "Once upon a time there was a small printing house near the river. ";
        let mut session = Session::new(wordcraft_doc::Document::from_text(
            &vec![line.repeat(5); 6].join("\n"),
        ));
        for (kind, color, x, y) in SHAPES {
            let start = session.doc.start_of(StoryRef::Body);
            selection::set_caret(&mut session, &start, false).unwrap();
            drawings::insert_shape(&mut session, kind).unwrap();
            for (command, options) in [
                ("arrange.wrap", serde_json::json!({"wrap": "inFrontOfText"})),
                ("shape.fill", serde_json::json!({"color": color})),
                (
                    "arrange.bounds",
                    serde_json::json!({"page": 0, "x": x, "y": y, "width": 120, "height": 90}),
                ),
            ] {
                session.run(command, &options).unwrap();
            }
        }
        opened(&ui, session, "Arrange");
        window.set_title(Some("Leaf Arrange03"));
        window.present();
        pause(700).await;
        let start = names(&ui);
        assert_eq!(start.len(), 3);

        point(&ui, &window, "first", (135., 260.), (0, 0));
        until("the first shape", || picked(&ui) == 1).await;
        pause(300).await;
        point(&ui, &window, "shift-second", (230., 295.), (0, 0));
        until("two shapes", || picked(&ui) == 2).await;
        pause(300).await;
        point(&ui, &window, "shift-third", (360., 200.), (0, 0));
        until("three shapes", || picked(&ui) == 3).await;
        pause(300).await;
        point(&ui, &window, "shift-leave", (360., 200.), (0, 0));
        until("two shapes again", || picked(&ui) == 2).await;
        pause(500).await;

        let before = drawn(&ui);
        point(&ui, &window, "move", (135., 260.), (0, 60));
        until("the two moved", || {
            with(&ui, |s| {
                let layout = s.layout();
                let tops = drawings::picked(s);
                tops.len() == 2
                    && tops
                        .iter()
                        .all(|p| layout.object(p, 0).unwrap().rect.y > 225.)
            })
        })
        .await;
        assert_eq!(drawn(&ui), before, "moved down together, in the same order");
        pause(700).await;
        with(&ui, |s| s.run("edit.undo", &serde_json::json!({}))).unwrap();
        after_content_change(&ui);
        pause(500).await;

        point(&ui, &window, "first2", (135., 260.), (0, 0));
        until("one shape", || picked(&ui) == 1).await;
        pause(300).await;
        point(&ui, &window, "menu", (135., 260.), (0, 0));
        pause(1800).await;
        eprintln!("ARRANGE03_READY menu");
        pause(2500).await;
        for (to, top) in [("back", 0), ("front", 2)] {
            assert!(tools_change(&ui, |s| drawings::order(s, to)));
            let at = names(&ui).iter().position(|n| n == "3584e4").unwrap();
            assert_eq!(at, top, "{to}");
        }
        pause(400).await;

        point(&ui, &window, "shift-again", (230., 295.), (0, 0));
        until("two shapes to group", || picked(&ui) == 2).await;
        pause(300).await;
        gio::prelude::ActionGroupExt::activate_action(&window, "object-group", None);
        until("the group", || names(&ui).contains(&"group".into())).await;
        pause(700).await;
        eprintln!("ARRANGE03_READY grouped");
        pause(1000).await;
        // A group is picked by pressing on any of its shapes.
        point(&ui, &window, "outside", (300., 420.), (0, 0));
        until("nothing selected", || picked(&ui) == 0).await;
        pause(400).await;
        point(&ui, &window, "group", (135., 260.), (0, 0));
        until("the group selected", || {
            with(&ui, |s| {
                matches!(drawings::shape(s), Some((_, InlineObject::Group { .. })))
            })
        })
        .await;
        pause(300).await;
        gio::prelude::ActionGroupExt::activate_action(&window, "object-ungroup", None);
        until("the shapes again", || names(&ui).len() == 3).await;
        pause(400).await;
        assert_eq!(picked(&ui), 2);
        eprintln!("ARRANGE03_READY delete");
        until("one shape left", || names(&ui).len() == 1).await;
        eprintln!("ARRANGE03_UI_OK");
        std::process::exit(0);
    });
}
