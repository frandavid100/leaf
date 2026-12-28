//! Page color, watermark and drop cap controls.
use super::*;
use wordcraft_gnome::page_background::{self, Background};

fn hex_color(hex: Option<&str>) -> gdk::RGBA {
    hex.and_then(|hex| gdk::RGBA::parse(format!("#{hex}")).ok())
        .unwrap_or_else(|| gdk::RGBA::new(1., 0.97, 0.88, 1.))
}

/// The dialog, when there is a document, so that the caller can follow its closing.
pub(super) fn show(ui: &Rc<Ui>, parent: &ApplicationWindow) -> Option<adw::PreferencesDialog> {
    let old = page_background::current(&ui.current.borrow().as_ref()?.session);
    let dialog = preferences_dialog(wordcraft_gnome::t!("Page Background"));
    dialog.set_search_enabled(false);
    dialog.set_widget_name("page-background");
    let page = panel_page(&dialog, wordcraft_gnome::t!("Page Background"));
    let group = panel_group(&page, wordcraft_gnome::t!("Page Color"));
    group.set_description(Some(wordcraft_gnome::t!(
        "The color also appears in PDF files. Printing it uses a lot of ink."
    )));
    let colored = adw::SwitchRow::new();
    colored.set_title(wordcraft_gnome::t!("Color the Pages"));
    colored.set_widget_name("page-background-colored");
    colored.set_active(old.color.is_some());
    group.add(&colored);
    let color =
        gtk::ColorDialogButton::new(Some(gtk::ColorDialog::builder().with_alpha(false).build()));
    color.set_rgba(&hex_color(old.color.as_deref()));
    color.set_valign(gtk::Align::Center);
    accessible_name(&color, wordcraft_gnome::t!("Page Color"));
    let color_row = adw::ActionRow::new();
    color_row.set_title(wordcraft_gnome::t!("Color"));
    color_row.add_suffix(&color);
    color_row.set_activatable_widget(Some(&color));
    colored
        .bind_property("active", &color_row, "sensitive")
        .sync_create()
        .build();
    group.add(&color_row);

    let group = panel_group(&page, wordcraft_gnome::t!("Watermark"));
    group.set_description(Some(wordcraft_gnome::t!(
        "Large, pale text behind the content of every page."
    )));
    let text = adw::EntryRow::new();
    text.set_title(wordcraft_gnome::t!("Text"));
    text.set_widget_name("page-background-watermark");
    text.set_text(&old.watermark);
    // The text of every page changes when it is finished, not with each letter.
    text.set_show_apply_button(true);
    group.add(&text);
    let diagonal = adw::SwitchRow::new();
    diagonal.set_title(wordcraft_gnome::t!("Diagonal"));
    diagonal.set_active(old.diagonal);
    let common = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    common.set_margin_top(12);
    common.set_halign(gtk::Align::Center);
    let mut words = Vec::new();
    for word in [
        wordcraft_gnome::t!("Draft"),
        wordcraft_gnome::t!("Confidential"),
        wordcraft_gnome::t!("Sample"),
    ] {
        let button = gtk::Button::with_label(word);
        button.add_css_class("pill");
        common.append(&button);
        words.push((word, button));
    }
    group.add(&diagonal);
    group.add(&common);

    let change = {
        let (colored, color) = (colored.clone(), color.clone());
        let (text, diagonal) = (text.clone(), diagonal.clone());
        dialogs::live(ui, &dialog, move |ui| {
            let new = Background {
                color: colored.is_active().then(|| {
                    rgba_hex(&color.rgba())
                        .trim_start_matches('#')
                        .to_uppercase()
                }),
                watermark: text.text().into(),
                diagonal: diagonal.is_active(),
            };
            tools_change(ui, |s| page_background::apply(s, &new).map(|_| ()));
        })
    };
    let request = change.clone();
    colored.connect_active_notify(move |_| request());
    let request = change.clone();
    color.connect_rgba_notify(move |_| request());
    let request = change.clone();
    text.connect_apply(move |_| request());
    let request = change.clone();
    diagonal.connect_active_notify(move |_| request());
    for (word, button) in words {
        let (text, request) = (text.downgrade(), change.clone());
        button.connect_clicked(move |_| {
            if let Some(text) = text.upgrade() {
                // Without this the row would go on offering to apply its text.
                text.set_show_apply_button(false);
                text.set_text(&word.to_uppercase());
                text.set_show_apply_button(true);
                request();
            }
        });
    }
    dialog.present(Some(parent));
    Some(dialog)
}

pub(super) fn install(host: &Rc<Workspace>) {
    window_action(host, "page-background", |h| {
        if let Some(ui) = selected_ui(h) {
            show(&ui, &h.window);
        }
    });
    for position in ["dropped", "margin", "none"] {
        window_action(host, &format!("drop-cap-{position}"), move |h| {
            if let Some(ui) = selected_ui(h) {
                tools_change(&ui, |s| page_background::drop_cap(s, position));
                ui.document_box.grab_focus();
            }
        });
    }
}
