//! Opening the font and language choosers leaves the keyboard in their search field (issue #402).
use super::*;

async fn until(what: &str, done: impl Fn() -> bool) {
    for _ in 0..800 {
        if done() {
            return;
        }
        glib::timeout_future(std::time::Duration::from_millis(25)).await;
    }
    panic!("timed out waiting for {what}");
}
async fn settle() {
    glib::timeout_future(std::time::Duration::from_millis(600)).await;
}

pub(in crate::gnome) fn run(ui: &Rc<Ui>, window: &ApplicationWindow, _app: &Application) {
    let (ui, window) = (ui.clone(), window.clone());
    glib::spawn_future_local(async move {
        window.set_title(Some("Leaf Chooser402"));
        window.present();
        let doc = || ui.current.borrow().as_ref().unwrap().session.doc.clone();
        let before = doc();
        let pop = format_bar::group_pop(&ui, "text");
        let tools = ui.text_tools.borrow().as_ref().unwrap().clone();
        let search = |page: &str| -> gtk::Editable {
            if page == "font" {
                ui.font_input.clone().upcast()
            } else {
                find_widget(&format_dock::body(&pop).unwrap(), "language-search")
                    .and_downcast()
                    .unwrap()
            }
        };
        // `tools/chooser402-key-test.sh` types after each READY, and then presses Escape.
        let typed = async |step: &str, page: &str, text: &str| {
            settle().await;
            eprintln!("CHOOSER402_READY {step} {text}");
            until(step, || search(page).text() == text).await;
            settle().await;
            assert_eq!(doc(), before, "{step}: searching never edits the document");
            eprintln!("CHOOSER402_TYPED {step}");
        };
        for width in [1280, 480] {
            window.set_default_size(width, 850);
            settle().await;
            settle().await;
            for (page, text) in [("font", "mono"), ("language", "deu")] {
                ui.document_box.grab_focus();
                format_bar::open_group(&ui, "text", Some(page));
                typed(&format!("{page}-{width}"), page, text).await;
                assert_eq!(format_dock::docked(&pop), width == 480);
                until("Escape", || !format_dock::shown(&pop)).await;
                search(page).set_text("");
            }
        }
        // From the button of the toolbar and from the first page of the panel.
        window.set_default_size(1280, 850);
        let order = wordcraft_gnome::preferences::toolbar("text")
            .into_iter()
            .map(|(id, _)| (id.clone(), id == "font"))
            .collect::<Vec<_>>();
        wordcraft_gnome::preferences::set_toolbar("text", &order).unwrap();
        ui.quick_tools.borrow().as_ref().unwrap().layout();
        settle().await;
        settle().await;
        let button = find_widget(&ui.format_toolbar, "format-quick-font")
            .and_downcast::<gtk::MenuButton>()
            .unwrap();
        assert!(button.is_mapped());
        button.grab_focus();
        button.popup();
        typed("toolbar", "font", "sans").await;
        until("Escape", || !format_dock::shown(&pop)).await;
        format_bar::open_group(&ui, "text", None);
        settle().await;
        find_widget(&pop, "text-font-property")
            .and_downcast::<gtk::Button>()
            .unwrap()
            .emit_clicked();
        typed("row", "font", "serif").await;
        until("Back", || {
            tools.stack.visible_child_name().as_deref() == Some("main")
        })
        .await;
        eprintln!("CHOOSER402_UI_OK");
        std::process::exit(0);
    });
}
