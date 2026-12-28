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
    let group = adw::PreferencesGroup::new();
    let always = adw::SwitchRow::new();
    always.set_title(wordcraft_gnome::t!("Always Show the Words"));
    always.set_subtitle(wordcraft_gnome::t!("In a corner of the window"));
    always.set_widget_name("word-count-always");
    always.set_active(wordcraft_gnome::preferences::word_counter());
    always.connect_active_notify(|row| {
        let _ = wordcraft_gnome::preferences::set_word_counter(row.is_active());
        refresh_counters();
    });
    group.add(&always);
    page.add(&group);
    let toolbar = ToolbarView::new();
    toolbar.add_top_bar(&HeaderBar::new());
    toolbar.set_content(Some(&page));
    dialog.set_child(Some(&toolbar));
    dialog.set_content_height(if selected.is_some() { 720 } else { 500 });
    dialog.present(Some(parent));
}

/// The number of words in a corner of the document, when the person asks for it.
pub(super) struct Counter {
    ui: std::rc::Weak<Ui>,
    button: gtk::Button,
    refresh: Debounce,
    /// The words of the whole document at a revision: moving the caret does not recount.
    counted: Cell<Option<((u64, u64), usize)>>,
}

impl Counter {
    fn update(self: &Rc<Self>) {
        let Some(ui) = self.ui.upgrade().filter(|ui| !ui.closed.get()) else {
            return;
        };
        let on = wordcraft_gnome::preferences::word_counter();
        self.button.set_visible(on);
        let Some(identity) = document_identity(&ui).filter(|_| on) else {
            return;
        };
        let current = ui.current.borrow();
        let Some(doc) = current.as_ref() else { return };
        let total = match self.counted.get() {
            Some((counted, total)) if counted == identity => total,
            _ => statistics::document(&doc.session).words,
        };
        self.counted.set(Some((identity, total)));
        let text = match statistics::selection(&doc.session) {
            Some(selected) => wordcraft_gnome::i18n::interpolate(
                wordcraft_gnome::t!("Words: {selected} of {total}"),
                &[
                    ("selected", selected.words.to_string()),
                    ("total", total.to_string()),
                ],
            ),
            None => wordcraft_gnome::i18n::interpolate(
                wordcraft_gnome::t!("Words: {total}"),
                &[("total", total.to_string())],
            ),
        };
        self.button.set_label(&text);
    }
}

/// Every open tab follows the switch.
fn refresh_counters() {
    let hosts = WORKSPACES.with(|hosts| hosts.borrow().clone());
    for host in hosts {
        for (_, ui) in host.docs.borrow().iter() {
            let counter = ui.word_counter.borrow().clone();
            if let Some(counter) = counter {
                counter.update();
            }
        }
    }
}

pub(super) fn install(ui: &Rc<Ui>, overlay: &gtk::Overlay) {
    let button = gtk::Button::new();
    button.set_widget_name("word-counter");
    button.add_css_class("osd");
    button.add_css_class("word-counter");
    button.set_halign(gtk::Align::End);
    button.set_valign(gtk::Align::End);
    button.set_margin_end(18);
    button.set_margin_bottom(12);
    button.set_focus_on_click(false);
    button.set_tooltip_text(Some(wordcraft_gnome::t!("Word Count")));
    button.set_action_name(Some("win.word-count"));
    overlay.add_overlay(&button);
    let counter = Rc::new(Counter {
        ui: Rc::downgrade(ui),
        button,
        refresh: Debounce::default(),
        counted: Cell::new(None),
    });
    counter.update();
    ui.word_counter.replace(Some(counter));
}

/// The text or the selection may have changed.
pub(super) fn schedule(ui: &Rc<Ui>) {
    let counter = ui.word_counter.borrow().clone();
    if let Some(counter) = counter.filter(|counter| counter.button.get_visible()) {
        let delay = std::time::Duration::from_millis(250);
        counter
            .refresh
            .schedule(&counter, delay, |c| &c.refresh, Counter::update);
    }
}
