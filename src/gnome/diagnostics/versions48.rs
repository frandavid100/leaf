//! Protect a document with a password, open it again and compare two versions.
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
fn act(window: &ApplicationWindow, name: &str) {
    gio::prelude::ActionGroupExt::activate_action(window, name, None);
}
fn body(ui: &Ui) -> String {
    let current = ui.current.borrow();
    let session = &current.as_ref().unwrap().session;
    session.doc.plain_text(StoryRef::Body)
}
async fn dialog(window: &ApplicationWindow, name: &str) {
    until(name, || {
        window
            .visible_dialog()
            .is_some_and(|d| d.widget_name() == name)
    })
    .await;
    // Opening it takes a moment, and the script types in it.
    glib::timeout_future(std::time::Duration::from_millis(900)).await;
}

pub(in crate::gnome) fn run(ui: &Rc<Ui>, window: &ApplicationWindow, _app: &Application) {
    let (ui, window) = (ui.clone(), window.clone());
    let folder = PathBuf::from(std::env::var_os("LEAF48_FOLDER").expect("LEAF48_FOLDER"));
    glib::spawn_future_local(async move {
        let host = ui.host.upgrade().unwrap();
        opened(
            &ui,
            Session::new(wordcraft_doc::Document::from_text(
                "The river was wide\nNobody crossed it",
            )),
            "Versions",
        );
        window.set_title(Some("Leaf Versions48"));
        window.present();
        let earlier = folder.join("earlier.docx");
        let secret = folder.join("secret.docx");
        assert!(save_to(&ui, &earlier));
        file_actions::export(&ui, &folder.join("copy.html"), "html");
        assert!(folder.join("copy.html").is_file());
        assert_eq!(document_path(&ui), Some(earlier.clone()));

        assert!(tools_change(&ui, |s| {
            s.run("text.insert", &serde_json::json!({"text": "Yesterday: "}))
                .map(|_| ())
                .map_err(|e| e.to_string())
        }));
        comparison::compare(&host, &ui, &earlier);
        until("the comparison", || host.tabs.n_pages() == 2).await;
        let compared = selected_ui(&host).unwrap();
        assert!(!Rc::ptr_eq(&compared, &ui) && compared.dirty.get());
        assert_eq!(document_path(&compared), None);
        assert!(body(&compared).contains("Yesterday: The river"));
        glib::timeout_future(std::time::Duration::from_millis(900)).await;
        eprintln!("VERSIONS48_READY compare");
        glib::timeout_future(std::time::Duration::from_millis(1200)).await;
        host.tabs.set_selected_page(&host.tabs.nth_page(0));
        until("the first tab", || {
            selected_ui(&host).is_some_and(|selected| Rc::ptr_eq(&selected, &ui))
        })
        .await;

        act(&window, "protect-password");
        dialog(&window, "protect-password").await;
        eprintln!("VERSIONS48_READY protect");
        until("the password", || {
            let current = ui.current.borrow();
            let session = &current.as_ref().unwrap().session;
            session.password.is_some()
        })
        .await;
        until("the dialog to close", || window.visible_dialog().is_none()).await;
        assert!(save_to(&ui, &secret));
        assert!(wordcraft_gnome::open_document(&secret).is_err());

        passwords::ask(&host, &secret);
        dialog(&window, "open-password").await;
        eprintln!("VERSIONS48_READY wrong");
        // The first answer is wrong, so it asks again and stays closed.
        glib::timeout_future(std::time::Duration::from_millis(2500)).await;
        assert_eq!(host.tabs.n_pages(), 2);
        dialog(&window, "open-password").await;
        eprintln!("VERSIONS48_READY right");
        until("the protected document", || host.tabs.n_pages() == 3).await;
        let opened = selected_ui(&host).unwrap();
        assert!(body(&opened).starts_with("Yesterday"));
        assert_eq!(document_path(&opened), Some(secret.clone()));
        eprintln!("VERSIONS48_UI_OK");
        std::process::exit(0);
    });
}
