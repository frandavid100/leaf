//! Another program changes the open file: the notice, reloading, the question before Save
//! writes over it, and automatic saving, which never does.
use super::*;
use notices::Kind;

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
        let text = |session: &Session| session.doc.plain_text(wordcraft_doc::StoryRef::Body);
        let on_disk = || text(&open_document(&path).unwrap());
        let shown = || text(&ui.current.borrow().as_ref().unwrap().session);
        let type_in = |text: &str| {
            assert!(tools_change(&ui, |s| {
                // Reloading keeps the caret where it was; the text goes at the start.
                s.sel = Session::new(s.doc.clone()).sel;
                s.run("text.insert", &serde_json::json!({"text": text}))
                    .map(|_| ())
                    .map_err(|e| e.to_string())
            }));
            assert!(ui.dirty.get());
        };
        let act = |name: &str| {
            gio::prelude::ActionGroupExt::activate_action(&window, name, None);
        };
        let reload = || {
            let banner = ui.notices.banner();
            banner.emit_by_name::<()>("button-clicked", &[]);
        };
        let changed = || ui.notices.shows(Kind::Changed);
        let pause = || glib::timeout_future(std::time::Duration::from_millis(1200));
        // Answer the question with this widget name; `None` when it must not appear.
        let answer = async |name: &str, response: &str| {
            until(name, || {
                window
                    .visible_dialog()
                    .is_some_and(|dialog| dialog.widget_name() == name)
            })
            .await;
            eprintln!("DISK392_READY {name} {response}");
            pause().await;
            let dialog = window.visible_dialog().and_downcast::<adw::AlertDialog>();
            let dialog = dialog.unwrap();
            dialog.emit_by_name::<()>("response", &[&response]);
            dialog.force_close();
            until("the end of the question", || {
                !window
                    .visible_dialog()
                    .is_some_and(|dialog| dialog.widget_name() == name)
            })
            .await;
        };
        window.set_title(Some("Leaf Disk392"));
        window.present();
        write("Original");
        opened(&ui, open_document(&path).unwrap(), "shared.docx");
        reopen::shows_file(&ui, &path);

        // Leaf's own save is not another program's.
        type_in("Mine ");
        act("save");
        until("the file", || !ui.dirty.get()).await;
        pause().await;
        assert!(!changed());

        // Without changes, reloading asks nothing.
        write("Second version");
        until("the notice", changed).await;
        eprintln!("DISK392_READY notice");
        pause().await;
        reload();
        until("the second version", || shown() == "Second version").await;
        assert!(!changed() && !ui.dirty.get() && window.visible_dialog().is_none());

        // With changes, it asks first.
        type_in("Mine ");
        write("Third version");
        until("the notice", changed).await;
        reload();
        answer("reload-file", "cancel").await;
        assert!(shown() == "Mine Second version" && changed() && ui.dirty.get());

        // Neither Save nor saving before closing writes over it without asking.
        act("save");
        answer("file-changed", "cancel").await;
        let closed = Rc::new(Cell::new(false));
        let answered = closed.clone();
        ask_discard(&ui, &window, move || answered.set(true));
        pause().await;
        let question = window.visible_dialog().and_downcast::<adw::AlertDialog>();
        let question = question.unwrap();
        question.emit_by_name::<()>("response", &[&"save"]);
        question.force_close();
        answer("file-changed", "cancel").await;
        assert!(!closed.get() && ui.dirty.get());
        assert_eq!(on_disk(), "Third version");

        // Save a Copy asks for another place and leaves the file alone.
        let windows = || gtk::Window::list_toplevels().len();
        let before = windows();
        act("save");
        answer("file-changed", "copy").await;
        until("the save dialog", || windows() > before).await;
        for other in gtk::Window::list_toplevels() {
            if let Ok(other) = other.downcast::<gtk::FileChooserDialog>() {
                other.close();
            }
        }
        until("the end of the save dialog", || windows() == before).await;
        assert!(on_disk() == "Third version" && ui.dirty.get());

        act("save");
        answer("file-changed", "overwrite").await;
        until("the file", || !ui.dirty.get()).await;
        assert!(on_disk() == "Mine Second version" && !changed());

        // A file that can't be read does not cost the open document.
        type_in("Newer ");
        std::fs::write(&path, "half a file").unwrap();
        until("the notice", changed).await;
        reload();
        answer("reload-file", "overwrite").await;
        answer("open-failed", "close").await;
        assert!(shown() == "Newer Mine Second version" && ui.dirty.get());
        write("Fourth version");
        reload();
        answer("reload-file", "overwrite").await;
        until("the fourth version", || shown() == "Fourth version").await;
        assert!(!ui.dirty.get() && !changed());

        // Automatic saving waits for the user, and keeps the changes in a recovery copy.
        wordcraft_gnome::preferences::set_autosave_mode(2).unwrap();
        let kept = || {
            let root = wordcraft_gnome::preferences::recovery_root();
            let folders = std::fs::read_dir(root).into_iter().flatten().flatten();
            let files = folders.flat_map(|folder| std::fs::read_dir(folder.path()));
            files.flatten().flatten().any(|file| {
                std::fs::read_to_string(file.path()).is_ok_and(|text| text.contains("Kept"))
            })
        };
        type_in("Kept ");
        write("Fifth version");
        until("the notice", changed).await;
        until("the recovery copy", &kept).await;
        eprintln!("DISK392_READY paused");
        glib::timeout_future(std::time::Duration::from_secs(31)).await;
        assert!(on_disk() == "Fifth version" && ui.dirty.get());
        assert!(!ui.notices.shows(Kind::NotSaved));
        act("save");
        answer("file-changed", "overwrite").await;
        until("the file", || !ui.dirty.get()).await;
        assert!(!kept(), "the recovery copy is not needed now");

        // It goes on from there, and does not put back a file that was moved.
        type_in("Later ");
        until("automatic saving", || !ui.dirty.get()).await;
        assert_eq!(on_disk(), "Later Kept Fourth version");
        std::fs::rename(&path, folder.join("moved.docx")).unwrap();
        type_in("End ");
        until("the notice of a moved file", || {
            ui.notices.shows(Kind::NotSaved)
        })
        .await;
        assert!(!path.exists() && ui.dirty.get());
        eprintln!("DISK392_UI_OK");
        std::process::exit(0);
    });
}
