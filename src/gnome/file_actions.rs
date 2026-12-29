//! Rename the document's file, show its folder, duplicate it, or insert another document.
use super::*;

fn no_file(ui: &Ui) {
    ui.toasts.add_toast(Toast::new(wordcraft_gnome::t!(
        "Save the document first: it has no file yet."
    )));
}

fn show_rename(ui: &Rc<Ui>, parent: &ApplicationWindow) {
    let Some(path) = document_path(ui).filter(|path| path.is_file()) else {
        no_file(ui);
        return;
    };
    let dialog = adw::AlertDialog::new(Some(wordcraft_gnome::t!("Rename File")), None);
    dialog.set_widget_name("rename-file");
    let entry = gtk::Entry::new();
    entry.set_widget_name("rename-file-name");
    entry.set_text(&path.file_stem().unwrap_or_default().to_string_lossy());
    entry.set_activates_default(true);
    accessible_name(&entry, wordcraft_gnome::t!("File Name"));
    dialog.set_extra_child(Some(&entry));
    dialog.add_response("cancel", wordcraft_gnome::t!("Cancel"));
    dialog.add_response("rename", wordcraft_gnome::t!("Rename"));
    dialog.set_response_appearance("rename", adw::ResponseAppearance::Suggested);
    dialog.set_default_response(Some("rename"));
    dialog.set_close_response("cancel");
    dialog.set_focus(Some(&entry));
    let weak = dialog.downgrade();
    entry.connect_changed(move |entry| {
        if let Some(dialog) = weak.upgrade() {
            dialog.set_response_enabled("rename", !entry.text().trim().is_empty());
        }
    });
    let weak = Rc::downgrade(ui);
    dialog.connect_response(None, move |_, response| {
        let Some(ui) = weak.upgrade().filter(|ui| !ui.closed.get()) else {
            return;
        };
        // Autosave or Save As can have moved the document meanwhile.
        if response == "rename" && document_path(&ui).as_ref() == Some(&path) {
            rename(&ui, &path, &entry.text());
        }
        ui.document_box.grab_focus();
    });
    dialog.present(Some(parent));
}

fn rename(ui: &Rc<Ui>, path: &Path, name: &str) {
    let target = match wordcraft_gnome::save_name::rename(path, name) {
        Ok(target) if target == path => return,
        Ok(target) => target,
        Err(error) => {
            ui.toasts.add_toast(Toast::new(&error));
            return;
        }
    };
    for place in [&ui.save_path, &ui.source_path] {
        if place.borrow().as_deref() == Some(path) {
            place.replace(Some(target.clone()));
        }
    }
    if let Some(doc) = ui.current.borrow_mut().as_mut() {
        if doc.session.path.as_deref() == Some(path) {
            doc.session.path = Some(target.clone());
        }
        wordcraft_gnome::places::remember(&doc.session, &target);
    }
    let uri = gio::File::for_path(path).uri();
    let _ = gtk::RecentManager::default().remove_item(&uri);
    recent::remember(&target);
    ui.document_name.replace(
        target
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned(),
    );
    sync_tab(ui);
    ui.toasts
        .add_toast(Toast::new(wordcraft_gnome::t!("File Renamed")));
}

fn show_folder(ui: &Rc<Ui>, parent: &ApplicationWindow) {
    let Some(path) = document_path(ui) else {
        no_file(ui);
        return;
    };
    let launcher = gtk::FileLauncher::new(Some(&gio::File::for_path(path)));
    let weak = Rc::downgrade(ui);
    launcher.open_containing_folder(Some(parent), None::<&gio::Cancellable>, move |result| {
        if let (Err(_), Some(ui)) = (result, weak.upgrade()) {
            ui.toasts.add_toast(Toast::new(wordcraft_gnome::t!(
                "The folder could not be opened"
            )));
        }
    });
}

/// A new unsaved document with the same content, in a tab of its own.
fn duplicate(host: &Rc<Workspace>, ui: &Rc<Ui>) {
    let (Some(app), Some((doc, password))) = (
        host_app(host),
        ui.current
            .borrow()
            .as_ref()
            .map(|doc| (doc.session.doc.clone(), doc.session.password.clone())),
    ) else {
        return;
    };
    let name = ui.document_name.borrow().clone();
    let stem = Path::new(&name).file_stem().unwrap_or_default();
    let label = format!(
        "{} — {}",
        stem.to_string_lossy(),
        wordcraft_gnome::t!("Copy")
    );
    let mut session = Session::new(doc);
    // A copy of a protected document must not reach the disk in the clear.
    session.password = password;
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
    if let Some(copy) = selected_ui(host).filter(|copy| !Rc::ptr_eq(copy, ui)) {
        // Nothing of it is on disk yet, so closing the tab must ask.
        copy.dirty.set(true);
        sync_tab(&copy);
    }
}

fn export_name(format: &str) -> &'static str {
    match format {
        "rtf" => wordcraft_gnome::t!("Rich Text (.rtf)"),
        "md" => wordcraft_gnome::t!("Markdown (.md)"),
        "html" => wordcraft_gnome::t!("Web Page (.html)"),
        _ => wordcraft_gnome::t!("Plain Text (.txt)"),
    }
}

/// Ask for the format first: a file chooser does not say which of its filters was chosen.
fn choose_format(ui: &Rc<Ui>, parent: &ApplicationWindow) {
    let dialog = adw::AlertDialog::new(
        Some(wordcraft_gnome::t!("Export to Another Format")),
        Some(wordcraft_gnome::t!(
            "Leaf writes a copy, and this document stays as it is. To change the document's own format, use Save As with DOCX or ODT."
        )),
    );
    dialog.set_widget_name("export-format");
    let list = gtk::ListBox::new();
    list.add_css_class("boxed-list");
    list.set_selection_mode(gtk::SelectionMode::None);
    let mut choices: Vec<(&'static str, gtk::CheckButton)> = Vec::new();
    for format in wordcraft_gnome::saving::EXPORTED {
        let check = gtk::CheckButton::new();
        check.set_widget_name(&format!("export-format-{format}"));
        check.set_valign(gtk::Align::Center);
        check.set_group(choices.first().map(|(_, first)| first));
        let row = adw::ActionRow::builder().title(export_name(format)).build();
        row.add_prefix(&check);
        row.set_activatable_widget(Some(&check));
        accessible_name(&check, export_name(format));
        list.append(&row);
        choices.push((format, check));
    }
    choices[0].1.set_active(true);
    dialog.set_extra_child(Some(&list));
    dialog.add_response("cancel", wordcraft_gnome::t!("Cancel"));
    dialog.add_response("export", wordcraft_gnome::t!("Export…"));
    dialog.set_response_appearance("export", adw::ResponseAppearance::Suggested);
    dialog.set_default_response(Some("export"));
    dialog.set_close_response("cancel");
    let weak = Rc::downgrade(ui);
    let window = parent.clone();
    dialog.connect_response(None, move |_, response| {
        let Some(ui) = weak.upgrade().filter(|ui| !ui.closed.get()) else {
            return;
        };
        ui.document_box.grab_focus();
        let chosen = choices.iter().find(|(_, check)| check.is_active());
        if let Some((format, _)) = chosen.filter(|_| response == "export") {
            choose_export(&ui, &window, format);
        }
    });
    dialog.present(Some(parent));
}

fn choose_export(ui: &Rc<Ui>, parent: &ApplicationWindow, format: &'static str) {
    let name = document_path(ui).unwrap_or_else(|| {
        let current = ui.current.borrow();
        let suggested = current
            .as_ref()
            .map(|doc| wordcraft_gnome::save_name::suggestion(&doc.session, None, true));
        suggested.unwrap_or_default().into()
    });
    let stem = name.file_stem().unwrap_or_default().to_string_lossy();
    let dialog = gtk::FileDialog::new();
    dialog.set_title(wordcraft_gnome::t!("Export to Another Format"));
    dialog.set_modal(true);
    let filter = gtk::FileFilter::new();
    filter.set_name(Some(export_name(format)));
    filter.add_suffix(format);
    let filters = gio::ListStore::new::<gtk::FileFilter>();
    filters.append(&filter);
    dialog.set_filters(Some(&filters));
    dialog.set_initial_name(Some(&format!("{stem}.{format}")));
    if let Some(folder) = name.parent().filter(|folder| folder.is_dir()) {
        dialog.set_initial_folder(Some(&gio::File::for_path(folder)));
    }
    let weak = Rc::downgrade(ui);
    dialog.save(Some(parent), None::<&gio::Cancellable>, move |result| {
        let Some(ui) = weak.upgrade().filter(|ui| !ui.closed.get()) else {
            return;
        };
        match result {
            Ok(file) => match file.path() {
                Some(path) => export(&ui, &path, format),
                None => ui
                    .toasts
                    .add_toast(Toast::new(wordcraft_gnome::t!("Choose a Local File"))),
            },
            Err(error)
                if error.matches(gtk::DialogError::Dismissed)
                    || error.matches(gtk::DialogError::Cancelled) => {}
            Err(error) => ui
                .toasts
                .add_toast(Toast::new(&wordcraft_gnome::i18n::interpolate(
                    wordcraft_gnome::t!("Could Not Open Save Dialog: {e}"),
                    &[("e", error.to_string())],
                ))),
        }
    });
}

pub(super) fn export(ui: &Rc<Ui>, path: &Path, format: &str) {
    let result = match ui.current.borrow().as_ref() {
        Some(doc) => wordcraft_gnome::saving::export_as(&doc.session, path, format),
        None => return,
    };
    let text = match result {
        Ok(()) => wordcraft_gnome::t!("Copy Exported").to_owned(),
        Err(error) => error,
    };
    ui.toasts.add_toast(Toast::new(&text));
}

fn choose_document(ui: &Rc<Ui>, parent: &ApplicationWindow) {
    let dialog = gtk::FileDialog::new();
    dialog.set_title(wordcraft_gnome::t!("Insert Document"));
    dialog.set_modal(true);
    let filter = gtk::FileFilter::new();
    filter.set_name(Some(wordcraft_gnome::t!("Documents")));
    for pattern in ["docx", "odt"].into_iter().chain(wordcraft_gnome::IMPORTED) {
        filter.add_suffix(pattern);
    }
    let filters = gio::ListStore::new::<gtk::FileFilter>();
    filters.append(&filter);
    dialog.set_filters(Some(&filters));
    if let Some(folder) = document_path(ui).as_deref().and_then(Path::parent) {
        dialog.set_initial_folder(Some(&gio::File::for_path(folder)));
    }
    let identity = document_identity(ui);
    let weak = Rc::downgrade(ui);
    dialog.open(Some(parent), None::<&gio::Cancellable>, move |result| {
        let Some(ui) = weak.upgrade().filter(|ui| !ui.closed.get()) else {
            return;
        };
        if let Some(path) = result.ok().and_then(|file| file.path())
            && document_identity(&ui) == identity
        {
            insert_document(&ui, &path);
        }
    });
}

pub(super) fn insert_document(ui: &Rc<Ui>, path: &Path) {
    let done = tools_change(ui, |s| {
        if !wordcraft_gnome::can_open(path) {
            return Err(wordcraft_gnome::t!(
                "Only DOCX, DOC, ODT, TXT, RTF, Markdown and HTML files are supported"
            )
            .into());
        }
        s.run("insert.textFromFile", &serde_json::json!({"path": path}))
            .map(|_| ())
            .map_err(|e| {
                if wordcraft_engine::io::needs_password(&e.to_string()) {
                    return wordcraft_gnome::t!(
                        "The document has a password. Open it and copy its content instead."
                    )
                    .into();
                }
                wordcraft_gnome::i18n::interpolate(
                    wordcraft_gnome::t!("WordCraft Could Not Open the File: {e}"),
                    &[("e", e.to_string())],
                )
            })
    });
    if done {
        caret_ensure_visible(ui);
        ui.document_box.grab_focus();
    }
}

pub(super) fn menu() -> gio::Menu {
    let menu = gio::Menu::new();
    for (label, action) in [
        (wordcraft_gnome::t!("Rename…"), "rename-file"),
        (wordcraft_gnome::t!("Open Containing Folder"), "open-folder"),
        (wordcraft_gnome::t!("Duplicate in a New Tab"), "duplicate"),
        (wordcraft_gnome::t!("Save as Template…"), "save-template"),
        (
            wordcraft_gnome::t!("Export to Another Format…"),
            "export-format",
        ),
        (
            wordcraft_gnome::t!("Protect with a Password…"),
            "protect-password",
        ),
    ] {
        menu_item(&menu, label, action, None);
    }
    menu
}

pub(super) fn install(host: &Rc<Workspace>) {
    window_action(host, "rename-file", |h| {
        if let Some(ui) = selected_ui(h) {
            show_rename(&ui, &h.window);
        }
    });
    window_action(host, "open-folder", |h| {
        if let Some(ui) = selected_ui(h) {
            show_folder(&ui, &h.window);
        }
    });
    window_action(host, "duplicate", |h| {
        if let Some(ui) = selected_ui(h) {
            duplicate(h, &ui);
        }
    });
    window_action(host, "export-format", |h| {
        if let Some(ui) = selected_ui(h) {
            choose_format(&ui, &h.window);
        }
    });
    window_action(host, "protect-password", |h| {
        if let Some(ui) = selected_ui(h) {
            passwords::protect(&ui, &h.window);
        }
    });
    window_action(host, "insert-document", |h| {
        if let Some(ui) = selected_ui(h) {
            choose_document(&ui, &h.window);
        }
    });
}
