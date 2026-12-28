//! Dates, symbols, templates, PDF pages, full screen and the font of new documents.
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
pub(super) fn find_all(root: &gtk::Widget, found: &mut dyn FnMut(&gtk::Widget)) {
    found(root);
    let mut child = root.first_child();
    while let Some(widget) = child {
        find_all(&widget, found);
        child = widget.next_sibling();
    }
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
        opened(
            &ui,
            Session::new(wordcraft_doc::Document::from_text("start")),
            "Insert",
        );
        window.set_title(Some("Leaf Insert48"));
        window.present();
        ui.document_box.grab_focus();
        glib::timeout_future(std::time::Duration::from_millis(400)).await;

        eprintln!("INSERT48_READY symbol");
        let symbols = dialog(&window, "insert-symbol-dialog").await;
        let mut arrow = None;
        find_all(symbols.upcast_ref(), &mut |widget| {
            if let Some(button) = widget.downcast_ref::<gtk::Button>()
                && button.label().as_deref() == Some("→")
            {
                arrow = Some(button.clone());
            }
        });
        arrow.expect("the arrow").emit_clicked();
        until("the symbol", || body(&ui) == "→start").await;
        until("the symbols to close", || window.visible_dialog().is_none()).await;
        assert!(ui.document_box.has_focus());
        assert_eq!(wordcraft_gnome::preferences::recent_symbols(), ["→"]);

        eprintln!("INSERT48_READY date");
        let dates = dialog(&window, "insert-date-dialog").await;
        let mut rows = Vec::new();
        find_all(dates.upcast_ref(), &mut |widget| {
            if let Some(row) = widget.downcast_ref::<adw::ActionRow>() {
                rows.push(row.clone());
            }
        });
        assert_eq!(rows.len(), 6);
        let text = rows[1].title().to_string();
        adw::prelude::ActionRowExt::activate(&rows[1]);
        until("the date", || body(&ui) == format!("→{text}start")).await;
        until("the dates to close", || window.visible_dialog().is_none()).await;

        // The test display has no window manager to honour the request itself.
        let pressed = Rc::new(Cell::new(false));
        let seen = pressed.clone();
        let action = window.lookup_action("fullscreen").unwrap();
        let action = action.downcast::<gio::SimpleAction>().unwrap();
        action.connect_activate(move |_, _| seen.set(true));
        eprintln!("INSERT48_READY fullscreen");
        until("F11", || pressed.get()).await;

        let template = folder.join("letter.dotx");
        template_save::write(&ui, &template);
        assert!(template.is_file());
        assert!(document_path(&ui).is_none(), "the document has no file yet");

        for _ in 0..2 {
            insert_break(&ui, "page");
        }
        gtk::prelude::ActionGroupExt::activate_action(&window, "export", None);
        let pages = dialog(&window, "export-dialog").await;
        let entry = find_widget(&pages, "pdf-page-list")
            .and_downcast::<gtk::Entry>()
            .unwrap();
        let alert = pages.clone().downcast::<adw::AlertDialog>().unwrap();
        // The pages are only a choice for PDF.
        let format = find_widget(&pages, "export-format")
            .and_downcast::<gtk::DropDown>()
            .unwrap();
        assert!(entry.is_mapped());
        format.set_selected(1);
        assert!(!entry.is_mapped());
        format.set_selected(0);
        assert!(entry.is_mapped());
        for (text, valid) in [("4", false), ("2-", false), ("1,3", true)] {
            entry.set_text(text);
            assert_eq!(alert.is_response_enabled("next"), valid, "{text}");
        }
        let some = find_widget(&pages, "pdf-some-pages")
            .and_downcast::<gtk::CheckButton>()
            .unwrap();
        assert!(some.is_active());
        pages.close();
        let pdf = folder.join("pages.pdf");
        let doc = ui.current.borrow().as_ref().unwrap().session.doc.clone();
        pdf_dialog::run_export(&ui, doc, None, pdf.clone(), Some("1,3".into()), false);
        until("the PDF", || pdf.is_file()).await;
        until("the pages to close", || window.visible_dialog().is_none()).await;

        let preferences = show_preferences(&window);
        glib::timeout_future(std::time::Duration::from_millis(900)).await;
        open_preferences(&preferences, "preferences-new-documents");
        glib::timeout_future(std::time::Duration::from_millis(900)).await;
        let size = find_widget(&preferences, "preferences-document-font-size")
            .and_downcast::<adw::SpinRow>()
            .unwrap();
        size.grab_focus();
        eprintln!("INSERT48_READY preferences");
        glib::timeout_future(std::time::Duration::from_millis(900)).await;
        assert!(wordcraft_gnome::preferences::document_font().is_none());
        size.set_value(15.0);
        let chosen = wordcraft_gnome::preferences::document_font().unwrap();
        assert_eq!(chosen.1, 15.0);
        let reset = find_widget(&preferences, "preferences-document-font-reset")
            .and_downcast::<gtk::Button>()
            .unwrap();
        reset.emit_clicked();
        assert!(wordcraft_gnome::preferences::document_font().is_none());
        assert_ne!(size.value(), 15.0);
        preferences.force_close();
        eprintln!("INSERT48_UI_OK");
        std::process::exit(0);
    });
}
