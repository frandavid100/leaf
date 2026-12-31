//! Automatic saving never writes over what another program did to the file.
use super::*;

async fn until(what: &str, done: impl Fn() -> bool) {
    for _ in 0..1800 {
        if done() {
            return;
        }
        glib::timeout_future(std::time::Duration::from_millis(25)).await;
    }
    panic!("timed out waiting for {what}");
}

pub(in crate::gnome) fn run(ui: &Rc<Ui>, window: &ApplicationWindow, _app: &Application) {
    let (ui, window) = (ui.clone(), window.clone());
    let folder = PathBuf::from(std::env::var_os("LEAF392_FOLDER").expect("LEAF392_FOLDER"));
    glib::spawn_future_local(async move {
        let path = folder.join("shared.docx");
        let write = |text: &str| {
            let mut source = Session::new(wordcraft_doc::Document::from_text(text));
            wordcraft_gnome::saving::save(&mut source, &path).unwrap();
        };
        let on_disk = || {
            let session = open_document(&path).unwrap();
            session.doc.plain_text(wordcraft_doc::StoryRef::Body)
        };
        let type_in = |text: &str| {
            assert!(tools_change(&ui, |s| s
                .run("text.insert", &serde_json::json!({"text": text}))
                .map(|_| ())
                .map_err(|e| e.to_string())));
            assert!(ui.dirty.get());
        };
        window.set_title(Some("Leaf Disk392"));
        window.present();
        write("Original");
        opened(&ui, open_document(&path).unwrap(), "shared.docx");
        reopen::shows_file(&ui, &path);
        wordcraft_gnome::preferences::set_autosave_mode(2).unwrap();

        type_in("Mine ");
        write("Written by another program");
        until("the next automatic save", || {
            !ui.dirty.get() || ui.autosave_error.borrow().is_some()
        })
        .await;
        assert_eq!(on_disk(), "Written by another program");
        assert!(ui.dirty.get());

        // The changes that are not in the file are in a recovery copy.
        let kept = || {
            let root = wordcraft_gnome::preferences::recovery_root();
            let folders = std::fs::read_dir(root).into_iter().flatten().flatten();
            let files = folders.flat_map(|folder| std::fs::read_dir(folder.path()));
            files.flatten().flatten().any(|file| {
                std::fs::read_to_string(file.path()).is_ok_and(|text| text.contains("Mine"))
            })
        };
        until("the recovery copy", &kept).await;
        // It keeps saying so between one attempt and the next.
        assert!(ui.autosave_error.borrow().is_some());
        eprintln!("DISK392_READY paused");
        glib::timeout_future(std::time::Duration::from_millis(1500)).await;

        // Saving is the user's decision, and automatic saving goes on from there.
        gio::prelude::ActionGroupExt::activate_action(&window, "save", None);
        until("the file", || !ui.dirty.get()).await;
        assert_eq!(on_disk(), "Mine Original");
        assert!(!kept(), "the recovery copy is not needed now");
        until("the end of the notice", || {
            ui.autosave_error.borrow().is_none()
        })
        .await;
        type_in("Later ");
        until("automatic saving", || !ui.dirty.get()).await;
        assert_eq!(on_disk(), "Mine Later Original");
        eprintln!("DISK392_UI_OK");
        std::process::exit(0);
    });
}
