//! Markdown and RTF files are saved in place, asking first about what would be left out.
use super::*;

async fn until(what: &str, done: impl Fn() -> bool) {
    for _ in 0..1600 {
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

pub(in crate::gnome) fn run(ui: &Rc<Ui>, window: &ApplicationWindow, _app: &Application) {
    let (ui, window) = (ui.clone(), window.clone());
    let folder = PathBuf::from(std::env::var_os("LEAF49_FOLDER").expect("LEAF49_FOLDER"));
    glib::spawn_future_local(async move {
        let run = |command: &str, args: serde_json::Value| {
            assert!(tools_change(&ui, |s| s
                .run(command, &args)
                .map(|_| ())
                .map_err(|e| e.to_string())));
        };
        let asked = || {
            window
                .visible_dialog()
                .filter(|dialog| dialog.widget_name() == "simple-format")
        };
        let pause = || glib::timeout_future(std::time::Duration::from_millis(600));
        window.set_title(Some("Leaf Simple49"));
        window.present();
        for name in ["notes.md", "notes.rtf"] {
            let path = folder.join(name);
            let mut source = Session::new(wordcraft_doc::Document::from_text("First line\nSecond"));
            wordcraft_gnome::saving::save(&mut source, &path).unwrap();
            opened(&ui, open_document(&path).unwrap(), name);
            reopen::shows_file(&ui, &path);
            let text = || {
                let session = open_document(&path).unwrap();
                session.doc.plain_text(wordcraft_doc::StoryRef::Body)
            };

            // Nothing to lose, nothing to ask.
            run("text.insert", serde_json::json!({"text": "New "}));
            assert!(ui.dirty.get());
            act(&window, "save");
            until("the file", || !ui.dirty.get()).await;
            assert!(window.visible_dialog().is_none());
            assert!(text().starts_with("New First line"), "{name}");
            assert_eq!(document_path(&ui), Some(path.clone()));

            // Automatic saving leaves the file alone, and says so.
            if name == "notes.rtf" {
                wordcraft_gnome::preferences::set_autosave_mode(2).unwrap();
                run("insert.equation", serde_json::json!({"linear": "y^2"}));
                until("the first check", || ui.autosave_error.borrow().is_some()).await;
                let before = std::fs::read(&path).unwrap();
                for _ in 0..33 {
                    glib::timeout_future(std::time::Duration::from_secs(1)).await;
                }
                assert!(ui.dirty.get() && ui.autosave_error.borrow().is_some());
                assert_eq!(std::fs::read(&path).unwrap(), before);
                wordcraft_gnome::preferences::set_autosave_mode(1).unwrap();
            }

            // An equation has no place in either format.
            run("caret.docEnd", serde_json::json!({}));
            run("insert.equation", serde_json::json!({"linear": "x^2"}));
            run("caret.docStart", serde_json::json!({}));
            run("text.insert", serde_json::json!({"text": "Newer "}));
            act(&window, "save");
            until("the question", || asked().is_some()).await;
            pause().await;
            eprintln!("SIMPLE49_READY {name}");
            until("Escape", || window.visible_dialog().is_none()).await;
            pause().await;
            assert!(ui.dirty.get() && !text().contains("Newer"));

            act(&window, "save");
            until("the question", || asked().is_some()).await;
            pause().await;
            let dialog = asked().and_downcast::<adw::AlertDialog>().unwrap();
            dialog.emit_by_name::<()>("response", &[&"save"]);
            until("the file", || !ui.dirty.get()).await;
            assert!(text().contains("Newer"));
            dialog.force_close();
            until("the end of the question", || {
                window.visible_dialog().is_none()
            })
            .await;

            // The same loss is not asked about again.
            run("text.insert", serde_json::json!({"text": "Last "}));
            act(&window, "save");
            until("the file", || !ui.dirty.get()).await;
            assert!(window.visible_dialog().is_none() && text().contains("Last"));
        }
        let request = SaveRequest::new(&ui, Some(&folder.join("notes.rtf")));
        assert!(request.name.ends_with(".rtf"), "{}", request.name);
        eprintln!("SIMPLE49_UI_OK");
        std::process::exit(0);
    });
}
