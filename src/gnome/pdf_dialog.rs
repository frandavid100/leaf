//! Native PDF destination picker; export remains separate from document saving.
use super::*;

/// The formats that a document can be exported to besides PDF, and their extensions.
const OTHER_FORMATS: [(fn() -> &'static str, &str); 4] = [
    (|| wordcraft_gnome::t!("Rich Text (.rtf)"), "rtf"),
    (|| wordcraft_gnome::t!("Markdown (.md)"), "md"),
    (|| wordcraft_gnome::t!("Web Page (.html)"), "html"),
    (|| wordcraft_gnome::t!("Plain Text (.txt)"), "txt"),
];

/// Ask for the format and, for a PDF with several pages, which of them.
pub(super) fn show_export(ui: &Rc<Ui>, parent: &ApplicationWindow) {
    let (current, total) = {
        let value = ui.current.borrow();
        let Some(doc) = value.as_ref() else { return };
        (doc.active + 1, doc.sizes.len())
    };
    let dialog = adw::AlertDialog::new(Some(wordcraft_gnome::t!("Export")), None);
    dialog.set_widget_name("export-dialog");
    let body = gtk::Box::new(gtk::Orientation::Vertical, 12);
    let names: Vec<_> = std::iter::once(wordcraft_gnome::t!("PDF Document (.pdf)"))
        .chain(OTHER_FORMATS.map(|(name, _)| name()))
        .collect();
    let format = gtk::DropDown::from_strings(&names);
    format.set_widget_name("export-format");
    accessible_name(&format, wordcraft_gnome::t!("Format"));
    body.append(&format);
    let content = gtk::Box::new(gtk::Orientation::Vertical, 6);
    content.set_visible(total > 1);
    body.append(&content);
    let all = gtk::CheckButton::with_label(wordcraft_gnome::t!("All Pages"));
    let this = gtk::CheckButton::with_label(&wordcraft_gnome::i18n::interpolate(
        wordcraft_gnome::t!("Current Page ({page})"),
        &[("page", current.to_string())],
    ));
    let some = gtk::CheckButton::with_label(wordcraft_gnome::t!("Some Pages"));
    this.set_group(Some(&all));
    some.set_group(Some(&all));
    some.set_widget_name("pdf-some-pages");
    all.set_active(true);
    let entry = gtk::Entry::new();
    entry.set_widget_name("pdf-page-list");
    entry.set_placeholder_text(Some("1-3,5"));
    entry.set_activates_default(true);
    accessible_name(&entry, wordcraft_gnome::t!("Some Pages"));
    for choice in [&all, &this, &some] {
        content.append(choice);
    }
    content.append(&entry);
    dialog.set_extra_child(Some(&body));
    dialog.add_response("cancel", wordcraft_gnome::t!("Cancel"));
    dialog.add_response("next", wordcraft_gnome::t!("Continue"));
    dialog.set_response_appearance("next", adw::ResponseAppearance::Suggested);
    dialog.set_default_response(Some("next"));
    dialog.set_close_response("cancel");
    let valid = move |some: &gtk::CheckButton, entry: &gtk::Entry| {
        !some.is_active() || pdf_export::page_list(&entry.text(), total).is_some()
    };
    let (weak, some_ref, entry_ref) = (dialog.downgrade(), some.downgrade(), entry.downgrade());
    format.connect_selected_notify(move |format| {
        let pdf = format.selected() == 0;
        content.set_visible(pdf && total > 1);
        if let (Some(dialog), Some(some), Some(entry)) =
            (weak.upgrade(), some_ref.upgrade(), entry_ref.upgrade())
        {
            dialog.set_response_enabled("next", !pdf || valid(&some, &entry));
        }
    });
    let (weak, some_ref) = (dialog.downgrade(), some.downgrade());
    entry.connect_changed(move |entry| {
        if let (Some(dialog), Some(some)) = (weak.upgrade(), some_ref.upgrade()) {
            some.set_active(true);
            dialog.set_response_enabled("next", valid(&some, entry));
        }
    });
    let (weak, entry_ref) = (dialog.downgrade(), entry.downgrade());
    some.connect_toggled(move |some| {
        if let (Some(dialog), Some(entry)) = (weak.upgrade(), entry_ref.upgrade()) {
            dialog.set_response_enabled("next", valid(some, &entry));
            if some.is_active() && !entry.has_focus() {
                entry.grab_focus();
            }
        }
    });
    let (ui, window) = (Rc::downgrade(ui), parent.downgrade());
    dialog.connect_response(None, move |_, response| {
        let (Some(ui), Some(window)) = (ui.upgrade(), window.upgrade()) else {
            return;
        };
        if response != "next" || ui.closed.get() {
            return;
        }
        if let Some((name, extension)) = (format.selected() as usize)
            .checked_sub(1)
            .and_then(|other| OTHER_FORMATS.get(other))
        {
            file_actions::choose_export(&ui, &window, name(), extension);
            return;
        }
        let pages = if some.is_active() {
            Some(entry.text().to_string())
        } else {
            this.is_active().then(|| current.to_string())
        };
        choose_destination(&ui, &window, pages);
    });
    dialog.present(Some(parent));
}

fn choose_destination(ui: &Rc<Ui>, parent: &ApplicationWindow, pages: Option<String>) {
    let dialog = gtk::FileDialog::new();
    dialog.set_title(wordcraft_gnome::t!("Export to PDF"));
    dialog.set_modal(true);
    let filter = gtk::FileFilter::new();
    filter.set_name(Some(wordcraft_gnome::t!("PDF Document (.pdf)")));
    filter.add_pattern("*.pdf");
    let filters = gio::ListStore::new::<gtk::FileFilter>();
    filters.append(&filter);
    dialog.set_filters(Some(&filters));
    let name = ui.document_name.borrow().clone();
    let stem = Path::new(&name)
        .file_stem()
        .unwrap_or_default()
        .to_string_lossy();
    dialog.set_initial_name(Some(&format!("{stem}.pdf")));
    let identity = document_identity(ui);
    let ui = ui.clone();
    dialog.save(
        Some(parent),
        None::<&gio::Cancellable>,
        glib::clone!(
            #[weak]
            ui,
            move |result| match result {
                Ok(file) => {
                    if ui.closed.get() || document_identity(&ui) != identity {
                        ui.toasts.add_toast(toast(wordcraft_gnome::t!(
                            "The document has changed; export it again"
                        )));
                        return;
                    }
                    let Some(path) = file.path() else {
                        ui.toasts
                            .add_toast(toast(wordcraft_gnome::t!("Choose a Local File")));
                        return;
                    };
                    let (doc, document_path) = {
                        let current = ui.current.borrow();
                        let s = &current.as_ref().unwrap().session;
                        (s.doc.clone(), s.path.clone())
                    };
                    run_export(&ui, doc, document_path, path, pages.clone(), true);
                }
                Err(e)
                    if e.matches(gtk::DialogError::Cancelled)
                        || e.matches(gtk::DialogError::Dismissed) => {}
                Err(e) => ui.toasts.add_toast(toast(&e.to_string())),
            }
        ),
    );
}

/// Export a snapshot off the GTK thread. With `check`, an incomplete PDF is
/// not written until the user accepts what it would leave out.
pub(super) fn run_export(
    ui: &Rc<Ui>,
    doc: wordcraft_doc::Document,
    document_path: Option<std::path::PathBuf>,
    path: std::path::PathBuf,
    pages: Option<String>,
    check: bool,
) {
    let Some(host) = ui.host.upgrade() else {
        return;
    };
    let task = progress::Task::start(&host, wordcraft_gnome::t!("Exporting PDF…"));
    let weak = Rc::downgrade(ui);
    glib::MainContext::default().spawn_local(async move {
        let (task_doc, task_document_path, task_path, task_pages) = (
            doc.clone(),
            document_path.clone(),
            path.clone(),
            pages.clone(),
        );
        let cancelled = task.cancelled();
        let result = gio::spawn_blocking(move || {
            let mut session = Session::new(task_doc);
            session.path = task_document_path;
            // Nothing reaches the chosen file until the PDF is ready and still wanted.
            let folder = wordcraft_gnome::private_folder::PrivateFolder::new()?;
            let draft = folder.path().join("export.pdf");
            let missing = if let Some(pages) = task_pages {
                pdf_export::export_pages(&mut session, &draft, &pages, check)?
            } else if check {
                pdf_export::export_if_complete(&mut session, &draft)?
            } else {
                pdf_export::export(&mut session, &draft)?;
                None
            };
            if missing.is_none() && !cancelled.load(std::sync::atomic::Ordering::Acquire) {
                let pdf = std::fs::read(&draft).map_err(|e| e.to_string())?;
                std::fs::write(&task_path, pdf).map_err(|e| e.to_string())?;
            }
            Ok::<_, String>(missing)
        })
        .await;
        if task.finish() {
            return;
        }
        let Some(ui) = weak.upgrade().filter(|ui| !ui.closed.get()) else {
            return;
        };
        let text = match result {
            Ok(Ok(None)) => {
                offer_open(&ui, &path);
                return;
            }
            Ok(Ok(Some(missing))) => {
                confirm_incomplete(&ui, missing, move |ui| {
                    run_export(ui, doc, document_path, path, pages, false)
                });
                return;
            }
            Ok(Err(e)) => e,
            Err(_) => wordcraft_gnome::t!("Could Not Export PDF").to_string(),
        };
        ui.toasts.add_toast(toast(&text));
    });
}

fn offer_open(ui: &Rc<Ui>, path: &Path) {
    let notice = toast(wordcraft_gnome::t!("PDF Exported"));
    notice.set_button_label(Some(wordcraft_gnome::t!("Open")));
    let (weak, path) = (Rc::downgrade(ui), path.to_path_buf());
    notice.connect_button_clicked(move |_| {
        let Some((ui, host)) = weak
            .upgrade()
            .and_then(|ui| Some((ui.clone(), ui.host.upgrade()?)))
        else {
            return;
        };
        let launcher = gtk::FileLauncher::new(Some(&gio::File::for_path(&path)));
        let weak = Rc::downgrade(&ui);
        launcher.launch(
            Some(&host.window),
            None::<&gio::Cancellable>,
            move |result| {
                if let (Err(_), Some(ui)) = (result, weak.upgrade()) {
                    ui.toasts.add_toast(toast(wordcraft_gnome::t!(
                        "No application could open the PDF"
                    )));
                }
            },
        );
    });
    ui.toasts.add_toast(notice);
}

fn confirm_incomplete(
    ui: &Rc<Ui>,
    missing: pdf_export::Missing,
    export: impl FnOnce(&Rc<Ui>) + 'static,
) {
    let Some(host) = ui.host.upgrade() else {
        return;
    };
    let line = |text: &str, n: u64| {
        (n > 0).then(|| wordcraft_gnome::i18n::interpolate(text, &[("n", n.to_string())]))
    };
    let body: Vec<_> = [
        line(
            wordcraft_gnome::t!("Characters that the installed fonts cannot display: {n}"),
            missing.characters,
        ),
        line(
            wordcraft_gnome::t!("Images that could not be found or opened: {n}"),
            missing.pictures,
        ),
    ]
    .into_iter()
    .flatten()
    .collect();
    let dialog = adw::AlertDialog::new(
        Some(wordcraft_gnome::t!(
            "Some Content Will Be Missing From the PDF"
        )),
        Some(&body.join("\n")),
    );
    dialog.set_widget_name("pdf-incomplete-dialog");
    dialog.add_response("cancel", wordcraft_gnome::t!("Cancel"));
    dialog.add_response("export", wordcraft_gnome::t!("Export Anyway"));
    dialog.set_response_appearance("export", adw::ResponseAppearance::Suggested);
    dialog.set_default_response(Some("export"));
    dialog.set_close_response("cancel");
    let weak = Rc::downgrade(ui);
    dialog.choose(
        Some(&host.window),
        None::<&gio::Cancellable>,
        move |response| {
            if response == "export" {
                if let Some(ui) = weak.upgrade().filter(|ui| !ui.closed.get()) {
                    export(&ui);
                }
            }
        },
    );
}
