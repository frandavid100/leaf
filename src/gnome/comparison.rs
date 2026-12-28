//! Compare the document with an earlier version, in a tab of its own.
use super::*;

fn choose(host: &Rc<Workspace>, ui: &Rc<Ui>) {
    let dialog = gtk::FileDialog::new();
    dialog.set_title(wordcraft_gnome::t!("Choose the Earlier Version"));
    dialog.set_modal(true);
    let filter = gtk::FileFilter::new();
    filter.set_name(Some(wordcraft_gnome::t!("Documents")));
    for extension in ["docx", "odt"].into_iter().chain(wordcraft_gnome::IMPORTED) {
        filter.add_suffix(extension);
    }
    let filters = gio::ListStore::new::<gtk::FileFilter>();
    filters.append(&filter);
    dialog.set_filters(Some(&filters));
    if let Some(folder) = document_path(ui).as_deref().and_then(Path::parent) {
        dialog.set_initial_folder(Some(&gio::File::for_path(folder)));
    }
    let (weak_host, weak) = (Rc::downgrade(host), Rc::downgrade(ui));
    dialog.open(
        Some(&host.window),
        None::<&gio::Cancellable>,
        move |result| {
            let (Some(host), Some(ui)) = (
                weak_host.upgrade(),
                weak.upgrade().filter(|ui| !ui.closed.get()),
            ) else {
                return;
            };
            if let Some(path) = result.ok().and_then(|file| file.path()) {
                compare(&host, &ui, &path);
            }
        },
    );
}

pub(super) fn compare(host: &Rc<Workspace>, ui: &Rc<Ui>, earlier: &Path) {
    let result = match ui.current.borrow().as_ref() {
        Some(doc) => wordcraft_gnome::comparison::compare(earlier, &doc.session),
        None => return,
    };
    let session = match result {
        Ok((_, 0)) => {
            ui.toasts.add_toast(Toast::new(wordcraft_gnome::t!(
                "The two versions have the same content"
            )));
            return;
        }
        Ok((session, _)) => session,
        Err(error) => {
            ui.toasts.add_toast(Toast::new(&error));
            return;
        }
    };
    let Some(app) = host_app(host) else { return };
    let name = ui.document_name.borrow().clone();
    let stem = Path::new(&name).file_stem().unwrap_or_default();
    let label = format!(
        "{} — {}",
        stem.to_string_lossy(),
        wordcraft_gnome::t!("Comparison")
    );
    build_tab(
        &app,
        host,
        false,
        true,
        false,
        false,
        false,
        false,
        false,
        Some((session, label)),
    );
    if let Some(tab) = selected_ui(host).filter(|tab| !Rc::ptr_eq(tab, ui)) {
        // Nothing of it is on disk yet, so closing the tab must ask.
        tab.dirty.set(true);
        sync_tab(&tab);
        if let Some(review) = tab.review.borrow().as_ref() {
            review.show(Some(ReviewKind::Change));
        }
    }
}

pub(super) fn install(host: &Rc<Workspace>) {
    window_action(host, "compare", |h| {
        if let Some(ui) = selected_ui(h) {
            choose(h, &ui);
        }
    });
}
