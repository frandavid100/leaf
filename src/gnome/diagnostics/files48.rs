//! Rename, duplicate and insert documents; sort, calculate and convert tables.
use super::*;
use wordcraft_doc::StoryRef;

async fn until(what: &str, done: impl Fn() -> bool) {
    for _ in 0..400 {
        if done() {
            return;
        }
        glib::timeout_future(std::time::Duration::from_millis(25)).await;
    }
    panic!("timed out waiting for {what}");
}
fn body(ui: &Ui) -> String {
    let current = ui.current.borrow();
    let session = &current.as_ref().unwrap().session;
    session.doc.plain_text(StoryRef::Body)
}
fn act(window: &ApplicationWindow, name: &str) {
    gio::prelude::ActionGroupExt::activate_action(window, name, None);
}
async fn dialog(window: &ApplicationWindow, name: &str) -> adw::Dialog {
    until(name, || {
        window
            .visible_dialog()
            .is_some_and(|d| d.widget_name() == name)
    })
    .await;
    // Leave the script time to photograph it.
    glib::timeout_future(std::time::Duration::from_millis(900)).await;
    window.visible_dialog().unwrap()
}

pub(in crate::gnome) fn run(ui: &Rc<Ui>, window: &ApplicationWindow, _app: &Application) {
    let (ui, window) = (ui.clone(), window.clone());
    let folder = PathBuf::from(std::env::var_os("LEAF48_FOLDER").expect("LEAF48_FOLDER"));
    glib::spawn_future_local(async move {
        let host = ui.host.upgrade().unwrap();
        opened(
            &ui,
            Session::new(wordcraft_doc::Document::from_text(
                "Name\tAge\nZoe\t9\nBea\t2\nTotal\t",
            )),
            "Files",
        );
        window.set_title(Some("Leaf Files48"));
        window.present();
        act(&window, "rename-file");
        glib::timeout_future(std::time::Duration::from_millis(400)).await;
        assert!(window.visible_dialog().is_none(), "there is no file yet");

        let first = folder.join("first.docx");
        assert!(save_to(&ui, &first));
        ui.document_box.grab_focus();
        act(&window, "rename-file");
        dialog(&window, "rename-file").await;
        // The script types the new name over the selected one.
        eprintln!("FILES48_READY rename");
        let renamed = folder.join("renamed.docx");
        until("the new name", || renamed.is_file() && !first.exists()).await;
        until("the dialog to close", || window.visible_dialog().is_none()).await;
        assert_eq!(document_path(&ui), Some(renamed.clone()));
        assert_eq!(*ui.document_name.borrow(), "renamed.docx");
        assert!(!ui.dirty.get());
        assert!(save_to(&ui, &renamed) && !first.exists());

        {
            let mut current = ui.current.borrow_mut();
            let session = &mut current.as_mut().unwrap().session;
            session.run("select.all", &serde_json::json!({})).unwrap();
        }
        act(&window, "text-to-table");
        let sorted = |expected: &str| {
            let text = body(&ui);
            let words: Vec<_> = text.split_whitespace().collect();
            words.join(" ") == expected
        };
        until("the table", || {
            ui.current
                .borrow()
                .as_ref()
                .is_some_and(|d| wordcraft_gnome::tables::in_table(&d.session))
        })
        .await;
        table_data::show_sort(&ui, &window);
        dialog(&window, "sort-table").await;
        eprintln!("FILES48_READY sort");
        glib::timeout_future(std::time::Duration::from_millis(900)).await;
        let sort = window.visible_dialog().unwrap();
        find_widget(sort.upcast_ref::<gtk::Widget>(), "sort-table-apply")
            .and_then(|w| w.downcast::<gtk::Button>().ok())
            .unwrap()
            .emit_clicked();
        until("the sorted rows", || sorted("Name Age Bea 2 Total Zoe 9")).await;
        until("the sort to close", || window.visible_dialog().is_none()).await;

        let tables = || ui.current.borrow().as_ref().unwrap().session.doc.body.len();
        let before = tables();
        act(&window, "duplicate");
        until("the duplicate", || host.tabs.n_pages() == 2).await;
        let copy = selected_ui(&host).unwrap();
        assert!(!Rc::ptr_eq(&copy, &ui) && copy.dirty.get());
        assert_eq!(document_path(&copy), None);
        assert_eq!(body(&copy), body(&ui));
        file_actions::insert_document(&copy, &renamed);
        until("the inserted document", || {
            body(&copy).matches("Zoe").count() == 2
        })
        .await;
        assert_eq!(tables(), before, "the original is untouched");
        eprintln!("FILES48_READY copy");
        glib::timeout_future(std::time::Duration::from_millis(1200)).await;

        eprintln!("FILES48_UI_OK");
        std::process::exit(0);
    });
}
