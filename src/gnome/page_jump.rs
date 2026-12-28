//! Go to a page by its number.
use super::*;

pub(super) fn show(ui: &Rc<Ui>, parent: &ApplicationWindow) {
    let (current, total) = {
        let value = ui.current.borrow();
        let Some(doc) = value.as_ref() else { return };
        (doc.active + 1, doc.sizes.len())
    };
    let dialog = adw::AlertDialog::new(
        Some(wordcraft_gnome::t!("Go to Page")),
        Some(&wordcraft_gnome::i18n::interpolate(
            wordcraft_gnome::t!("Page number, from 1 to {total}"),
            &[("total", total.to_string())],
        )),
    );
    dialog.set_widget_name("go-to-page");
    let entry = gtk::Entry::new();
    entry.set_widget_name("go-to-page-number");
    entry.set_input_purpose(gtk::InputPurpose::Digits);
    entry.set_text(&current.to_string());
    entry.set_activates_default(true);
    accessible_name(&entry, wordcraft_gnome::t!("Page Number"));
    dialog.set_extra_child(Some(&entry));
    dialog.add_response("cancel", wordcraft_gnome::t!("Cancel"));
    dialog.add_response("go", wordcraft_gnome::t!("Go"));
    dialog.set_response_appearance("go", adw::ResponseAppearance::Suggested);
    dialog.set_default_response(Some("go"));
    dialog.set_close_response("cancel");
    dialog.set_focus(Some(&entry));
    let page = move |entry: &gtk::Entry| {
        let number = entry.text().trim().parse::<usize>().ok()?;
        (1..=total).contains(&number).then(|| number - 1)
    };
    let weak = dialog.downgrade();
    entry.connect_changed(move |entry| {
        if let Some(dialog) = weak.upgrade() {
            dialog.set_response_enabled("go", page(entry).is_some());
        }
    });
    let weak = Rc::downgrade(ui);
    dialog.connect_response(None, move |_, response| {
        let Some(ui) = weak.upgrade().filter(|ui| !ui.closed.get()) else {
            return;
        };
        if response == "go"
            && let Some(page) = page(&entry)
        {
            ui.caret_navigation_generation
                .set(ui.caret_navigation_generation.get().wrapping_add(1));
            jump_to(&ui, page);
        }
        ui.document_box.grab_focus();
    });
    dialog.present(Some(parent));
}
