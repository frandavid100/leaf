//! Opening files once, recent documents, the window title, word count and word keys.
use super::*;

async fn settle() {
    glib::timeout_future(std::time::Duration::from_millis(400)).await;
}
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
    let doc = &current.as_ref().unwrap().session.doc;
    doc.plain_text(wordcraft_doc::StoryRef::Body)
}
fn recent_labels() -> Vec<String> {
    let list = recent::menu().item_link(0, "section").unwrap();
    (0..list.n_items())
        .map(|i| {
            list.item_attribute_value(i, "label", None)
                .unwrap()
                .get::<String>()
                .unwrap()
        })
        .collect()
}

async fn files(host: &Rc<Workspace>, folder: &Path) {
    let (first, second) = (folder.join("first_draft.docx"), folder.join("second.odt"));
    for path in [&first, &second] {
        let mut session = Session::new(wordcraft_doc::Document::from_text("one two three"));
        wordcraft_gnome::saving::save(&mut session, path).unwrap();
    }
    // The first file takes the blank tab, the second gets its own.
    open_path(host, &first);
    settle().await;
    assert_eq!(host.tabs.n_pages(), 1);
    assert_eq!(
        host.window.title().unwrap(),
        "first_draft.docx — Leaf",
        "the window names its document"
    );
    let original = selected_ui(host).unwrap();
    open_path(host, &second);
    settle().await;
    assert_eq!(host.tabs.n_pages(), 2);
    assert_eq!(host.window.title().unwrap(), "second.odt — Leaf");

    // Opening the first again shows its tab, with any unsaved changes.
    apply_user_edit(&original, Edit::Insert("unsaved ".into()));
    open_path(host, &folder.join(".").join("first_draft.docx"));
    settle().await;
    assert_eq!(host.tabs.n_pages(), 2);
    assert!(Rc::ptr_eq(&selected_ui(host).unwrap(), &original));
    assert_eq!(host.window.title().unwrap(), "● first_draft.docx — Leaf");
    assert!(save_to(&original, &first));
    open_path(host, &first);
    settle().await;
    assert_eq!(host.tabs.n_pages(), 2, "saving keeps the tab recognized");

    // Another program's version is offered in the tab that shows the file.
    let mut other = Session::new(wordcraft_doc::Document::from_text("changed outside Leaf"));
    wordcraft_gnome::saving::save(&mut other, &first).unwrap();
    open_path(host, &first);
    settle().await;
    assert_eq!(host.tabs.n_pages(), 2);
    let shown = selected_ui(host).unwrap();
    assert!(shown.notices.shows(notices::Kind::Changed));
    shown
        .notices
        .banner()
        .emit_by_name::<()>("button-clicked", &[]);
    until("the reloaded document", || {
        body(&shown) == "changed outside Leaf"
    })
    .await;
    assert!(!shown.notices.shows(notices::Kind::Changed));

    until("the recent documents", || recent_labels().len() == 2).await;
    let labels = recent_labels();
    assert!(
        labels.contains(&"first__draft.docx".to_owned()),
        "{labels:?}"
    );
    std::fs::remove_file(&second).unwrap();
    recent::remember(&first);
    until("the missing file to leave the list", || {
        recent_labels().len() == 1
    })
    .await;
    recent::clear();
    until("the cleared list", || {
        recent_labels() == [wordcraft_gnome::t!("No Recent Documents")]
    })
    .await;
}

pub(in crate::gnome) fn run(ui: &Rc<Ui>, window: &ApplicationWindow, _app: &Application) {
    let (ui, window) = (ui.clone(), window.clone());
    glib::spawn_future_local(async move {
        let host = ui.host.upgrade().unwrap();
        let folder = std::env::temp_dir().join(format!("leaf-everyday-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        files(&host, &folder).await;
        std::fs::remove_dir_all(&folder).unwrap();

        // tools/everyday47-key-test.sh now presses the real keys.
        let ui = selected_ui(&host).unwrap();
        opened(
            &ui,
            Session::new(wordcraft_doc::Document::from_text("one two three")),
            "Keys",
        );
        window.set_title(Some("Leaf Everyday47"));
        window.present();
        ui.document_box.grab_focus();
        selected_command(&ui, "docEnd", false);
        settle().await;
        eprintln!("EVERYDAY47_READY back");
        until("Ctrl+Backspace", || body(&ui) == "one two ").await;
        selected_command(&ui, "docStart", false);
        eprintln!("EVERYDAY47_READY forward");
        until("Ctrl+Delete", || body(&ui) == "two ").await;
        selected_command(&ui, "docEnd", false);
        eprintln!("EVERYDAY47_READY break");
        until("Ctrl+Return", || {
            ui.current.borrow().as_ref().unwrap().sizes.len() == 2
        })
        .await;
        settle().await;
        eprintln!("EVERYDAY47_READY count");
        until("Ctrl+Shift+G", || window.visible_dialog().is_some()).await;
        let dialog = window.visible_dialog().unwrap();
        assert_eq!(dialog.widget_name(), "word-count-dialog");
        let value = |name: &str| {
            find_widget(&dialog, name)
                .and_downcast::<gtk::Label>()
                .unwrap()
                .text()
        };
        assert_eq!(value("word-count-document-words"), "1");
        assert_eq!(value("word-count-document-pages"), "2");
        assert!(find_widget(&dialog, "word-count-selection-words").is_none());
        eprintln!("EVERYDAY47_UI_OK");
        std::process::exit(0);
    });
}
