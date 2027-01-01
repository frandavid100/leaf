//! Shared GTK tree helpers; no document or panel state.
use super::*;
use std::collections::HashMap;

pub(super) fn clear_box(parent: &gtk::Box) {
    while let Some(child) = parent.first_child() {
        parent.remove(&child);
    }
}

/// Change what a button shows when it was made with a text. GTK names the button after that
/// label and keeps an empty list once it is gone; Ubuntu's GTK 4.14, the one in the AppImage,
/// closes the program when a screen reader then asks for the button's keys (issue 437).
pub(super) trait ReplaceLabel {
    fn replace_label(&self, child: Option<&impl IsA<gtk::Widget>>);
}
impl ReplaceLabel for gtk::Button {
    fn replace_label(&self, child: Option<&impl IsA<gtk::Widget>>) {
        self.set_child(child);
        self.reset_relation(gtk::AccessibleRelation::LabelledBy);
    }
}

/// Find a named native widget in a contained panel or diagnostic fixture.
/// GTK looks for the pointer again whenever a tooltip is set, even to the same text, and
/// waits for the display to answer. Controls that follow the cursor are refreshed on every
/// key, so they only set a tooltip that changes.
pub(super) trait FollowingTooltip {
    fn follow_tooltip(&self, text: Option<&str>);
}
impl<W: IsA<gtk::Widget>> FollowingTooltip for W {
    fn follow_tooltip(&self, text: Option<&str>) {
        if self.tooltip_text().as_deref() != text {
            self.set_tooltip_text(text);
        }
    }
}

pub(super) fn find_widget(root: &impl IsA<gtk::Widget>, name: &str) -> Option<gtk::Widget> {
    let root = root.as_ref();
    if root.widget_name() == name {
        return Some(root.clone());
    }
    let mut child = root.first_child();
    while let Some(w) = child {
        if let Some(found) = find_widget(&w, name) {
            return Some(found);
        }
        child = w.next_sibling();
    }
    None
}

/// The widgets under `root` whose names start in one of these ways, the first of each name.
pub(super) fn named_widgets(
    root: &impl IsA<gtk::Widget>,
    starts: &[&str],
) -> HashMap<String, gtk::Widget> {
    fn walk(w: gtk::Widget, starts: &[&str], found: &mut HashMap<String, gtk::Widget>) {
        let name = w.widget_name();
        if starts.iter().any(|s| name.starts_with(s)) {
            found.entry(name.into()).or_insert_with(|| w.clone());
        }
        let mut child = w.first_child();
        while let Some(w) = child {
            child = w.next_sibling();
            walk(w, starts, found);
        }
    }
    let mut found = HashMap::new();
    walk(root.as_ref().clone(), starts, &mut found);
    found
}

/// The text of a panel that has nothing to show yet: what is missing and how it gets there.
pub(super) fn empty_state() -> gtk::Label {
    let label = gtk::Label::new(None);
    label.set_wrap(true);
    label.set_justify(gtk::Justification::Center);
    label.set_max_width_chars(28);
    label.set_margin_start(12);
    label.set_margin_end(12);
    label.set_margin_top(18);
    label.add_css_class("dim-label");
    label
}

pub(super) fn set_empty(label: &gtk::Label, title: &str, description: &str) {
    label.set_markup(&format!(
        "<b>{}</b>\n<small>{}</small>",
        glib::markup_escape_text(title),
        glib::markup_escape_text(description)
    ));
}

/// Say what was done and offer to go back. The offer ends with the next change, because
/// undoing would then take away something else.
pub(super) fn offer_undo(ui: &Rc<Ui>, text: &str) {
    let toast = toast(text);
    toast.set_button_label(Some(wordcraft_gnome::t!("Undo")));
    let identity = document_identity(ui);
    let weak = Rc::downgrade(ui);
    toast.connect_button_clicked(move |_| {
        if let Some(ui) = weak
            .upgrade()
            .filter(|ui| !ui.closed.get() && document_identity(ui) == identity)
        {
            apply_user_edit(&ui, Edit::Undo);
            ui.document_box.grab_focus();
        }
    });
    if let Some((_, old)) = ui.undo_offer.replace(Some((identity, toast.clone()))) {
        old.dismiss();
    }
    ui.toasts.add_toast(toast);
}

pub(super) fn expire_undo_offer(ui: &Ui) {
    let expired = ui
        .undo_offer
        .borrow()
        .as_ref()
        .is_some_and(|(identity, _)| *identity != document_identity(ui));
    if expired && let Some((_, toast)) = ui.undo_offer.take() {
        toast.dismiss();
    }
}

/// A passing notice. Notices of one sentence end without a period, whoever wrote the text.
pub(super) fn toast(text: &str) -> Toast {
    let text = match text.strip_suffix('.') {
        Some(short) if !short.contains(". ") && !short.ends_with('.') => short,
        _ => text,
    };
    let toast = Toast::new(text);
    toast.set_use_markup(false);
    toast
}
