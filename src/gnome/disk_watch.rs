//! Another program changed the open file: a notice above the pages with Reload, and a question
//! before Save writes over it. The design and its words are those of posy-ui's `FileWatch`,
//! the same in Leaf, Stem and Petal.
use super::*;
use notices::Kind;
use wordcraft_gnome::saving::{self, OnDisk};
use wordcraft_gnome::t;

/// Another program can write in several goes: wait until it stops.
const QUIET: std::time::Duration = std::time::Duration::from_millis(500);

#[derive(Default)]
pub(super) struct Watch {
    monitor: RefCell<Option<gio::FileMonitor>>,
    wait: RefCell<Option<glib::SourceId>>,
    /// The notice says that automatic saving is paused.
    paused: Cell<bool>,
    reloading: Cell<bool>,
}

impl Watch {
    pub(super) fn stop(&self) {
        if let Some(monitor) = self.monitor.take() {
            monitor.cancel();
        }
        if let Some(wait) = self.wait.take() {
            wait.remove();
        }
    }
}

/// The document's file is another one from now on.
pub(super) fn follow(ui: &Rc<Ui>, path: Option<&Path>) {
    ui.disk.stop();
    let Some(path) = path.filter(|_| !ui.closed.get()) else {
        return;
    };
    // What changes is the file itself, not a link to it.
    let real = path.canonicalize().unwrap_or_else(|_| path.to_path_buf());
    let Ok(monitor) = gio::File::for_path(real).monitor_file(
        gio::FileMonitorFlags::WATCH_MOVES,
        None::<&gio::Cancellable>,
    ) else {
        return;
    };
    let weak = Rc::downgrade(ui);
    monitor.connect_changed(move |_, _, _, _| {
        let Some(ui) = weak.upgrade().filter(|ui| !ui.closed.get()) else {
            return;
        };
        if let Some(wait) = ui.disk.wait.take() {
            wait.remove();
        }
        let weak = Rc::downgrade(&ui);
        let wait = glib::timeout_add_local_once(QUIET, move || {
            if let Some(ui) = weak.upgrade().filter(|ui| !ui.closed.get()) {
                ui.disk.wait.take();
                check(&ui);
            }
        });
        ui.disk.wait.replace(Some(wait));
    });
    ui.disk.monitor.replace(Some(monitor));
}

/// Look at every document of the window: not all folders tell of their changes.
pub(super) fn install(host: &Rc<Workspace>) {
    let weak = Rc::downgrade(host);
    host.window.connect_is_active_notify(move |window| {
        let Some(host) = weak.upgrade().filter(|_| window.is_active()) else {
            return;
        };
        let docs: Vec<_> = host
            .docs
            .borrow()
            .iter()
            .map(|(_, ui)| ui.clone())
            .collect();
        for ui in docs.iter().filter(|ui| !ui.closed.get()) {
            check(ui);
        }
    });
}

fn saves_itself(path: &Path) -> bool {
    wordcraft_gnome::preferences::autosave_mode() == 2 && !wordcraft_gnome::is_imported(path)
}

/// Whether the notice says what automatic saving does now.
pub(super) fn is_current(ui: &Ui) -> bool {
    !ui.notices.shows(Kind::Changed)
        || document_path(ui).is_some_and(|path| ui.disk.paused.get() == saves_itself(&path))
}

/// Look at the disk, and show or hide the notice. True if another program changed the file.
pub(super) fn check(ui: &Rc<Ui>) -> bool {
    let path = document_path(ui).filter(|path| {
        ui.current
            .borrow()
            .as_ref()
            .is_some_and(|doc| saving::on_disk(&doc.session, path) == OnDisk::Changed)
    });
    let Some(path) = path else {
        ui.notices.hide(Kind::Changed);
        return false;
    };
    let paused = saves_itself(&path);
    if !ui.notices.shows(Kind::Changed) || ui.disk.paused.get() != paused {
        ui.disk.paused.set(paused);
        let text = if paused {
            t!("Another program has changed this file. Automatic saving is paused.")
        } else {
            t!("Another program has changed this file")
        };
        ui.notices
            .show(Kind::Changed, text.into(), t!("Reload"), ask_reload);
    }
    true
}

enum Answer {
    Cancel,
    Overwrite,
    Copy,
}

fn ask(
    ui: &Rc<Ui>,
    parent: &ApplicationWindow,
    widget_name: &str,
    [title, body, overwrite]: [&str; 3],
    answer: impl FnOnce(Option<(&Rc<Ui>, &ApplicationWindow)>, Answer) + 'static,
) {
    let name = ui.document_name.borrow().clone();
    let dialog = adw::AlertDialog::new(
        Some(&wordcraft_gnome::i18n::interpolate(
            title,
            &[("name", name)],
        )),
        Some(body),
    );
    dialog.set_widget_name(widget_name);
    dialog.add_response("cancel", t!("Cancel"));
    dialog.add_response("overwrite", overwrite);
    dialog.add_response("copy", t!("Save a Copy…"));
    dialog.set_response_appearance("overwrite", adw::ResponseAppearance::Destructive);
    dialog.set_response_appearance("copy", adw::ResponseAppearance::Suggested);
    dialog.set_default_response(Some("copy"));
    dialog.set_close_response("cancel");
    let (weak, window) = (Rc::downgrade(ui), parent.downgrade());
    let path = document_path(ui);
    let once = RefCell::new(Some(answer));
    dialog.connect_response(None, move |_, response| {
        let Some(answer) = once.borrow_mut().take() else {
            return;
        };
        let (Some(ui), Some(window)) = (weak.upgrade(), window.upgrade()) else {
            answer(None, Answer::Cancel);
            return;
        };
        // The question was about that file.
        let same = !ui.closed.get() && document_path(&ui) == path;
        let choice = match response {
            "overwrite" if same => Answer::Overwrite,
            "copy" if same => Answer::Copy,
            _ => Answer::Cancel,
        };
        answer(Some((&ui, &window)), choice);
    });
    dialog.present(Some(parent));
}

/// Save asks before it loses what another program wrote. `done` comes back if it need not ask;
/// otherwise the save goes on from the answer.
pub(super) fn confirm(
    ui: &Rc<Ui>,
    parent: &ApplicationWindow,
    path: &Path,
    done: Box<dyn FnOnce(bool)>,
) -> Option<Box<dyn FnOnce(bool)>> {
    if !check(ui) {
        return Some(done);
    }
    let path = path.to_path_buf();
    ask(
        ui,
        parent,
        "file-changed",
        [
            t!("Overwrite “{name}”?"),
            t!(
                "Another program has changed the file since you opened it. If you overwrite it, those changes will be lost. Save a copy to keep both versions."
            ),
            t!("Overwrite"),
        ],
        move |place, answer| match (place, answer) {
            (Some((ui, window)), Answer::Overwrite) => save_in_place(ui, window, &path, done),
            (Some((ui, window)), Answer::Copy) => save_document_result(ui, window, true, done),
            (place, _) => {
                if let Some((ui, _)) = place {
                    cancel_tab_close(ui);
                }
                done(false);
            }
        },
    );
    None
}

fn ask_reload(ui: &Rc<Ui>) {
    let Some(host) = ui.host.upgrade() else {
        return;
    };
    show_unsaved_changes(ui);
    if !ui.dirty.get() {
        reload(ui);
        return;
    }
    ask(
        ui,
        &host.window,
        "reload-file",
        [
            t!("Reload “{name}”?"),
            t!("The changes you have not saved will be lost. Save a copy to keep them."),
            t!("Discard and Reload"),
        ],
        |place, answer| match (place, answer) {
            (Some((ui, _)), Answer::Overwrite) => reload(ui),
            (Some((ui, window)), Answer::Copy) => {
                save_document(ui, window, true, Box::new(|| {}));
            }
            _ => {}
        },
    );
}

/// Read the whole file before letting go of the document: if it can't be read, that one stays.
fn reload(ui: &Rc<Ui>) {
    let (Some(host), Some(path)) = (ui.host.upgrade(), document_path(ui)) else {
        return;
    };
    if ui.disk.reloading.replace(true) {
        return;
    }
    let name = path
        .file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned();
    let task = progress::Task::start(
        &host,
        &wordcraft_gnome::i18n::interpolate(t!("Opening “{name}”…"), &[("name", name.clone())]),
    );
    let password = ui.current.borrow().as_ref().and_then(|doc| {
        let password = doc.session.password.as_ref();
        password.map(|password| password.as_str().to_owned())
    });
    let identity = document_identity(ui);
    let (weak, host) = (Rc::downgrade(ui), Rc::downgrade(&host));
    glib::spawn_future_local(async move {
        let source = path.clone();
        let result = gio::spawn_blocking(move || {
            wordcraft_gnome::open_protected(&source, password.as_deref())
        })
        .await;
        let cancelled = task.finish();
        let (Some(ui), Some(host)) = (weak.upgrade(), host.upgrade()) else {
            return;
        };
        ui.disk.reloading.set(false);
        if cancelled || ui.closed.get() {
            return;
        }
        let session = match result {
            Ok(Ok(session)) => session,
            Ok(Err(error)) => return show_open_error(&host, &name, &error),
            Err(_) => {
                let error = t!("The file is damaged or has content that Leaf cannot read.");
                return show_open_error(&host, &name, error);
            }
        };
        if document_identity(&ui) != identity || document_path(&ui).as_ref() != Some(&path) {
            // Written while the file was being read: nobody agreed to lose that.
            ui.toasts.add_toast(toast(t!(
                "The document has changed; open this dialog again."
            )));
            return;
        }
        if let Some(doc) = ui.current.borrow_mut().as_mut() {
            wordcraft_gnome::places::remember(&doc.session, &path);
            doc.session.discard_recovery_copy();
            doc.session.finish_recovery();
        }
        opened(&ui, session, &name);
        reopen::shows_file(&ui, &path);
        check(&ui);
        ui.document_box.grab_focus();
    });
}
