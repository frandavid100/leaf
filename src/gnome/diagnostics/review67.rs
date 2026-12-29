//! Read a document without the marks of its changes, and resolve one change alone.
use super::*;
use serde_json::json;
use wordcraft_doc::StoryRef;
use wordcraft_gnome::{editing, review as revisions, selection};

async fn until(what: &str, done: impl Fn() -> bool) {
    for _ in 0..400 {
        if done() {
            return;
        }
        glib::timeout_future(std::time::Duration::from_millis(25)).await;
    }
    panic!("timed out waiting for {what}");
}

/// Text, a formatting change over an insertion, and a change in a footnote.
fn proposal() -> Session {
    let mut s = Session::new(wordcraft_doc::Document::from_text(
        "Report on the river\nThe river rose two metres in one night and the lower bridge was closed until the morning.\nThe council will meet again in spring.",
    ));
    s.author = "Ana".into();
    let find = |s: &Session, line: usize, words: &str| {
        let text = &s.doc.para_at(&Pos::body(line, 0)).unwrap().text;
        let at = text.find(words).unwrap();
        (Pos::body(line, at), Pos::body(line, at + words.len()))
    };
    let (_, end) = find(&s, 1, "morning.");
    selection::set_caret(&mut s, &end, false).unwrap();
    s.run(
        "references.footnote",
        &json!({"text": "Local weather service"}),
    )
    .unwrap();
    let note = StoryRef::Part(*s.doc.parts.keys().next().unwrap());
    s.run("review.trackingOptions", &json!({"trackFormatting": true}))
        .unwrap();
    s.run("review.trackChanges", &json!({"value": true}))
        .unwrap();
    let (start, end) = find(&s, 1, "in one night ");
    selection::select_range(&mut s, &start, &end).unwrap();
    editing::apply(&mut s, Edit::Backspace).unwrap();
    let (_, end) = find(&s, 1, "lower ");
    selection::set_caret(&mut s, &end, false).unwrap();
    editing::apply(&mut s, Edit::Insert("stone ".into())).unwrap();
    let (start, end) = find(&s, 1, "lower stone bridge");
    s.author = "Luis".into();
    selection::select_range(&mut s, &start, &end).unwrap();
    s.run("format.italic", &json!({"value": true})).unwrap();
    let end = s.doc.end_of(note);
    selection::set_caret(&mut s, &end, false).unwrap();
    editing::apply(&mut s, Edit::Insert(", May report".into())).unwrap();
    s.run("review.trackChanges", &json!({"value": false}))
        .unwrap();
    selection::set_caret(&mut s, &Pos::body(0, 0), false).unwrap();
    s
}

pub(in crate::gnome) fn run(ui: &Rc<Ui>, window: &ApplicationWindow, _app: &Application) {
    let (ui, window) = (ui.clone(), window.clone());
    glib::spawn_future_local(async move {
        let folder = std::env::temp_dir().join(format!("leaf-review67-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let path = folder.join("River.docx");
        wordcraft_gnome::saving::save(&mut proposal(), &path).unwrap();
        let session = open_document(&path).unwrap();
        std::fs::remove_dir_all(&folder).unwrap();
        opened(&ui, session, "River");
        window.set_title(Some("Leaf Review67"));
        window.present();
        let review = ui.review.borrow().as_ref().unwrap().clone();
        review.show(Some(ReviewKind::Change));
        let point = |name: &str| {
            let widget = find_widget(&ui.navigation_pages, name).unwrap();
            let middle =
                gtk::graphene::Point::new(widget.width() as f32 / 2., widget.height() as f32 / 2.);
            let at = widget.compute_point(&window, &middle).unwrap();
            // The window's shadow is part of its X11 surface.
            let (dx, dy) = window.surface_transform();
            let scale = f64::from(window.scale_factor());
            eprintln!(
                "REVIEW67_POINT {name} {} {}",
                ((f64::from(at.x()) + dx) * scale) as i32,
                ((f64::from(at.y()) + dy) * scale) as i32
            );
        };
        let marks = || {
            find_widget(&ui.navigation_pages, "review-marks")
                .and_downcast::<gtk::CheckButton>()
                .unwrap()
        };
        let marked = || revisions::marked(&ui.current.borrow().as_ref().unwrap().session);
        until("the changes", || marks().is_mapped()).await;
        glib::timeout_future(std::time::Duration::from_millis(800)).await;
        assert!(marks().is_active() && !ui.dirty.get());
        let changes = || {
            let mut current = ui.current.borrow_mut();
            revisions::changes(&mut current.as_mut().unwrap().session).unwrap()
        };
        let before = changes();
        assert!(
            before
                .iter()
                .any(|c| matches!(c.start.story, StoryRef::Part(_)))
        );

        point("review-marks");
        eprintln!("REVIEW67_READY marked");
        until("the text without marks", || !marked()).await;
        glib::timeout_future(std::time::Duration::from_millis(500)).await;
        assert!(!ui.dirty.get(), "looking is not editing");
        assert_eq!(changes(), before);
        eprintln!("REVIEW67_READY clean");
        until("the marks again", marked).await;

        // Rejecting the italics keeps the word inserted under them.
        let text = |ui: &Ui| {
            let current = ui.current.borrow();
            current
                .as_ref()
                .unwrap()
                .session
                .doc
                .plain_text(StoryRef::Body)
        };
        let whole = text(&ui);
        let italics = before.iter().position(|c| c.kind == "format").unwrap();
        point(&format!("review-reject-{italics}"));
        eprintln!("REVIEW67_READY reject");
        until("one change less", || changes().len() < before.len()).await;
        assert_eq!(text(&ui), whole);
        assert!(ui.dirty.get());
        glib::timeout_future(std::time::Duration::from_millis(500)).await;
        eprintln!("REVIEW67_READY rejected");
        glib::timeout_future(std::time::Duration::from_millis(1500)).await;
        eprintln!("REVIEW67_UI_OK");
        std::process::exit(0);
    });
}
