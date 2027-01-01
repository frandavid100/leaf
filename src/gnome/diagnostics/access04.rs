//! The accessibility problems in the Review panel: found, shown and solved one after another.
use super::*;
use wordcraft_gnome::{
    accessibility_check::{self, Rule},
    drawings,
};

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
async fn ready(step: &str) {
    pause(700).await;
    eprintln!("ACCESS04_READY {step}");
    pause(1500).await;
}
fn places(ui: &Ui, rule: Rule) -> usize {
    let mut current = ui.current.borrow_mut();
    let session = &mut current.as_mut().unwrap().session;
    accessibility_check::check(session)
        .iter()
        .find(|problem| problem.rule == rule)
        .map_or(0, |problem| problem.places.len())
}

pub(in crate::gnome) fn start(ui: &Rc<Ui>, window: &ApplicationWindow, _app: &Application) {
    let (ui, window) = (ui.clone(), window.clone());
    glib::spawn_future_local(async move {
        let mut session = Session::new(wordcraft_doc::Document::from_text(concat!(
            "Informe de la biblioteca\nPréstamos de cada mes\n",
            "Los libros más pedidos del año son las novelas.\n",
            "Mes\tLibros\tRevistas\nEnero\t120\t45\n",
        )));
        // The language of whoever runs it, as any new document.
        let new = wordcraft_gnome::proofing_defaults::new_document();
        session.doc.styles = new.doc.styles.clone();
        let mut run = |command: &str, options: serde_json::Value| {
            session
                .run(command, &options)
                .unwrap_or_else(|e| panic!("{command}: {e}"));
        };
        for (paragraph, style) in [(0, "Heading1"), (1, "Heading3")] {
            run(
                "caret.set",
                serde_json::json!({"pos": {"block": paragraph, "off": 0}}),
            );
            run("styles.apply", serde_json::json!({"style": style}));
        }
        let (from, to) = (
            wordcraft_doc::Pos::body(3, 0),
            wordcraft_doc::Pos::body(4, "Enero\t120\t45".len()),
        );
        selection::select_range(&mut session, &from, &to).unwrap();
        session
            .run("table.fromText", &serde_json::json!({"separator": "tab"}))
            .unwrap();
        let start = wordcraft_doc::Pos::body(2, 0);
        for shape in ["rectangle", "star"] {
            selection::set_caret(&mut session, &start, false).unwrap();
            drawings::insert_shape(&mut session, shape).unwrap();
            session
                .run("arrange.wrap", &serde_json::json!({"wrap": "inline"}))
                .unwrap();
        }
        selection::set_caret(&mut session, &wordcraft_doc::Pos::body(0, 0), false).unwrap();
        opened(&ui, session, "Informe");
        window.present();
        fit_width(&ui);
        pause(400).await;
        let panel = ui.review.borrow().as_ref().unwrap().clone();
        panel.show(None);
        let arrow = panel
            .filter
            .first_child()
            .and_downcast::<gtk::ToggleButton>();
        let arrow = arrow.expect("the filter's button");
        arrow.set_active(true);
        ready("menu").await;
        arrow.set_active(false);
        assert!(find_widget(&panel.content, "accessibility-description").is_none());
        panel.filter.set_selected(4);
        let widget = |name: &str| find_widget(&panel.content, name);
        until("the problems", || {
            widget("accessibility-description").is_some()
        })
        .await;
        for name in ["header-row", "heading-order", "title"] {
            assert!(widget(&format!("accessibility-{name}")).is_some(), "{name}");
        }
        ready("problems").await;

        let click = |name: &str| {
            find_widget(&panel.content, name)
                .and_downcast::<gtk::Button>()
                .unwrap_or_else(|| panic!("no button {name}"))
                .emit_clicked()
        };
        let describe = |text: &str| {
            find_widget(&panel.content, "accessibility-entry")
                .and_downcast::<gtk::Entry>()
                .unwrap()
                .set_text(text);
        };
        assert_eq!(places(&ui, Rule::Description), 2);
        click("accessibility-place-description-0");
        describe("Una estrella");
        ready("image").await;
        {
            let current = ui.current.borrow();
            assert!(drawings::shape(&current.as_ref().unwrap().session).is_some());
        }
        click("accessibility-save");
        until("the next image", || places(&ui, Rule::Description) == 1).await;
        pause(300).await;
        click("accessibility-fix-decorative");
        until("no more images", || {
            places(&ui, Rule::Description) == 0
                && find_widget(&panel.content, "accessibility-description").is_none()
        })
        .await;

        click("accessibility-place-header-row-0");
        ready("table").await;
        click("accessibility-fix-header-row");
        until("the header row", || places(&ui, Rule::HeaderRow) == 0).await;
        pause(300).await;
        find_widget(&panel.content, "accessibility-title-entry")
            .and_downcast::<gtk::Entry>()
            .unwrap()
            .set_text("Informe de la biblioteca");
        click("accessibility-save");
        until("the title", || places(&ui, Rule::Title) == 0).await;
        // What is solved by writing leaves the list by itself.
        assert!(tools_change(&ui, |s| {
            selection::set_caret(s, &wordcraft_doc::Pos::body(1, 0), false)?;
            s.run("styles.apply", &serde_json::json!({"style": "Heading2"}))
                .map(|_| ())
                .map_err(|e| e.to_string())
        }));
        until("nothing left", || panel.content.first_child().is_none()).await;
        ready("solved").await;
        eprintln!("ACCESS04_UI_OK");
        std::process::exit(0);
    });
}
