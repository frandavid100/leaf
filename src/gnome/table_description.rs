//! The table's accessible description, separate from its visible caption.
use super::*;
use serde_json::json;
use wordcraft_gnome::tables;

pub(super) fn show(ui: &Rc<Ui>) {
    // A caption selects its table, as in the other table tools.
    if !tools_change(ui, use_table_target) {
        return;
    }
    let target = |ui: &Rc<Ui>| {
        ui.current.borrow().as_ref().and_then(|d| {
            let focus = &d.session.sel.focus;
            let (path, _, _) = focus.path.cell()?;
            Some((focus.story, path, tables::description(&d.session)?))
        })
    };
    let Some(opened) = target(ui) else { return };
    let identity = document_identity(ui);
    let Some((window, root, save)) = image_options::dialog(
        ui,
        wordcraft_gnome::t!("Table Description"),
        wordcraft_gnome::t!("Save"),
    ) else {
        return;
    };
    window.set_widget_name("table-description-dialog");
    window.set_content_height(360);
    save.set_widget_name("table-description-save");
    let hint = gtk::Label::new(Some(wordcraft_gnome::t!(
        "Explain what the table shows for people who cannot see it. It is separate from the visible caption and does not mark header cells. DOCX files keep it; ODT and PDF files do not."
    )));
    hint.set_wrap(true);
    hint.set_xalign(0.);
    root.append(&hint);
    let text = gtk::TextView::new();
    text.set_widget_name("table-description-text");
    text.set_wrap_mode(gtk::WrapMode::WordChar);
    text.set_accepts_tab(false);
    text.buffer().set_text(&opened.2);
    accessible_name(&text, wordcraft_gnome::t!("Table Description"));
    let scroll = gtk::ScrolledWindow::new();
    scroll.set_vexpand(true);
    scroll.set_child(Some(&text));
    root.append(&scroll);
    let error = gtk::Label::new(None);
    error.set_wrap(true);
    error.add_css_class("error");
    root.append(&error);
    let weak = Rc::downgrade(ui);
    let w = window.downgrade();
    save.connect_clicked(move |_| {
        let (Some(ui), Some(w)) = (weak.upgrade(), w.upgrade()) else {
            return;
        };
        let shown = ui
            .host
            .upgrade()
            .is_some_and(|h| selected_ui(&h).is_some_and(|u| Rc::ptr_eq(&ui, &u)));
        if ui.closed.get()
            || !shown
            || document_identity(&ui) != identity
            || target(&ui).as_ref() != Some(&opened)
        {
            error.set_text(wordcraft_gnome::t!(
                "The document has changed; open this dialog again."
            ));
            return;
        }
        let b = text.buffer();
        let value = b.text(&b.start_iter(), &b.end_iter(), true).to_string();
        if value == opened.2
            || tools_change(&ui, |s| {
                s.run("table.altText", &json!({"text":value}))
                    .map(|_| ())
                    .map_err(|e| e.to_string())
            })
        {
            w.close();
        }
    });
}
