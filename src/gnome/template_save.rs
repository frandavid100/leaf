//! Save a copy of the document as a template. The document keeps its own file.
use super::*;

pub(super) fn show(ui: &Rc<Ui>, parent: &ApplicationWindow) {
    let name = {
        let current = ui.current.borrow();
        let Some(doc) = current.as_ref() else { return };
        let path = document_path(ui);
        let name = wordcraft_gnome::save_name::suggestion(&doc.session, None, true);
        let stem = path.as_deref().unwrap_or(Path::new(&name)).file_stem();
        format!("{}.dotx", stem.unwrap_or_default().to_string_lossy())
    };
    let dialog = gtk::FileDialog::new();
    dialog.set_title(wordcraft_gnome::t!("Save as Template"));
    dialog.set_modal(true);
    let filter = gtk::FileFilter::new();
    filter.set_name(Some(wordcraft_gnome::t!("Templates (.dotx)")));
    filter.add_pattern("*.dotx");
    let filters = gio::ListStore::new::<gtk::FileFilter>();
    filters.append(&filter);
    dialog.set_filters(Some(&filters));
    dialog.set_initial_name(Some(&name));
    if let Some(folder) = wordcraft_gnome::templates::folder() {
        dialog.set_initial_folder(Some(&gio::File::for_path(folder)));
    }
    let weak = Rc::downgrade(ui);
    dialog.save(Some(parent), None::<&gio::Cancellable>, move |result| {
        let Some(ui) = weak.upgrade().filter(|ui| !ui.closed.get()) else {
            return;
        };
        let Ok(file) = result else { return };
        let Some(path) = file.path() else {
            ui.toasts
                .add_toast(Toast::new(wordcraft_gnome::t!("Choose a Local File")));
            return;
        };
        write(&ui, &path);
    });
}

pub(super) fn write(ui: &Rc<Ui>, path: &Path) {
    let result = match ui.current.borrow().as_ref() {
        Some(doc) => wordcraft_gnome::templates::save(&doc.session, path),
        None => return,
    };
    match result {
        Ok(()) => {
            ui.toasts
                .add_toast(Toast::new(wordcraft_gnome::t!("Template Saved")));
            templates::refresh_folders();
        }
        Err(error) => ui.toasts.add_toast(Toast::new(&error)),
    }
}
