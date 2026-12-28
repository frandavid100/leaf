//! Open documents that have a password, and set or remove it.
use super::*;

pub(super) fn entry(label: &str, name: &str) -> gtk::PasswordEntry {
    let entry = gtk::PasswordEntry::new();
    entry.set_show_peek_icon(true);
    entry.set_placeholder_text(Some(label));
    entry.set_widget_name(name);
    entry.set_activates_default(true);
    accessible_name(&entry, label);
    entry
}

/// Ask for the password of a file, as many times as needed, and open it.
pub(super) fn ask(host: &Rc<Workspace>, path: &Path) {
    ask_again(host, path, false);
}

fn ask_again(host: &Rc<Workspace>, path: &Path, wrong: bool) {
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    let body = if wrong {
        wordcraft_gnome::t!("That is not the password of “{name}”. Try again.")
    } else {
        wordcraft_gnome::t!("“{name}” is protected.")
    };
    let dialog = adw::AlertDialog::new(
        Some(wordcraft_gnome::t!("Password Required")),
        Some(&wordcraft_gnome::i18n::interpolate(
            body,
            &[("name", name.into_owned())],
        )),
    );
    dialog.set_widget_name("open-password");
    let password = entry(wordcraft_gnome::t!("Password"), "open-password-entry");
    dialog.set_extra_child(Some(&password));
    dialog.add_response("cancel", wordcraft_gnome::t!("Cancel"));
    dialog.add_response("open", wordcraft_gnome::t!("Open"));
    dialog.set_response_appearance("open", adw::ResponseAppearance::Suggested);
    dialog.set_default_response(Some("open"));
    dialog.set_close_response("cancel");
    dialog.set_focus(Some(&password));
    let (weak, path) = (Rc::downgrade(host), path.to_path_buf());
    dialog.connect_response(Some("open"), move |_, _| {
        let Some(host) = weak.upgrade() else { return };
        match wordcraft_gnome::open_protected(&path, Some(&password.text())) {
            Ok(session) => show_opened(&host, &path, session),
            Err(error)
                if wordcraft_engine::io::wrong_password(&error)
                    || wordcraft_engine::io::needs_password(&error) =>
            {
                ask_again(&host, &path, true);
            }
            Err(error) => {
                if let Some(ui) = selected_ui(&host) {
                    ui.toasts.add_toast(Toast::new(&error));
                }
            }
        }
    });
    dialog.present(Some(&host.window));
}

pub(super) fn protect(ui: &Rc<Ui>, parent: &ApplicationWindow) {
    let protected = match ui.current.borrow().as_ref() {
        Some(doc) => doc.session.password.is_some(),
        None => return,
    };
    let dialog = adw::AlertDialog::new(
        Some(wordcraft_gnome::t!("Protect with a Password")),
        Some(wordcraft_gnome::t!(
            "The file is encrypted the next time it is saved. Without the password nobody can open it, not even you. Leaf keeps no recovery copies of protected documents."
        )),
    );
    dialog.set_widget_name("protect-password");
    let first = entry(wordcraft_gnome::t!("Password"), "protect-password-first");
    let second = entry(
        wordcraft_gnome::t!("Repeat Password"),
        "protect-password-second",
    );
    let fields = gtk::Box::new(gtk::Orientation::Vertical, 6);
    fields.append(&first);
    fields.append(&second);
    dialog.set_extra_child(Some(&fields));
    dialog.add_response("cancel", wordcraft_gnome::t!("Cancel"));
    if protected {
        dialog.add_response("remove", wordcraft_gnome::t!("Remove Password"));
        dialog.set_response_appearance("remove", adw::ResponseAppearance::Destructive);
    }
    dialog.add_response("protect", wordcraft_gnome::t!("Protect"));
    dialog.set_response_appearance("protect", adw::ResponseAppearance::Suggested);
    dialog.set_response_enabled("protect", false);
    dialog.set_default_response(Some("protect"));
    dialog.set_close_response("cancel");
    dialog.set_focus(Some(&first));
    for changed in [&first, &second] {
        let (weak, first, second) = (dialog.downgrade(), first.downgrade(), second.downgrade());
        changed.connect_changed(move |_| {
            if let (Some(dialog), Some(first), Some(second)) =
                (weak.upgrade(), first.upgrade(), second.upgrade())
            {
                let same = !first.text().is_empty() && first.text() == second.text();
                dialog.set_response_enabled("protect", same);
                if same || second.text().is_empty() {
                    second.remove_css_class("error");
                } else {
                    second.add_css_class("error");
                }
            }
        });
    }
    let weak = Rc::downgrade(ui);
    dialog.connect_response(None, move |_, response| {
        let Some(ui) = weak.upgrade().filter(|ui| !ui.closed.get()) else {
            return;
        };
        let password = first.text();
        let password = match response {
            "protect" => Some(password.as_str()),
            "remove" => None,
            _ => return,
        };
        let result = match ui.current.borrow_mut().as_mut() {
            Some(doc) => wordcraft_gnome::saving::set_password(&mut doc.session, password),
            None => return,
        };
        let text = match result {
            Ok(()) if password.is_some() => {
                wordcraft_gnome::t!("Save the document to protect the file").to_owned()
            }
            Ok(()) => wordcraft_gnome::t!("Save the document to remove the password").to_owned(),
            Err(error) => error,
        };
        show_unsaved_changes(&ui);
        ui.toasts.add_toast(Toast::new(&text));
    });
    dialog.present(Some(parent));
}
