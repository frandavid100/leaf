//! Citations: the first source, several in one citation, the style, the list and the sources.
use super::*;
use wordcraft_doc::StoryRef;
use wordcraft_gnome::citations;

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
    eprintln!("CITATIONS377_READY {step}");
    pause(1500).await;
}
fn act(window: &ApplicationWindow, name: &str) {
    gio::prelude::ActionGroupExt::activate_action(window, name, None);
}
fn write(ui: &Rc<Ui>, text: &str) {
    assert!(tools_change(ui, |s| {
        s.run("text.insert", &serde_json::json!({"text": text}))
            .map(|_| ())
            .map_err(|e| e.to_string())
    }));
}
fn body(ui: &Rc<Ui>) -> String {
    let current = ui.current.borrow();
    current
        .as_ref()
        .unwrap()
        .session
        .doc
        .plain_text(StoryRef::Body)
}
fn fill(dialog: &adw::Dialog, rows: &[(&str, &str)]) {
    for (field, text) in rows {
        find_widget(dialog, &format!("source-{field}"))
            .and_downcast::<adw::EntryRow>()
            .unwrap_or_else(|| panic!("no row {field}"))
            .set_text(text);
    }
}
fn click(root: &impl IsA<gtk::Widget>, name: &str) {
    let button = find_widget(root, name)
        .and_downcast::<gtk::Button>()
        .unwrap_or_else(|| panic!("no button {name}"));
    assert!(button.is_sensitive(), "{name} is greyed");
    button.emit_clicked();
}
fn checks(root: &impl IsA<gtk::Widget>) -> Vec<gtk::CheckButton> {
    let list = find_widget(root, "citation-sources").unwrap();
    let mut found = Vec::new();
    insert48_checks::find_all(&list, &mut |widget| {
        if let Some(check) = widget.downcast_ref::<gtk::CheckButton>() {
            found.push(check.clone());
        }
    });
    found
}
fn preview(dialog: &adw::Dialog) -> String {
    find_widget(dialog, "citation-preview")
        .and_downcast::<gtk::Label>()
        .unwrap()
        .text()
        .to_string()
}
async fn dialog(window: &ApplicationWindow, action: &str) -> adw::Dialog {
    act(window, action);
    until(action, || window.visible_dialog().is_some()).await;
    window.visible_dialog().unwrap()
}
async fn closed(window: &ApplicationWindow) {
    until("the dialog to close", || window.visible_dialog().is_none()).await;
}

pub(in crate::gnome) fn run(ui: &Rc<Ui>, window: &ApplicationWindow, _app: &Application) {
    let (ui, window) = (ui.clone(), window.clone());
    glib::spawn_future_local(async move {
        opened(
            &ui,
            wordcraft_gnome::proofing_defaults::new_document(),
            "Citations",
        );
        window.present();
        fit_width(&ui);
        pause(400).await;
        write(&ui, "Las bibliotecas públicas cambiaron la lectura ");

        // Without sources, the dialog begins with the form of one.
        let first = dialog(&window, "insert-citation").await;
        pause(500).await;
        fill(
            &first,
            &[
                ("author", "García Márquez, Ana; López, Luis"),
                ("title", "Historia de la lectura pública"),
                ("year", "2019"),
                ("publisher", "Ariel"),
            ],
        );
        ready("form").await;
        click(&first, "source-save");
        pause(500).await;
        assert_eq!(checks(&first).iter().filter(|c| c.is_active()).count(), 1);
        let shown = preview(&first);
        assert!(
            shown.contains("García Márquez") && shown.contains("2019"),
            "{shown}"
        );
        click(&first, "citation-apply");
        closed(&window).await;
        assert!(
            body(&ui).contains(&format!("lectura {shown}")),
            "{}",
            body(&ui)
        );

        // A second source, of another kind, cited together with the first.
        write(&ui, ". Otros estudios lo matizan ");
        let second = dialog(&window, "insert-citation").await;
        click(&second, "citation-new-source");
        pause(500).await;
        let kind = find_widget(&second, "source-kind")
            .and_downcast::<adw::ComboRow>()
            .unwrap();
        let article = citations::kinds()
            .iter()
            .position(|kind| kind.id == "article")
            .unwrap();
        kind.set_selected(article as u32);
        pause(300).await;
        fill(
            &second,
            &[
                ("author", "Smith, John"),
                ("title", "Reading in small towns"),
                ("year", "2021"),
                ("journal", "Library Quarterly"),
                ("volume", "91"),
                ("pages", "12-30"),
            ],
        );
        ready("article").await;
        click(&second, "source-save");
        pause(500).await;
        for check in checks(&second) {
            check.set_active(true);
        }
        pause(200).await;
        let both = preview(&second);
        assert!(both.contains("Smith") && both.contains("; "), "{both}");
        ready("several").await;
        click(&second, "citation-apply");
        closed(&window).await;
        assert!(body(&ui).contains(&both), "{}", body(&ui));
        write(&ui, ".\n");

        act(&window, "insert-bibliography");
        until("the bibliography", || {
            let text = body(&ui);
            text.contains("Library Quarterly") && text.contains("Ariel")
        })
        .await;
        ready("bibliography").await;

        // The citation at the caret is changed in the same dialog.
        assert!(tools_change(&ui, |s| {
            for off in 0..200 {
                s.run(
                    "caret.set",
                    &serde_json::json!({"pos": {"block": 0, "off": off}}),
                )
                .map_err(|e| e.to_string())?;
                if citations::at_caret(s).is_some() {
                    return Ok(());
                }
            }
            Err("no citation in the first paragraph".into())
        }));
        let edited = dialog(&window, "edit-citation").await;
        let chosen: Vec<bool> = checks(&edited).iter().map(|c| c.is_active()).collect();
        assert_eq!(chosen, [true, false]);
        let mut pages = None;
        insert48_checks::find_all(
            &find_widget(&edited, "citation-sources").unwrap(),
            &mut |widget| {
                if let Some(entry) = widget
                    .downcast_ref::<gtk::Entry>()
                    .filter(|e| WidgetExt::is_visible(*e))
                {
                    pages = Some(entry.clone());
                }
            },
        );
        pages
            .expect("the pages of the chosen source")
            .set_text("45");
        ready("edit").await;
        let paged = preview(&edited);
        assert!(paged.contains("45"), "{paged}");
        click(&edited, "citation-apply");
        closed(&window).await;
        assert!(body(&ui).contains(&paged), "{}", body(&ui));

        // The panel of the element: what can be done, and the style.
        let panel = ui.elements.borrow().as_ref().unwrap().clone();
        panel.show("cite");
        ready("panel").await;
        let style = find_widget(&panel.pop, "citation-style")
            .and_downcast::<gtk::DropDown>()
            .unwrap();
        let ieee = citations::styles()
            .iter()
            .position(|(name, _)| *name == "IEEE")
            .unwrap();
        style.set_selected(ieee as u32);
        until("the numbered citations", || {
            let text = body(&ui);
            text.contains("[1]") && text.contains("[2]") && !text.contains("2019)")
        })
        .await;
        panel.pop.popdown();
        ready("numbered").await;

        let sources = dialog(&window, "manage-sources").await;
        ready("sources").await;
        sources.close();
        closed(&window).await;

        // What was written comes back from the file, and can still be edited.
        let path = std::env::temp_dir().join(format!("leaf-citations-{}.docx", std::process::id()));
        assert!(save_to(&ui, &path));
        let written = body(&ui);
        let read = wordcraft_gnome::open_document(&path).unwrap();
        let _ = std::fs::remove_file(&path);
        assert_eq!(read.doc.sources.len(), 2);
        assert!(citations::has_bibliography(&read));
        opened(&ui, read, "Citations again");
        pause(400).await;
        assert_eq!(body(&ui), written);
        eprintln!("CITATIONS377_UI_OK");
        std::process::exit(0);
    });
}
