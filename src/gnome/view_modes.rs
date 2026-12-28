//! Whole page and two page views, and the view that new documents open with.
use super::*;
use wordcraft_gnome::{
    preferences::{self, View},
    viewer_layout::Fit,
};

pub(super) fn choose(ui: &Rc<Ui>, fit: Fit) {
    ui.fit.set(fit);
    fit_width(ui);
    remember(ui);
}

/// Keep the current view for the documents opened from now on.
pub(super) fn remember(ui: &Ui) {
    let view = match ui.current.borrow().as_ref() {
        Some(doc) if doc.fit_to_width => View::Fit(ui.fit.get()),
        Some(doc) => View::Zoom(doc.zoom),
        None => return,
    };
    let _ = preferences::set_view(view);
}

pub(super) fn restore(ui: &Rc<Ui>) {
    match preferences::view() {
        View::Fit(fit) => {
            ui.fit.set(fit);
            fit_width(ui);
        }
        View::Zoom(zoom) => zoom_to(ui, zoom),
    }
}

pub(super) fn button(ui: &Rc<Ui>, fit: Fit) -> gtk::Button {
    let (icon, name, label) = if fit == Fit::Spread {
        (
            "view-dual-symbolic",
            "zoom-two-pages",
            wordcraft_gnome::t!("Two Pages"),
        )
    } else {
        (
            "view-paged-symbolic",
            "zoom-whole-page",
            wordcraft_gnome::t!("Whole Page"),
        )
    };
    let button = gtk::Button::from_icon_name(icon);
    button.set_widget_name(name);
    button.set_tooltip_text(Some(label));
    accessible_name(&button, label);
    let weak = Rc::downgrade(ui);
    button.connect_clicked(move |_| {
        if let Some(ui) = weak.upgrade() {
            choose(&ui, fit);
        }
    });
    button
}
