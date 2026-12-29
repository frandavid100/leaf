//! The personal dictionary and the person's own replacements, inside Preferences.
use super::*;
use wordcraft_gnome::{autocorrect, proofing};

fn subpage(title: &str, name: &str) -> (adw::NavigationPage, adw::PreferencesPage) {
    let content = adw::PreferencesPage::new();
    let toolbar = ToolbarView::new();
    toolbar.add_top_bar(&HeaderBar::new());
    toolbar.set_content(Some(&content));
    let page = adw::NavigationPage::new(&toolbar, title);
    page.set_widget_name(name);
    (page, content)
}

fn opener(title: &str, name: &str) -> adw::ActionRow {
    let row = adw::ActionRow::new();
    row.set_title(title);
    row.set_widget_name(name);
    row.set_activatable(true);
    row.add_suffix(&gtk::Image::from_icon_name("go-next-symbolic"));
    row
}

/// A row that opens a page with the given groups, built when the person asks for it.
pub(super) fn group_row(
    dialog: &adw::PreferencesDialog,
    title: &'static str,
    subtitle: &str,
    name: &str,
    groups: impl Fn(&adw::PreferencesDialog) -> Vec<adw::PreferencesGroup> + 'static,
) -> adw::ActionRow {
    let row = opener(title, name);
    row.set_subtitle(subtitle);
    let (dialog, page_name) = (dialog.downgrade(), format!("{name}-page"));
    row.connect_activated(move |_| {
        if let Some(dialog) = dialog.upgrade() {
            let (page, content) = subpage(title, &page_name);
            for group in groups(&dialog) {
                content.add(&group);
            }
            dialog.push_subpage(&page);
        }
    });
    row
}

fn delete_button(word: &str) -> gtk::Button {
    let button = gtk::Button::from_icon_name("user-trash-symbolic");
    button.set_valign(gtk::Align::Center);
    button.add_css_class("flat");
    let label = wordcraft_gnome::i18n::interpolate(
        wordcraft_gnome::t!("Delete “{word}”"),
        &[("word", word.to_owned())],
    );
    button.set_tooltip_text(Some(&label));
    accessible_name(&button, &label);
    button
}

fn report(dialog: &glib::WeakRef<adw::PreferencesDialog>, error: &str) {
    if let Some(dialog) = dialog.upgrade() {
        dialog.add_toast(Toast::new(error));
    }
}

fn check_spelling_again() {
    let ui = WORKSPACES.with(|hosts| hosts.borrow().iter().find_map(|host| selected_ui(host)));
    if let Some(ui) = ui {
        refresh_all_proofing(&ui);
    }
}

fn use_replacements() {
    let entries = autocorrect::engine_entries();
    WORKSPACES.with(|hosts| {
        for host in hosts.borrow().iter() {
            for (_, ui) in host.docs.borrow().iter() {
                if let Some(doc) = ui.current.borrow_mut().as_mut() {
                    doc.session.prefs.autocorrect.entries = entries.clone();
                }
            }
        }
    });
}

/// One row for each word, with a button that deletes it.
fn word_row(word: &str, dialog: &glib::WeakRef<adw::PreferencesDialog>) -> adw::ActionRow {
    let row = adw::ActionRow::new();
    row.set_use_markup(false);
    row.set_title(word);
    let delete = delete_button(word);
    row.add_suffix(&delete);
    let (word, dialog, weak) = (word.to_owned(), dialog.clone(), row.downgrade());
    delete.connect_clicked(
        move |_| match proofing::change_personal_word(&word, false) {
            Ok(()) => {
                remove_row(&weak);
                check_spelling_again();
            }
            Err(error) => report(&dialog, &error),
        },
    );
    row
}

fn remove_row(row: &glib::WeakRef<adw::ActionRow>) {
    let Some(row) = row.upgrade() else { return };
    if let Some(group) = row
        .ancestor(adw::PreferencesGroup::static_type())
        .and_downcast::<adw::PreferencesGroup>()
    {
        group.remove(&row);
    }
}

pub(super) fn dictionary_row(dialog: &adw::PreferencesDialog) -> adw::ActionRow {
    let title = wordcraft_gnome::t!("Personal Dictionary");
    let row = opener(title, "preferences-personal-dictionary");
    let dialog = dialog.downgrade();
    row.connect_activated(move |_| {
        let Some(owner) = dialog.upgrade() else {
            return;
        };
        let (page, content) = subpage(title, "personal-dictionary");
        let add = adw::PreferencesGroup::new();
        add.set_description(Some(wordcraft_gnome::t!(
            "Words that Leaf does not mark as misspelled."
        )));
        let entry = adw::EntryRow::new();
        entry.set_title(wordcraft_gnome::t!("Add Word"));
        entry.set_widget_name("personal-dictionary-add");
        entry.set_show_apply_button(true);
        add.add(&entry);
        content.add(&add);
        let list = adw::PreferencesGroup::new();
        list.set_widget_name("personal-dictionary-words");
        for word in proofing::personal_words() {
            list.add(&word_row(&word, &dialog));
        }
        content.add(&list);
        let (dialog, list) = (dialog.clone(), list.downgrade());
        entry.connect_apply(move |entry| {
            // The dictionary does not tell capitals apart.
            let word = entry.text().trim().to_lowercase();
            if proofing::personal_words().contains(&word) {
                entry.set_text("");
                return;
            }
            match proofing::change_personal_word(&word, true) {
                Ok(()) => {
                    if let Some(list) = list.upgrade() {
                        list.add(&word_row(&word, &dialog));
                    }
                    entry.set_text("");
                    check_spelling_again();
                }
                Err(error) => report(&dialog, &error),
            }
        });
        owner.push_subpage(&page);
    });
    row
}

fn replacement_row(
    from: &str,
    to: &str,
    dialog: &glib::WeakRef<adw::PreferencesDialog>,
) -> adw::ActionRow {
    let row = adw::ActionRow::new();
    row.set_use_markup(false);
    row.set_title(from);
    row.set_subtitle(to);
    let delete = delete_button(from);
    row.add_suffix(&delete);
    let (from, dialog, weak) = (from.to_owned(), dialog.clone(), row.downgrade());
    delete.connect_clicked(move |_| match autocorrect::remove_replacement(&from) {
        Ok(()) => {
            remove_row(&weak);
            use_replacements();
        }
        Err(error) => report(&dialog, &error),
    });
    row
}

pub(super) fn replacements_row(dialog: &adw::PreferencesDialog) -> adw::ActionRow {
    let title = wordcraft_gnome::t!("Your Own Replacements");
    let row = opener(title, "preferences-own-replacements");
    let dialog = dialog.downgrade();
    row.connect_activated(move |_| {
        let Some(owner) = dialog.upgrade() else {
            return;
        };
        let (page, content) = subpage(title, "own-replacements");
        let add = adw::PreferencesGroup::new();
        add.set_description(Some(wordcraft_gnome::t!(
            "Leaf writes the full text when you type the short one and a space."
        )));
        let from = adw::EntryRow::new();
        from.set_title(wordcraft_gnome::t!("When Typing"));
        from.set_widget_name("own-replacement-from");
        let to = adw::EntryRow::new();
        to.set_title(wordcraft_gnome::t!("Replace With"));
        to.set_widget_name("own-replacement-to");
        add.add(&from);
        add.add(&to);
        let button = gtk::Button::with_label(wordcraft_gnome::t!("Add"));
        button.set_widget_name("own-replacement-add");
        button.add_css_class("flat");
        add.set_header_suffix(Some(&button));
        content.add(&add);
        let list = adw::PreferencesGroup::new();
        for (from, to) in autocorrect::replacements() {
            list.add(&replacement_row(&from, &to, &dialog));
        }
        content.add(&list);
        // Rebuilding the list keeps one row when an entry changes.
        let list = Rc::new(RefCell::new(list));
        let (dialog, content) = (dialog.clone(), content.downgrade());
        let from_ref = from.downgrade();
        let to_ref = to.downgrade();
        let save = Rc::new(move || {
            let (Some(from), Some(to), Some(content)) =
                (from_ref.upgrade(), to_ref.upgrade(), content.upgrade())
            else {
                return;
            };
            if let Err(error) = autocorrect::add_replacement(&from.text(), &to.text()) {
                report(&dialog, &error);
                return;
            }
            use_replacements();
            let fresh = adw::PreferencesGroup::new();
            for (from, to) in autocorrect::replacements() {
                fresh.add(&replacement_row(&from, &to, &dialog));
            }
            content.remove(&list.replace(fresh.clone()));
            content.add(&fresh);
            from.set_text("");
            to.set_text("");
            from.grab_focus();
        });
        let activate = save.clone();
        to.connect_entry_activated(move |_| activate());
        button.connect_clicked(move |_| save());
        owner.push_subpage(&page);
    });
    row
}
