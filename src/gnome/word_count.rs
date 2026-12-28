//! Word count of the document and of the selected text.
use super::*;
use wordcraft_gnome::statistics::{self, Counts};

fn add_rows(group: &adw::PreferencesGroup, name: &str, values: &[(&str, &str, usize)]) {
    for (title, id, value) in values {
        let row = adw::ActionRow::new();
        row.set_title(title);
        let number = gtk::Label::new(Some(&value.to_string()));
        number.set_widget_name(&format!("word-count-{name}-{id}"));
        number.set_selectable(true);
        number.add_css_class("numeric");
        row.add_suffix(&number);
        group.add(&row);
    }
}

fn rows(counts: Counts) -> [(&'static str, &'static str, usize); 4] {
    [
        (wordcraft_gnome::t!("Words"), "words", counts.words),
        (
            wordcraft_gnome::t!("Characters"),
            "characters",
            counts.characters,
        ),
        (
            wordcraft_gnome::t!("Characters without Spaces"),
            "characters-no-spaces",
            counts.characters_no_spaces,
        ),
        (
            wordcraft_gnome::t!("Paragraphs"),
            "paragraphs",
            counts.paragraphs,
        ),
    ]
}

pub(super) fn show(ui: &Rc<Ui>, parent: &ApplicationWindow) {
    let (document, selected, pages) = {
        let current = ui.current.borrow();
        let Some(doc) = current.as_ref() else { return };
        (
            statistics::document(&doc.session),
            statistics::selection(&doc.session),
            doc.sizes.len(),
        )
    };
    let dialog = adw::Dialog::builder()
        .title(wordcraft_gnome::t!("Word Count"))
        .content_width(400)
        .build();
    dialog.set_widget_name("word-count-dialog");
    let page = adw::PreferencesPage::new();
    if let Some(selected) = selected {
        let group = adw::PreferencesGroup::new();
        group.set_title(wordcraft_gnome::t!("Selection"));
        add_rows(&group, "selection", &rows(selected));
        page.add(&group);
    }
    let group = adw::PreferencesGroup::new();
    group.set_title(wordcraft_gnome::t!("Document"));
    group.set_description(Some(wordcraft_gnome::t!(
        "Includes notes and text boxes, but not headers and footers."
    )));
    add_rows(
        &group,
        "document",
        &[(wordcraft_gnome::t!("Pages"), "pages", pages)],
    );
    add_rows(&group, "document", &rows(document));
    page.add(&group);
    let toolbar = ToolbarView::new();
    toolbar.add_top_bar(&HeaderBar::new());
    toolbar.set_content(Some(&page));
    dialog.set_child(Some(&toolbar));
    dialog.set_content_height(if selected.is_some() { 640 } else { 440 });
    dialog.present(Some(parent));
}
