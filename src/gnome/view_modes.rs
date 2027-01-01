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

/// Zoom in the document menu: one list with the two steps and every choice by name.
pub(super) fn controls(ui: &Rc<Ui>) -> gtk::Box {
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    row.set_widget_name("zoom-controls");
    row.set_margin_top(6);
    row.set_margin_bottom(6);
    row.set_margin_start(12);
    row.set_margin_end(6);
    let title = gtk::Label::new(Some(wordcraft_gnome::t!("Zoom")));
    title.set_xalign(0.);
    title.set_hexpand(true);
    row.append(&title);
    let list = gtk::Box::new(gtk::Orientation::Vertical, 2);
    let popover = gtk::Popover::new();
    popover.add_css_class("plain-rows");
    popover.set_child(Some(&list));
    // The steps come first and keep the list open, to press them several times.
    let steps = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    steps.set_margin_bottom(4);
    let value = gtk::Label::new(None);
    value.set_hexpand(true);
    ui.zoom_label
        .bind_property("label", &value, "label")
        .sync_create()
        .build();
    for (button, icon, name) in [
        (&ui.zoom_out, "list-remove-symbolic", "zoom-out"),
        (&ui.zoom_in, "list-add-symbolic", "zoom-in"),
    ] {
        button.replace_label(Some(&gtk::Image::from_icon_name(icon)));
        button.set_widget_name(name);
        steps.append(button);
    }
    steps.insert_child_after(&value, Some(&ui.zoom_out));
    list.append(&steps);
    list.append(&gtk::Separator::new(gtk::Orientation::Horizontal));
    let add = |label: &str, name: &str, choose: Box<dyn Fn(&Rc<Ui>)>| {
        let button = style_menu_button(label);
        button.set_widget_name(name);
        let (weak, popover) = (Rc::downgrade(ui), popover.downgrade());
        button.connect_clicked(move |_| {
            if let Some(popover) = popover.upgrade() {
                popover.popdown();
            }
            if let Some(ui) = weak.upgrade() {
                choose(&ui);
            }
        });
        list.append(&button);
    };
    for (label, name, fit) in [
        (
            wordcraft_gnome::t!("Fit Width"),
            "zoom-fit-width",
            Fit::Width,
        ),
        (
            wordcraft_gnome::t!("Whole Page"),
            "zoom-whole-page",
            Fit::Page,
        ),
        (
            wordcraft_gnome::t!("Two Pages"),
            "zoom-two-pages",
            Fit::Spread,
        ),
    ] {
        add(label, name, Box::new(move |ui| choose(ui, fit)));
    }
    list.append(&gtk::Separator::new(gtk::Orientation::Horizontal));
    for percent in [50, 75, 100, 125, 150, 200] {
        let choose = move |ui: &Rc<Ui>| {
            if let Some(doc) = ui.current.borrow_mut().as_mut() {
                doc.fit_to_width = false;
            }
            zoom_to(ui, percent as f32 / 100.);
            remember(ui);
        };
        add(
            &format!("{percent} %"),
            &format!("zoom-{percent}"),
            Box::new(choose),
        );
    }
    let level = gtk::MenuButton::new();
    level.set_widget_name("zoom-level");
    let label = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    label.append(&ui.zoom_label);
    label.append(&gtk::Image::from_icon_name("pan-down-symbolic"));
    level.set_child(Some(&label));
    level.set_popover(Some(&popover));
    level.set_tooltip_text(Some(wordcraft_gnome::t!("Choose the Zoom")));
    accessible_name(&level, wordcraft_gnome::t!("Choose the Zoom"));
    row.append(&level);
    row
}
