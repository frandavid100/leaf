//! Resume, reopen a closed tab, find next, go to page, text files and dropped documents.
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
fn block(ui: &Ui) -> u32 {
    let current = ui.current.borrow();
    current.as_ref().unwrap().session.sel.focus.path.0[0]
}
fn caret_in_view(ui: &Ui) -> bool {
    let adjustment = ui.scroll.vadjustment();
    caret_y(ui).is_some_and(|y| {
        y > adjustment.value() && y < adjustment.value() + adjustment.page_size() - 20.0
    })
}

pub(in crate::gnome) fn run(ui: &Rc<Ui>, window: &ApplicationWindow, _app: &Application) {
    let (ui, window) = (ui.clone(), window.clone());
    let folder = PathBuf::from(std::env::var_os("LEAF48_FOLDER").expect("LEAF48_FOLDER"));
    glib::spawn_future_local(async move {
        let host = ui.host.upgrade().unwrap();
        let long = folder.join("long.docx");
        let text = (0..300)
            .map(|i| {
                if i % 100 == 50 {
                    "needle".into()
                } else {
                    format!("line {i}")
                }
            })
            .collect::<Vec<_>>();
        let mut session = Session::new(wordcraft_doc::Document::from_text(&text.join("\n")));
        wordcraft_gnome::saving::save(&mut session, &long).unwrap();
        std::fs::write(folder.join("notes.txt"), "plain needle\n").unwrap();

        window.set_title(Some("Leaf Finding48"));
        window.present();
        open_path(&host, &long);
        until("the long document", || {
            selected_ui(&host).is_some_and(|ui| *ui.document_name.borrow() == "long.docx")
        })
        .await;
        let ui = selected_ui(&host).unwrap();
        ui.document_box.grab_focus();
        glib::timeout_future(std::time::Duration::from_millis(400)).await;

        // tools/finding48-pointer-test.sh presses the keys and drags the file.
        eprintln!("FINDING48_READY page");
        until("Go to Page", || {
            ui.current.borrow().as_ref().unwrap().active == 2 && block(&ui) > 50
        })
        .await;
        until("the document to take the focus", || {
            ui.document_box.has_focus()
        })
        .await;

        ui.search
            .borrow()
            .as_ref()
            .unwrap()
            .query
            .set_text("needle");
        selected_command(&ui, "docStart", false);
        eprintln!("FINDING48_READY next");
        until("F3 twice", || block(&ui) == 150).await;
        assert!(caret_in_view(&ui));
        assert!(!ui.search.borrow().as_ref().unwrap().toggle.is_active());
        eprintln!("FINDING48_READY previous");
        until("Ctrl+Shift+F3", || block(&ui) == 50).await;
        eprintln!("FINDING48_READY again");
        until("F3", || block(&ui) == 150).await;
        eprintln!("FINDING48_READY back");
        until("Shift+F3", || block(&ui) == 50).await;
        assert!(!ui.dirty.get(), "Shift+F3 leaves the letters of a match");
        eprintln!("FINDING48_READY forward");
        until("F3 again", || block(&ui) == 150).await;

        blank_tab(&host_app(&host).unwrap(), &host);
        let page = ui.tab_page.borrow().clone().unwrap();
        host.tabs.close_page(&page);
        until("the tab to close", || ui.closed.get()).await;
        let blank = selected_ui(&host).unwrap();
        blank.document_box.grab_focus();
        glib::timeout_future(std::time::Duration::from_millis(400)).await;
        eprintln!("FINDING48_READY reopen");
        until("Ctrl+Shift+T", || {
            selected_ui(&host).is_some_and(|ui| *ui.document_name.borrow() == "long.docx")
        })
        .await;
        let ui = selected_ui(&host).unwrap();
        assert_eq!(block(&ui), 150, "the caret returns to its place");
        until("the view to show the caret", || caret_in_view(&ui)).await;
        assert!(!ui.dirty.get());

        eprintln!("FINDING48_READY drop");
        until("the dropped file", || {
            selected_ui(&host).is_some_and(|ui| *ui.document_name.borrow() == "notes.txt")
        })
        .await;
        let ui = selected_ui(&host).unwrap();
        {
            let current = ui.current.borrow();
            let session = &current.as_ref().unwrap().session;
            assert!(
                session
                    .doc
                    .plain_text(StoryRef::Body)
                    .starts_with("plain needle")
            );
            assert_eq!(session.path, None);
        }
        let request = SaveRequest::new(&ui, document_path(&ui).as_deref(), false);
        assert_eq!(request.name, "notes.docx");
        assert_eq!(host.tabs.n_pages(), 2, "the open document stays");
        eprintln!("FINDING48_UI_OK");
        std::process::exit(0);
    });
}
