use super::*;

pub(super) fn ask_discard(
    ui: &Rc<Ui>,
    parent: &ApplicationWindow,
    action: impl FnOnce() + 'static,
) {
    show_unsaved_changes(ui);
    if !ui.dirty.get() {
        action();
        return;
    }
    windows::bring_to_ask(parent);
    let dialog = adw::AlertDialog::new(
        Some(&wordcraft_gnome::i18n::interpolate(
            wordcraft_gnome::t!("Save Changes to “{name}”?"),
            &[("name", ui.document_name.borrow().clone())],
        )),
        Some(wordcraft_gnome::t!(
            "If you continue without saving, your changes will be lost."
        )),
    );
    dialog.add_response("cancel", wordcraft_gnome::t!("Cancel"));
    dialog.add_response("discard", wordcraft_gnome::t!("Discard"));
    dialog.add_response("save", wordcraft_gnome::t!("Save"));
    dialog.set_response_appearance("discard", adw::ResponseAppearance::Destructive);
    dialog.set_response_appearance("save", adw::ResponseAppearance::Suggested);
    dialog.set_default_response(Some("save"));
    dialog.set_close_response("cancel");
    let once = Rc::new(RefCell::new(Some(action)));
    let ui = ui.clone();
    let parent = parent.clone();
    dialog.connect_response(
        None,
        glib::clone!(
            #[weak]
            ui,
            #[weak]
            parent,
            move |_, response| {
                if response == "discard" {
                    if let Some(doc) = ui.current.borrow_mut().as_mut() {
                        doc.session.discard_recovery_copy();
                        doc.session.finish_recovery();
                    }
                    if let Some(action) = once.borrow_mut().take() {
                        action();
                    }
                } else if response == "save" {
                    let once = once.clone();
                    save_document(
                        &ui,
                        &parent,
                        false,
                        Box::new(move || {
                            if let Some(action) = once.borrow_mut().take() {
                                action();
                            }
                        }),
                    );
                } else {
                    once.borrow_mut().take();
                    cancel_tab_close(&ui);
                }
            }
        ),
    );
    dialog.present(Some(&parent));
}

pub(super) fn save_to(ui: &Rc<Ui>, path: &Path) -> bool {
    write_to(ui, path)
        .inspect_err(|error| ui.toasts.add_toast(toast(error)))
        .is_ok()
}

/// A document that could not be written needs an answer: offer another place for it.
pub(super) fn save_failed(
    ui: &Rc<Ui>,
    parent: &ApplicationWindow,
    error: &str,
    done: Box<dyn FnOnce(bool)>,
) {
    let dialog = adw::AlertDialog::new(
        Some(&wordcraft_gnome::i18n::interpolate(
            wordcraft_gnome::t!("“{name}” Was Not Saved"),
            &[("name", ui.document_name.borrow().clone())],
        )),
        Some(error),
    );
    dialog.set_widget_name("save-failed");
    dialog.add_response("cancel", wordcraft_gnome::t!("Cancel"));
    dialog.add_response("elsewhere", wordcraft_gnome::t!("Save Elsewhere…"));
    dialog.set_response_appearance("elsewhere", adw::ResponseAppearance::Suggested);
    dialog.set_default_response(Some("elsewhere"));
    dialog.set_close_response("cancel");
    let (ui, window) = (Rc::downgrade(ui), parent.downgrade());
    let done = RefCell::new(Some(done));
    dialog.connect_response(None, move |_, response| {
        let Some(done) = done.borrow_mut().take() else {
            return;
        };
        let (Some(ui), Some(window)) = (ui.upgrade(), window.upgrade()) else {
            done(false);
            return;
        };
        if response == "elsewhere" && !ui.closed.get() {
            save_document_result(&ui, &window, true, done);
        } else {
            cancel_tab_close(&ui);
            done(false);
        }
    });
    dialog.present(Some(parent));
}

/// Save without reporting a failure, so the caller can offer another destination.
pub(super) fn write_to(ui: &Rc<Ui>, path: &Path) -> Result<(), String> {
    let (result, derived_changed) = {
        let mut state = ui.current.borrow_mut();
        let Some(doc) = state.as_mut() else {
            return Err(wordcraft_gnome::t!("The document is closed").into());
        };
        let revision = doc.session.rev();
        let result = wordcraft_gnome::saving::save(&mut doc.session, path);
        if result.is_ok() {
            recent_previews::keep(&mut doc.session, path);
        }
        (result, doc.session.rev() != revision)
    };
    result?;
    ui.save_path.replace(Some(path.to_path_buf()));
    recent::remember(path);
    losses::saved(ui, path);
    if derived_changed {
        refresh_after_content_change(ui);
    }
    ui.dirty.set(false);
    ui.document_name.replace(
        path.file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned(),
    );
    if let Some(doc) = ui.current.borrow_mut().as_mut() {
        doc.session.finish_recovery();
    }
    sync_tab(ui);
    ui.notices.hide(notices::Kind::NotSaved);
    ui.notices.hide(notices::Kind::ReadOnly);
    disk_watch::check(ui);
    Ok(())
}

pub(super) fn save_document(
    ui: &Rc<Ui>,
    parent: &ApplicationWindow,
    save_as: bool,
    done: Box<dyn FnOnce()>,
) {
    save_document_result(
        ui,
        parent,
        save_as,
        Box::new(move |saved| {
            if saved {
                done();
            }
        }),
    );
}

pub(super) fn save_document_result(
    ui: &Rc<Ui>,
    parent: &ApplicationWindow,
    save_as: bool,
    done: Box<dyn FnOnce(bool)>,
) {
    if ui.current.borrow().is_none() {
        cancel_tab_close(ui);
        done(false);
        return;
    }
    let existing = ui
        .save_path
        .borrow()
        .clone()
        .or_else(|| ui.source_path.borrow().clone());
    let imported = existing
        .as_deref()
        .is_some_and(wordcraft_gnome::is_imported);
    if let Some(path) = existing.as_ref().filter(|_| !save_as && !imported) {
        if let Some(done) = disk_watch::confirm(ui, parent, path, done) {
            save_in_place(ui, parent, path, done);
        }
        return;
    }
    let request = SaveRequest::new(ui, existing.as_deref());
    choose_destination(ui, parent, request, done);
}

/// Write the document's own file, after any question about what another program did to it.
pub(super) fn save_in_place(
    ui: &Rc<Ui>,
    parent: &ApplicationWindow,
    path: &Path,
    done: Box<dyn FnOnce(bool)>,
) {
    let Some(done) = simple_format::confirm(ui, parent, path, done) else {
        return;
    };
    match write_to(ui, path) {
        Ok(()) => done(true),
        // Common for files opened from a browser or an email: offer another destination.
        Err(error) if wordcraft_gnome::saving::write_denied(&error) => {
            notices::check_writable(ui, path);
            let mut request = SaveRequest::new(ui, Some(path));
            // The folder may refuse new files too, as a document portal grant does.
            request.folder = None;
            choose_destination(ui, parent, request, done);
        }
        Err(error) => save_failed(ui, parent, &error, done),
    }
}

/// Save a Markdown or RTF document as a Word one, which keeps all of it.
pub(super) fn save_as_word(ui: &Rc<Ui>, parent: &ApplicationWindow, done: Box<dyn FnOnce(bool)>) {
    let source = document_path(ui);
    let mut request = SaveRequest::new(ui, source.as_deref());
    if let Some(doc) = ui.current.borrow().as_ref() {
        request.name =
            wordcraft_gnome::save_name::suggestion(&doc.session, source.as_deref(), true);
    }
    choose_destination(ui, parent, request, done);
}

/// What the save dialog offers at first.
pub(super) struct SaveRequest {
    title: &'static str,
    pub(super) name: String,
    folder: Option<PathBuf>,
    formats: Vec<(&'static str, &'static str)>,
}

impl SaveRequest {
    pub(super) fn new(ui: &Ui, source: Option<&Path>) -> Self {
        let current = ui.current.borrow();
        let name = current
            .as_ref()
            .map(|doc| wordcraft_gnome::save_name::suggestion(&doc.session, source, false));
        let formats = vec![
            (wordcraft_gnome::t!("Word Document (.docx)"), "docx"),
            (wordcraft_gnome::t!("OpenDocument Text (.odt)"), "odt"),
            (file_actions::export_name("rtf"), "rtf"),
            (file_actions::export_name("md"), "md"),
        ];
        Self {
            title: if source.is_some_and(|path| !wordcraft_gnome::is_imported(path)) {
                wordcraft_gnome::t!("Save a Copy")
            } else {
                wordcraft_gnome::t!("Save Document")
            },
            name: name.unwrap_or_default(),
            folder: source.and_then(Path::parent).map(Path::to_path_buf),
            formats,
        }
    }

    fn offered(&self) -> &'static str {
        let extension = Path::new(&self.name).extension().unwrap_or_default();
        self.formats
            .iter()
            .map(|(_, format)| *format)
            .find(|format| extension == *format)
            .unwrap_or("docx")
    }
}

/// The save dialog lists the formats. `GtkFileDialog` does not say which one was picked, so
/// this needs the older native chooser, which asks the same portal.
#[allow(deprecated)]
pub(super) fn save_chooser(
    parent: &ApplicationWindow,
    request: &SaveRequest,
) -> (gtk::FileChooserNative, Vec<gtk::FileFilter>) {
    let chooser = gtk::FileChooserNative::new(
        Some(request.title),
        Some(parent),
        gtk::FileChooserAction::Save,
        Some(wordcraft_gnome::t!("Save")),
        Some(wordcraft_gnome::t!("Cancel")),
    );
    chooser.set_modal(true);
    let mut filters = Vec::new();
    for (label, extension) in &request.formats {
        let filter = gtk::FileFilter::new();
        filter.set_name(Some(label));
        filter.add_suffix(extension);
        chooser.add_filter(&filter);
        if *extension == request.offered() {
            chooser.set_filter(&filter);
        }
        filters.push(filter);
    }
    chooser.set_current_name(&request.name);
    if let Some(folder) = &request.folder {
        let _ = chooser.set_current_folder(Some(&gio::File::for_path(folder)));
    }
    (chooser, filters)
}

#[allow(deprecated)]
fn choose_destination(
    ui: &Rc<Ui>,
    parent: &ApplicationWindow,
    request: SaveRequest,
    done: Box<dyn FnOnce(bool)>,
) {
    let identity = document_identity(ui);
    let (chooser, filters) = save_chooser(parent, &request);
    let (weak, window) = (Rc::downgrade(ui), parent.downgrade());
    let answer = RefCell::new(Some((request, done)));
    // Only this reference keeps the dialog alive until it answers.
    let open = RefCell::new(Some(chooser.clone()));
    chooser.connect_response(move |chooser, response| {
        let _open = open.borrow_mut().take();
        let Some((request, done)) = answer.borrow_mut().take() else {
            return;
        };
        let (Some(ui), Some(window)) = (weak.upgrade(), window.upgrade()) else {
            done(false);
            return;
        };
        if ui.closed.get() {
            done(false);
            return;
        }
        let refuse = |message: Option<&str>| {
            if let Some(message) = message {
                ui.toasts.add_toast(toast(message));
            }
            cancel_tab_close(&ui);
        };
        if response != gtk::ResponseType::Accept {
            refuse(None);
            done(false);
            return;
        }
        if document_identity(&ui) != identity {
            refuse(Some(wordcraft_gnome::t!(
                "The document has changed; open this dialog again."
            )));
            done(false);
            return;
        }
        let Some(chosen) = chooser.file().and_then(|file| file.path()) else {
            refuse(Some(wordcraft_gnome::t!("Choose a Local File")));
            done(false);
            return;
        };
        // Leaf writes a web page or plain text as a copy, so the document stays unsaved.
        if let Some(format) = wordcraft_gnome::saving::exported_format(&chosen)
            .filter(|_| wordcraft_gnome::simple_formats::format(&chosen).is_none())
        {
            file_actions::export(&ui, &chosen, format);
            refuse(None);
            done(false);
            return;
        }
        let picked = chooser
            .filter()
            .and_then(|filter| filters.iter().position(|other| *other == filter))
            .map_or(request.offered(), |index| request.formats[index].1);
        finish_choice(&ui, &window, request, &chosen, picked, done);
    });
    chooser.show();
}

/// Give the chosen name the extension of its format before anything is written.
fn finish_choice(
    ui: &Rc<Ui>,
    parent: &ApplicationWindow,
    mut request: SaveRequest,
    chosen: &Path,
    format: &str,
    done: Box<dyn FnOnce(bool)>,
) {
    let target = wordcraft_gnome::save_name::target(chosen, request.offered(), format);
    if target == chosen {
        write_choice(ui, parent, &target, done);
        return;
    }
    if in_document_portal(chosen) {
        // The portal gave access to that exact name only: ask again with the complete one.
        if let Some(name) = target.file_name() {
            request.name = name.to_string_lossy().into_owned();
        }
        choose_destination(ui, parent, request, done);
        return;
    }
    if !target.exists() {
        write_choice(ui, parent, &target, done);
        return;
    }
    // The save dialog asked about another name, so ask about this one here.
    let dialog = adw::AlertDialog::new(
        Some(wordcraft_gnome::t!("Replace File?")),
        Some(&wordcraft_gnome::i18n::interpolate(
            wordcraft_gnome::t!("“{name}” already exists. Its content will be replaced."),
            &[(
                "name",
                target
                    .file_name()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .into_owned(),
            )],
        )),
    );
    dialog.set_widget_name("replace-file");
    dialog.add_response("cancel", wordcraft_gnome::t!("Cancel"));
    dialog.add_response("replace", wordcraft_gnome::t!("Replace"));
    dialog.set_response_appearance("replace", adw::ResponseAppearance::Destructive);
    dialog.set_close_response("cancel");
    let (ui, window) = (Rc::downgrade(ui), parent.downgrade());
    let done = RefCell::new(Some(done));
    dialog.connect_response(None, move |_, response| {
        let Some(done) = done.borrow_mut().take() else {
            return;
        };
        match (ui.upgrade(), window.upgrade()) {
            (Some(ui), Some(window)) if response == "replace" && !ui.closed.get() => {
                write_choice(&ui, &window, &target, done);
            }
            (ui, _) => {
                if let Some(ui) = ui {
                    cancel_tab_close(&ui);
                }
                done(false);
            }
        }
    });
    dialog.present(Some(parent));
}

fn write_choice(ui: &Rc<Ui>, parent: &ApplicationWindow, path: &Path, done: Box<dyn FnOnce(bool)>) {
    let Some(done) = simple_format::confirm(ui, parent, path, done) else {
        return;
    };
    match write_to(ui, path) {
        Ok(()) => done(true),
        Err(error) => save_failed(ui, parent, &error, done),
    }
}

pub(super) fn document_path(ui: &Ui) -> Option<PathBuf> {
    ui.save_path
        .borrow()
        .clone()
        .or_else(|| ui.source_path.borrow().clone())
}

/// The tab that already shows this file.
fn already_open(path: &Path) -> Option<(Rc<Workspace>, Rc<Ui>)> {
    let target = path.canonicalize().ok()?;
    let hosts = WORKSPACES.with(|hosts| hosts.borrow().clone());
    hosts.into_iter().find_map(|host| {
        let ui = host.docs.borrow().iter().find_map(|(_, ui)| {
            let same = document_path(ui)?.canonicalize().ok()? == target;
            (same && !ui.closed.get()).then(|| ui.clone())
        })?;
        Some((host, ui))
    })
}

fn show_open(path: &Path) -> bool {
    let Some((owner, ui)) = already_open(path) else {
        return false;
    };
    if let Some(page) = ui.tab_page.borrow().as_ref() {
        owner.tabs.set_selected_page(page);
    }
    owner.window.present();
    // Another program may have changed the file: the notice offers to reload it.
    disk_watch::check(&ui);
    ui.document_box.grab_focus();
    true
}

/// Open a file in the selected blank tab or in a new one. A file that is already open is
/// shown instead: two tabs on one file would overwrite each other when saving.
pub(super) fn open_path(host: &Rc<Workspace>, path: &Path) {
    open_files(host, &[gio::File::for_path(path)]);
}

type Reading = gio::JoinHandle<Result<Session, String>>;

thread_local! {
    /// The file that is being read while the window that will show it is built.
    static AHEAD: RefCell<Option<(PathBuf, Reading)>> = const { RefCell::new(None) };
}

fn read(path: PathBuf) -> Reading {
    gio::spawn_blocking(move || wordcraft_gnome::open_laid_out(&path))
}

/// Start reading a file before the window that will show it exists.
pub(super) fn read_ahead(file: &gio::File) {
    if let Some(path) = file.path() {
        AHEAD.with(|ahead| {
            ahead
                .borrow_mut()
                .get_or_insert_with(|| (path.clone(), read(path)));
        });
    }
}

/// Read the files one after another, away from the interface: a large one takes seconds.
pub(super) fn open_files(host: &Rc<Workspace>, files: &[gio::File]) {
    let files = files.to_vec();
    let weak = Rc::downgrade(host);
    let mut ahead = AHEAD.take();
    glib::spawn_future_local(async move {
        for file in files {
            let Some(host) = weak.upgrade() else { return };
            let Some(path) = file.path() else {
                show_open_error(
                    &host,
                    &file.parse_name(),
                    wordcraft_gnome::t!(
                        "Leaf only opens files on this computer or in a folder that Files keeps available"
                    ),
                );
                continue;
            };
            if show_open(&path) {
                continue;
            }
            let name = path
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned();
            let task = progress::Task::start(
                &host,
                &wordcraft_gnome::i18n::interpolate(
                    wordcraft_gnome::t!("Opening “{name}”…"),
                    &[("name", name.clone())],
                ),
            );
            drop(host);
            let result = ahead
                .take()
                .filter(|(source, _)| *source == path)
                .map_or_else(|| read(path.clone()), |(_, reading)| reading)
                .await;
            let cancelled = task.finish();
            let Some(host) = weak.upgrade().filter(|_| !cancelled) else {
                continue;
            };
            match result {
                Ok(Ok(session)) if !show_open(&path) => show_opened(&host, &path, session),
                Ok(Ok(_)) => {}
                Ok(Err(error)) if wordcraft_engine::io::needs_password(&error) => {
                    passwords::ask(&host, &path);
                }
                Ok(Err(error)) => show_open_error(&host, &name, &error),
                Err(_) => show_open_error(
                    &host,
                    &name,
                    wordcraft_gnome::t!(
                        "The file is damaged or has content that Leaf cannot read."
                    ),
                ),
            }
        }
    });
}

pub(super) fn show_open_error(host: &Workspace, name: &str, error: &str) {
    let dialog = adw::AlertDialog::new(
        Some(&wordcraft_gnome::i18n::interpolate(
            wordcraft_gnome::t!("Could Not Open “{name}”"),
            &[("name", name.to_owned())],
        )),
        Some(error),
    );
    dialog.set_widget_name("open-failed");
    dialog.add_response("close", wordcraft_gnome::t!("Close"));
    dialog.present(Some(&host.window));
}

/// Place a document that has just been read in the selected blank tab or in a new one.
pub(super) fn show_opened(host: &Rc<Workspace>, path: &Path, session: Session) {
    let (Some(ui), Some(app)) = (selected_ui(host), host_app(host)) else {
        return;
    };
    let label = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| wordcraft_gnome::t!("Document").to_string());
    let blank = ui
        .current
        .borrow()
        .as_ref()
        .is_none_or(|doc| doc.session.is_untouched_blank());
    if blank {
        opened(&ui, session, &label);
    } else {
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
    }
    if let Some(ui) = selected_ui(host) {
        reopen::shows_file(&ui, path);
    }
}
