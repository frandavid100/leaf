//! Native PDF destination picker; export remains separate from document saving.
use super::*;

pub(super) fn export_pdf_dialog(ui: &Rc<Ui>, parent: &ApplicationWindow) {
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
                        ui.toasts.add_toast(Toast::new(wordcraft_gnome::t!(
                            "The document has changed; export it again"
                        )));
                        return;
                    }
                    let Some(path) = file.path() else {
                        ui.toasts
                            .add_toast(Toast::new(wordcraft_gnome::t!("Choose a Local File")));
                        return;
                    };
                    let (doc, document_path) = {
                        let current = ui.current.borrow();
                        let s = &current.as_ref().unwrap().session;
                        (s.doc.clone(), s.path.clone())
                    };
                    run_export(&ui, doc, document_path, path, true);
                }
                Err(e)
                    if e.matches(gtk::DialogError::Cancelled)
                        || e.matches(gtk::DialogError::Dismissed) => {}
                Err(e) => ui.toasts.add_toast(Toast::new(&e.to_string())),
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
    check: bool,
) {
    ui.toasts
        .add_toast(Toast::new(wordcraft_gnome::t!("Exporting PDF…")));
    let weak = Rc::downgrade(ui);
    glib::MainContext::default().spawn_local(async move {
        let (task_doc, task_document_path, task_path) =
            (doc.clone(), document_path.clone(), path.clone());
        let result = gio::spawn_blocking(move || {
            let mut session = Session::new(task_doc);
            session.path = task_document_path;
            if check {
                pdf_export::export_if_complete(&mut session, &task_path)
            } else {
                pdf_export::export(&mut session, &task_path).map(|()| None)
            }
        })
        .await;
        let Some(ui) = weak.upgrade().filter(|ui| !ui.closed.get()) else {
            return;
        };
        let text = match result {
            Ok(Ok(None)) => wordcraft_gnome::t!("PDF Exported").to_string(),
            Ok(Ok(Some(missing))) => {
                confirm_incomplete(&ui, missing, move |ui| {
                    run_export(ui, doc, document_path, path, false)
                });
                return;
            }
            Ok(Err(e)) => e,
            Err(_) => wordcraft_gnome::t!("Could Not Export PDF").to_string(),
        };
        ui.toasts.add_toast(Toast::new(&text));
    });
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
            wordcraft_gnome::t!("Pictures that could not be found or opened: {n}"),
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
