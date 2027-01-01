//! Text boxes and shapes drawn, moved and resized with the real pointer.
use super::*;
use wordcraft_doc::StoryRef;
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
fn act(window: &ApplicationWindow, name: &str) {
    gio::prelude::ActionGroupExt::activate_action(window, name, None);
}
type Rect = (f32, f32, f32, f32);
/// Where the only object of a paragraph is on its page.
fn rect(ui: &Ui, paragraph: usize) -> Option<(Pos, Rect)> {
    let mut current = ui.current.borrow_mut();
    let session = &mut current.as_mut()?.session;
    let mut pos = session.doc.start_of(StoryRef::Body);
    pos.path = wordcraft_doc::Path::top(paragraph);
    pos.off = *session.doc.para_at(&pos)?.object_offsets().first()?;
    let hit = session.layout().object(&pos, 0)?;
    Some((pos, (hit.rect.x, hit.rect.y, hit.rect.w, hit.rect.h)))
}
/// Ask the script to press at a point of the page and to release it further on.
fn point(ui: &Ui, window: &ApplicationWindow, step: &str, (x, y): (f32, f32), by: (i32, i32)) {
    let current = ui.current.borrow();
    let doc = current.as_ref().unwrap();
    let frame = doc.page_frames[0].compute_bounds(window).unwrap();
    let (tx, ty) = window.surface_transform();
    let (z, scale) = (doc.page_zoom(0), window.scale_factor() as f32);
    let x = ((frame.x() + x * z + tx as f32) * scale).round() as i32;
    let y = ((frame.y() + y * z + ty as f32) * scale).round() as i32;
    eprintln!("DRAWINGS48_POINT {step} {x} {y} {} {}", x + by.0, y + by.1);
}
fn story(ui: &Ui) -> StoryRef {
    let current = ui.current.borrow();
    current.as_ref().unwrap().session.sel.focus.story
}

pub(in crate::gnome) fn run(ui: &Rc<Ui>, window: &ApplicationWindow, _app: &Application) {
    let (ui, window) = (ui.clone(), window.clone());
    glib::spawn_future_local(async move {
        let line = "Once upon a time there was a small printing house near the river. ";
        let text = vec![line.repeat(5); 5].join("\n");
        opened(
            &ui,
            Session::new(wordcraft_doc::Document::from_text(&text)),
            "Drawings",
        );
        window.set_title(Some("Leaf Drawings48"));
        window.present();
        pause(500).await;

        act(&window, "insert-text-box");
        eprintln!("DRAWINGS48_READY type");
        let typed = || {
            let current = ui.current.borrow();
            let session = &current.as_ref().unwrap().session;
            let story = session.sel.focus.story;
            story != StoryRef::Body && session.doc.plain_text(story).trim() == "note"
        };
        until("the typed note", typed).await;
        pause(300).await;

        let (_, before) = rect(&ui, 0).unwrap();
        let border = (before.0 + 1., before.1 + before.3 / 4.);
        point(&ui, &window, "move", border, (90, 60));
        until("the moved box", || {
            rect(&ui, 0).is_some_and(|(_, r)| r.0 > before.0 + 40. && r.1 > before.1 + 25.)
        })
        .await;
        pause(500).await;
        let (_, moved) = rect(&ui, 0).unwrap();
        assert_eq!(
            (moved.2, moved.3),
            (before.2, before.3),
            "moved, not resized"
        );
        let middle = (moved.0 + 60., moved.1 + moved.3 / 2.);
        point(&ui, &window, "inside", middle, (0, 0));
        until("the caret in the box", || story(&ui) != StoryRef::Body).await;
        pause(700).await;

        let to = |ui: &Ui, paragraph: usize| {
            let mut current = ui.current.borrow_mut();
            let session = &mut current.as_mut().unwrap().session;
            let mut pos = session.doc.start_of(StoryRef::Body);
            pos.path = wordcraft_doc::Path::top(paragraph);
            selection::set_caret(session, &pos, false).unwrap();
        };
        to(&ui, 3);
        act(&window, "insert-shape-rectangle");
        until("the rectangle", || rect(&ui, 3).is_some()).await;
        pause(500).await;
        let (_, before) = rect(&ui, 3).unwrap();
        let corner = (before.0 + before.2 - 1., before.1 + before.3 - 1.);
        point(&ui, &window, "resize", corner, (90, 10));
        until("the wider rectangle", || {
            rect(&ui, 3).is_some_and(|(_, r)| r.2 > before.2 + 40. && r.3 < before.3 + 20.)
        })
        .await;

        crate::gnome::drawings::show_options(&ui, &window);
        until("the options", || {
            window
                .visible_dialog()
                .is_some_and(|d| d.widget_name() == "shape-options")
        })
        .await;
        pause(900).await;
        eprintln!("DRAWINGS48_READY options");
        pause(1200).await;
        let dialog = window.visible_dialog().unwrap();
        let kind = find_widget(&dialog, "shape-kind")
            .and_downcast::<adw::ComboRow>()
            .unwrap();
        let names: Vec<_> = wordcraft_gnome::shape_kinds::names().collect();
        let at = |name| names.iter().position(|known| *known == name).unwrap() as u32;
        assert_eq!(kind.selected(), at("rectangle"));
        kind.set_selected(at("hexagon"));
        until("the hexagon", || {
            let current = ui.current.borrow();
            drawings::shape(&current.as_ref().unwrap().session)
                .and_then(|(_, object)| wordcraft_gnome::shape_kinds::of(object))
                == Some("hexagon")
        })
        .await;
        find_widget(&dialog, "shape-fill")
            .and_downcast::<adw::SwitchRow>()
            .unwrap()
            .set_active(false);
        find_widget(&dialog, "shape-thickness")
            .and_downcast::<adw::SpinRow>()
            .unwrap()
            .set_value(4.);
        until("the new look", || {
            let current = ui.current.borrow();
            drawings::look(&current.as_ref().unwrap().session)
                .is_some_and(|look| look.fill.is_none() && look.stroke_width == 4.)
        })
        .await;
        dialog.close();
        until("the options to close", || window.visible_dialog().is_none()).await;

        to(&ui, 4);
        act(&window, "insert-shape-arrow");
        until("the arrow", || rect(&ui, 4).is_some()).await;
        pause(500).await;
        let (_, before) = rect(&ui, 4).unwrap();
        point(
            &ui,
            &window,
            "tilt",
            (before.0 + before.2 - 1., before.1),
            (40, 70),
        );
        until("the tilted arrow", || {
            rect(&ui, 4).is_some_and(|(_, r)| r.2 > before.2 + 15. && r.3 > 30.)
        })
        .await;
        pause(300).await;
        eprintln!("DRAWINGS48_READY arrow");
        pause(1500).await;
        eprintln!("DRAWINGS48_READY delete");
        until("the deleted arrow", || rect(&ui, 4).is_none()).await;

        // The two pages of shapes, and one of every kind drawn.
        opened(
            &ui,
            Session::new(wordcraft_doc::Document::from_text("")),
            "Shapes",
        );
        pause(400).await;
        // The bubbles are wider, so they go in the last row.
        let bubble = |name: &&str| matches!(*name, "speech" | "thought");
        let all = || drawings::SHAPES.into_iter().chain(drawings::MORE_SHAPES);
        let names = all().filter(|name| !bubble(name));
        for (n, name) in names.chain(all().filter(bubble)).enumerate() {
            let (column, row) = (n % 4, n / 4);
            tools_change(&ui, |session| {
                session
                    .run("caret.docEnd", &serde_json::json!({}))
                    .map_err(|e| e.to_string())?;
                drawings::insert_shape(session, name)?;
                session
                    .run(
                        "arrange.position",
                        &serde_json::json!({
                            "x": if bubble(&name) { (n % 2) * 220 } else { column * 115 },
                            "y": if bubble(&name) { 430 } else { row * 105 },
                        }),
                    )
                    .map_err(|e| e.to_string())?;
                let start = session.doc.start_of(StoryRef::Body);
                selection::set_caret(session, &start, false)
            });
        }
        let panel = ui.elements.borrow().as_ref().unwrap().clone();
        for (page, step) in [("shape", "menu"), ("more-shapes", "more")] {
            if page == "shape" {
                panel.show(page);
            } else {
                find_widget(&panel.pop, "elements-action-more-shapes")
                    .and_downcast::<gtk::Button>()
                    .unwrap()
                    .emit_clicked();
            }
            pause(700).await;
            assert!(panel.shows(page));
            assert!(format_dock::shown(&panel.pop));
            eprintln!("DRAWINGS48_READY {step}");
            pause(1500).await;
        }
        let back = panel.header.back.borrow().clone();
        back.expect("a way back to the first shapes")();
        assert!(panel.shows("shape"));
        eprintln!("DRAWINGS48_UI_OK");
        std::process::exit(0);
    });
}
