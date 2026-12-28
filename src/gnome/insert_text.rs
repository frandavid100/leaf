//! Insert today's date, a symbol or an emoji.
use super::*;

fn list_dialog(title: &str, height: i32) -> (adw::Dialog, HeaderBar, gtk::Box) {
    let dialog = adw::Dialog::builder()
        .title(title)
        .content_width(420)
        .content_height(height)
        .build();
    let toolbar = ToolbarView::new();
    let header = HeaderBar::new();
    toolbar.add_top_bar(&header);
    let content = gtk::Box::new(gtk::Orientation::Vertical, 6);
    content.set_margin_top(12);
    content.set_margin_bottom(18);
    content.set_margin_start(18);
    content.set_margin_end(18);
    let scroll = gtk::ScrolledWindow::new();
    scroll.set_policy(gtk::PolicyType::Never, gtk::PolicyType::Automatic);
    scroll.set_child(Some(&content));
    toolbar.set_content(Some(&scroll));
    dialog.set_child(Some(&toolbar));
    (dialog, header, content)
}

fn insert(ui: &std::rc::Weak<Ui>, dialog: &glib::WeakRef<adw::Dialog>, edit: Edit) {
    if let Some(dialog) = dialog.upgrade() {
        dialog.close();
    }
    if let Some(ui) = ui.upgrade().filter(|ui| !ui.closed.get()) {
        ui.document_box.grab_focus();
        apply_user_edit(&ui, edit);
    }
}

pub(super) fn show_dates(ui: &Rc<Ui>, parent: &ApplicationWindow) {
    let language = match ui.current.borrow().as_ref() {
        Some(doc) => wordcraft_gnome::dates::language(&doc.session),
        None => return,
    };
    let Ok(now) = glib::DateTime::now_local() else {
        return;
    };
    let now = wordcraft_gnome::dates::Moment {
        year: now.year(),
        month: now.month() as u32,
        day: now.day_of_month() as u32,
        weekday: now.day_of_week() as u32,
        hour: now.hour() as u32,
        minute: now.minute() as u32,
    };
    let (dialog, _, content) = list_dialog(wordcraft_gnome::t!("Date and Time"), 460);
    dialog.set_widget_name("insert-date-dialog");
    let group = adw::PreferencesGroup::new();
    group.set_description(Some(wordcraft_gnome::t!(
        "Inserted as text that does not change. For a date that updates itself, use Automatic Fields."
    )));
    for text in wordcraft_gnome::dates::forms(&language, now) {
        let row = adw::ActionRow::new();
        row.set_title(&text);
        row.set_activatable(true);
        let (ui, dialog) = (Rc::downgrade(ui), dialog.downgrade());
        row.connect_activated(move |_| insert(&ui, &dialog, Edit::Date(text.clone())));
        group.add(&row);
    }
    content.append(&group);
    dialog.present(Some(parent));
}

fn groups() -> [(&'static str, &'static str); 6] {
    [
        (
            wordcraft_gnome::t!("Punctuation"),
            "«»“”‘’„‹›—–…·•¡¿§¶†‡′″‰©®™ªº№",
        ),
        (wordcraft_gnome::t!("Currency"), "€£$¥¢₿₹₽₩₺"),
        (
            wordcraft_gnome::t!("Mathematics"),
            "±×÷−≈≠≤≥∞√∑∏∫∂∆∇∈∉∩∪⊂⊃∀∃∴½¼¾⅓⅔¹²³°µ",
        ),
        (wordcraft_gnome::t!("Arrows"), "←→↑↓↔↕⇐⇒⇑⇓⇔↩↪↳"),
        (
            wordcraft_gnome::t!("Greek Letters"),
            "αβγδεζηθικλμνξοπρστυφχψωΓΔΘΛΞΠΣΦΨΩ",
        ),
        (
            wordcraft_gnome::t!("Shapes and Marks"),
            "✓✗☐☑☒★☆■□▪▫●○◆◇▲△▼▽♠♣♥♦♪♫",
        ),
    ]
}

pub(super) fn show_symbols(ui: &Rc<Ui>, parent: &ApplicationWindow) {
    let (dialog, header, content) = list_dialog(wordcraft_gnome::t!("Symbols and Emoji"), 560);
    dialog.set_widget_name("insert-symbol-dialog");
    let (weak_ui, weak_dialog) = (Rc::downgrade(ui), dialog.downgrade());
    let choose: Rc<dyn Fn(&str)> = Rc::new(move |text| {
        let _ = wordcraft_gnome::preferences::add_recent_symbol(text);
        insert(&weak_ui, &weak_dialog, Edit::Symbol(text.to_owned()));
    });
    let emoji = gtk::EmojiChooser::new();
    let chosen = choose.clone();
    emoji.connect_emoji_picked(move |_, text| chosen(text));
    let button = gtk::MenuButton::new();
    button.set_label(wordcraft_gnome::t!("Emoji"));
    button.set_widget_name("insert-emoji");
    button.set_popover(Some(&emoji));
    header.pack_start(&button);

    let recent = wordcraft_gnome::preferences::recent_symbols();
    let recent = (!recent.is_empty()).then(|| (wordcraft_gnome::t!("Recently Used"), recent));
    let fixed = groups()
        .map(|(title, symbols)| (title, symbols.chars().map(String::from).collect::<Vec<_>>()));
    for (title, symbols) in recent.into_iter().chain(fixed) {
        let label = gtk::Label::new(Some(title));
        label.add_css_class("heading");
        label.set_xalign(0.0);
        label.set_margin_top(6);
        content.append(&label);
        let flow = gtk::FlowBox::new();
        flow.set_selection_mode(gtk::SelectionMode::None);
        flow.set_homogeneous(true);
        flow.set_min_children_per_line(8);
        flow.set_max_children_per_line(10);
        flow.update_property(&[gtk::accessible::Property::Label(title)]);
        for symbol in symbols {
            let button = gtk::Button::with_label(&symbol);
            button.add_css_class("flat");
            let choose = choose.clone();
            button.connect_clicked(move |_| choose(&symbol));
            let child = gtk::FlowBoxChild::new();
            // The button takes the keyboard focus, not its cell.
            child.set_focusable(false);
            child.set_child(Some(&button));
            flow.append(&child);
        }
        content.append(&flow);
    }
    dialog.present(Some(parent));
}
