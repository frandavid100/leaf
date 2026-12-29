//! Saving in Markdown and RTF: say what the format would leave out before writing it.
use super::*;
use wordcraft_gnome::losses::Part;
use wordcraft_gnome::simple_formats;
use wordcraft_gnome::t;

/// What the user agreed to leave out of a document's file. It is asked again only when
/// something else would be lost.
#[derive(Default)]
pub(super) struct Accepted(RefCell<Option<(u64, PathBuf, Vec<Part>)>>);

impl Accepted {
    fn missing(&self, document: u64, path: &Path, parts: Vec<Part>) -> Vec<Part> {
        match self.0.borrow().as_ref() {
            Some((id, file, accepted)) if *id == document && file == path => parts
                .into_iter()
                .filter(|part| !accepted.contains(part))
                .collect(),
            _ => parts,
        }
    }

    fn add(&self, document: u64, path: &Path, mut parts: Vec<Part>) {
        if let Some((id, file, accepted)) = self.0.take()
            && id == document
            && file == path
        {
            parts.extend(accepted);
        }
        self.0.replace(Some((document, path.to_path_buf(), parts)));
    }
}

/// Automatic saving never leaves anything out without asking. The check writes the document
/// twice, so a changed document is only looked at again when its turn to be saved comes.
#[derive(Default)]
pub(super) struct Check(RefCell<Option<(u64, u64, PathBuf, Vec<Part>)>>);

impl Check {
    pub(super) fn blocked(
        &self,
        ui: &Ui,
        session: &Session,
        path: &Path,
        tick: u32,
    ) -> Option<&'static str> {
        simple_formats::format(path)?;
        let (document, revision) = (session.document_id(), session.rev());
        let known = self.0.borrow().as_ref().is_some_and(|(id, rev, file, _)| {
            *id == document && file == path && (*rev == revision || tick % 30 != 0)
        });
        if !known {
            // An error is reported by the save itself.
            let parts = simple_formats::dropped(session, path).unwrap_or_default();
            self.0
                .replace(Some((document, revision, path.to_path_buf(), parts)));
        }
        let checked = self.0.borrow();
        let parts = checked.as_ref().map(|(.., parts)| parts.clone())?;
        (!ui.simple.missing(document, path, parts).is_empty()).then(|| {
            t!("This format cannot keep all of the document. Save it to see what would be left out.")
        })
    }
}

/// Give `done` back when the file can be written now. Otherwise ask, and go on from there.
pub(super) fn confirm(
    ui: &Rc<Ui>,
    parent: &ApplicationWindow,
    path: &Path,
    done: Box<dyn FnOnce(bool)>,
) -> Option<Box<dyn FnOnce(bool)>> {
    let Some(format) = simple_formats::format(path) else {
        return Some(done);
    };
    let checked = ui.current.borrow().as_ref().map(|doc| {
        let parts = simple_formats::dropped(&doc.session, path).unwrap_or_default();
        (doc.session.document_id(), parts)
    });
    let Some((document, parts)) = checked else {
        return Some(done);
    };
    let missing = ui.simple.missing(document, path, parts);
    if missing.is_empty() {
        return Some(done);
    }
    let text = if format == "md" {
        t!(
            "Markdown has no place for these parts of the document, and the file will not have them:"
        )
    } else {
        t!(
            "Leaf cannot write these parts of the document in an RTF file, and the file will not have them:"
        )
    };
    let dialog = adw::AlertDialog::new(
        Some(&wordcraft_gnome::i18n::interpolate(
            t!("Save “{name}” Without Some Parts?"),
            &[(
                "name",
                path.file_name()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .into_owned(),
            )],
        )),
        Some(text),
    );
    dialog.set_widget_name("simple-format");
    let list = gtk::Box::new(gtk::Orientation::Vertical, 6);
    for part in &missing {
        let row = gtk::Box::new(gtk::Orientation::Horizontal, 6);
        let bullet = gtk::Label::new(Some("•"));
        bullet.set_valign(gtk::Align::Start);
        let text = gtk::Label::new(Some(part.text()));
        text.set_xalign(0.);
        text.set_wrap(true);
        row.append(&bullet);
        row.append(&text);
        list.append(&row);
    }
    dialog.set_extra_child(Some(&list));
    dialog.add_response("cancel", t!("Cancel"));
    dialog.add_response("save", t!("Save Anyway"));
    dialog.add_response("word", t!("Save as Word Document…"));
    dialog.set_response_appearance("word", adw::ResponseAppearance::Suggested);
    dialog.set_default_response(Some("word"));
    dialog.set_close_response("cancel");
    let (ui, window, path) = (Rc::downgrade(ui), parent.downgrade(), path.to_path_buf());
    let answer = RefCell::new(Some((missing, done)));
    dialog.connect_response(None, move |_, response| {
        let Some((missing, done)) = answer.borrow_mut().take() else {
            return;
        };
        let (Some(ui), Some(window)) = (ui.upgrade(), window.upgrade()) else {
            done(false);
            return;
        };
        let same = ui
            .current
            .borrow()
            .as_ref()
            .is_some_and(|doc| doc.session.document_id() == document);
        match response {
            "word" if same && !ui.closed.get() => save_as_word(&ui, &window, done),
            "save" if same && !ui.closed.get() => {
                ui.simple.add(document, &path, missing);
                match write_to(&ui, &path) {
                    Ok(()) => done(true),
                    Err(error) => save_failed(&ui, &window, &error, done),
                }
            }
            _ => {
                cancel_tab_close(&ui);
                done(false);
            }
        }
    });
    dialog.present(Some(parent));
    None
}
