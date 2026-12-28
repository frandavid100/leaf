//! Dialogs that work alike: those that apply each change at once, and those that end in
//! one action, with Cancel and that action always in the header.
use super::*;

/// The height a dialog needs for its page, so that a short one is not half empty.
fn fit(dialog: &adw::Dialog, page: &gtk::Widget) {
    const BARS: i32 = 50;
    fn scroller(widget: &gtk::Widget) -> Option<gtk::ScrolledWindow> {
        if let Some(scroll) = widget.downcast_ref::<gtk::ScrolledWindow>() {
            return Some(scroll.clone());
        }
        let mut child = widget.first_child();
        while let Some(widget) = child {
            if let Some(found) = scroller(&widget) {
                return Some(found);
            }
            child = widget.next_sibling();
        }
        None
    }
    let Some(content) = scroller(page).and_then(|scroll| scroll.child()) else {
        return;
    };
    let natural = content
        .measure(gtk::Orientation::Vertical, dialog.content_width())
        .1;
    dialog.set_content_height((natural + BARS).clamp(200, 640));
}

/// Size a dialog of preferences to the page it opens with.
pub(super) fn fit_preferences(dialog: &adw::PreferencesDialog) {
    dialog.connect_map(|dialog| {
        if let Some(page) = dialog.visible_page() {
            fit(dialog.upcast_ref(), page.upcast_ref());
        }
    });
}

pub(super) struct ActionDialog {
    pub(super) dialog: adw::Dialog,
    pub(super) page: adw::PreferencesPage,
    pub(super) apply: gtk::Button,
}
pub(super) fn action(title: &str, name: &str, action: &str) -> ActionDialog {
    let dialog = adw::Dialog::builder()
        .title(title)
        .content_width(460)
        .build();
    dialog.set_widget_name(name);
    let header = HeaderBar::new();
    header.set_show_start_title_buttons(false);
    header.set_show_end_title_buttons(false);
    let cancel = gtk::Button::with_label(wordcraft_gnome::t!("Cancel"));
    let weak = dialog.downgrade();
    cancel.connect_clicked(move |_| {
        if let Some(dialog) = weak.upgrade() {
            dialog.close();
        }
    });
    header.pack_start(&cancel);
    let apply = gtk::Button::with_label(action);
    apply.set_widget_name(&format!("{name}-apply"));
    apply.add_css_class("suggested-action");
    header.pack_end(&apply);
    let page = adw::PreferencesPage::new();
    let toolbar = ToolbarView::new();
    toolbar.add_top_bar(&header);
    toolbar.set_content(Some(&page));
    dialog.set_child(Some(&toolbar));
    dialog.set_default_widget(Some(&apply));
    let weak = page.downgrade();
    dialog.connect_map(move |dialog| {
        if let Some(page) = weak.upgrade() {
            fit(dialog, page.upcast_ref());
        }
    });
    ActionDialog {
        dialog,
        page,
        apply,
    }
}

/// Apply the changes of a dialog while it is open. The answer asks for `commit`, which runs
/// once the person stops for a moment, and at the latest when the dialog closes.
pub(super) fn live(
    ui: &Rc<Ui>,
    dialog: &impl IsA<adw::Dialog>,
    commit: impl Fn(&Rc<Ui>) + 'static,
) -> Rc<dyn Fn()> {
    let document = |ui: &Ui| {
        ui.current
            .borrow()
            .as_ref()
            .map(|d| d.session.document_id())
    };
    let (weak, id) = (Rc::downgrade(ui), document(ui));
    let pending = Rc::new(Cell::new(0u32));
    let waiting = pending.clone();
    let run = Rc::new(move || {
        let Some(ui) = weak.upgrade().filter(|ui| !ui.closed.get()) else {
            return;
        };
        if waiting.replace(0) != 0 && document(&ui) == id {
            commit(&ui);
        }
    });
    let last = run.clone();
    let weak = Rc::downgrade(ui);
    dialog.as_ref().connect_closed(move |_| {
        last();
        if let Some(ui) = weak.upgrade() {
            ui.document_box.grab_focus();
        }
    });
    Rc::new(move || {
        let request = pending.get().wrapping_add(1).max(1);
        pending.set(request);
        let (pending, run) = (pending.clone(), run.clone());
        glib::timeout_add_local_once(std::time::Duration::from_millis(250), move || {
            if pending.get() == request {
                run();
            }
        });
    })
}

/// The language of a document, by its name.
pub(super) struct LanguageRow {
    pub(super) row: adw::ComboRow,
    tags: Vec<String>,
}
impl LanguageRow {
    pub(super) fn new(name: &str, current: &str) -> Self {
        let mut tags: Vec<String> = TEXT_LANGUAGES
            .iter()
            .map(|(tag, _)| tag.to_string())
            .collect();
        tags.extend(wordcraft_gnome::dictionaries::additional_languages());
        tags.push(current.to_owned());
        let mut seen = HashSet::new();
        tags.retain(|tag| !tag.is_empty() && seen.insert(tag.clone()));
        tags.sort_by_cached_key(|tag| localized_language(tag).to_lowercase());
        let names: Vec<String> = tags.iter().map(|tag| localized_language(tag)).collect();
        let names: Vec<&str> = names.iter().map(String::as_str).collect();
        let row = adw::ComboRow::new();
        row.set_title(wordcraft_gnome::t!("Language"));
        row.set_widget_name(name);
        row.set_expression(Some(gtk::PropertyExpression::new(
            gtk::StringObject::static_type(),
            None::<gtk::Expression>,
            "string",
        )));
        row.set_model(Some(&gtk::StringList::new(&names)));
        row.set_enable_search(true);
        row.set_selected(
            tags.iter()
                .position(|tag| tag == current)
                .map_or(gtk::INVALID_LIST_POSITION, |i| i as u32),
        );
        Self { row, tags }
    }
    pub(super) fn tag(&self) -> Option<&str> {
        self.tags
            .get(self.row.selected() as usize)
            .map(String::as_str)
    }
}
