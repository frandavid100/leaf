use super::*;

// Native GMenu/PopoverMenu rows: normal labels, right-hand accelerators,
// separators and disabled history actions, as in Files.
pub(super) fn selected_ui(host: &Workspace) -> Option<Rc<Ui>> {
    let page = host.tabs.selected_page()?;
    host.docs
        .borrow()
        .iter()
        .find(|(p, _)| *p == page)
        .map(|(_, u)| u.clone())
}
pub(super) fn window_document(window: &ApplicationWindow) -> Option<Rc<Ui>> {
    let host = WORKSPACES.with(|hosts| {
        let hosts = hosts.borrow();
        hosts.iter().find(|h| h.window == *window).cloned()
    })?;
    selected_ui(&host)
}
pub(super) fn refresh_main_actions(host: &Workspace) {
    let ui = selected_ui(host);
    let (undo, redo) = ui
        .as_ref()
        .and_then(|u| {
            u.current
                .borrow()
                .as_ref()
                .map(|d| (d.session.can_undo(), d.session.can_redo()))
        })
        .unwrap_or((false, false));
    let (can_bookmark, can_comment) = ui
        .as_ref()
        .and_then(|u| {
            u.current.borrow().as_ref().map(|d| {
                (
                    wordcraft_gnome::annotations::can_bookmark(&d.session),
                    wordcraft_gnome::annotations::can_comment(&d.session),
                )
            })
        })
        .unwrap_or_default();
    let can_caption = ui.as_ref().is_some_and(|u| {
        u.current
            .borrow()
            .as_ref()
            .is_some_and(|d| wordcraft_gnome::references::caption_kind(&d.session).is_some())
    });
    for (name, on) in [
        ("insert-caption", can_caption),
        ("insert-bookmark", can_bookmark),
        ("insert-comment", can_comment),
        ("undo", undo),
        ("redo", redo),
        ("repeat", ui.as_ref().is_some_and(|u| repeat_available(u))),
        ("tab-overview", host.tabs.n_pages() > 0),
        (
            "print",
            ui.as_ref().is_some_and(|u| {
                u.current.borrow().is_some() && u.printing.pending.borrow().is_none()
            }),
        ),
    ] {
        if let Some(a) = host
            .window
            .lookup_action(name)
            .and_then(|a| a.downcast::<gio::SimpleAction>().ok())
        {
            a.set_enabled(on);
        }
    }
    if let Some(action) = host
        .window
        .lookup_action("editing-mode")
        .and_then(|a| a.downcast::<gio::SimpleAction>().ok())
    {
        let reviewing = ui
            .as_ref()
            .and_then(|u| {
                u.current
                    .borrow()
                    .as_ref()
                    .map(|d| d.session.doc.settings.track_changes)
            })
            .unwrap_or(false);
        action.set_state(&(if reviewing { "reviewing" } else { "editing" }).to_variant());
    }
}
pub(super) fn window_action(
    host: &Rc<Workspace>,
    name: &str,
    callback: impl Fn(&Rc<Workspace>) + 'static,
) {
    let action = gio::SimpleAction::new(name, None);
    let weak = Rc::downgrade(host);
    action.connect_activate(move |_, _| {
        if let Some(h) = weak
            .upgrade()
            .filter(|h| h.window.visible_dialog().is_none())
        {
            callback(&h);
        }
    });
    host.window.add_action(&action);
}
pub(super) fn host_app(host: &Workspace) -> Option<Application> {
    host.window.application()?.downcast::<Application>().ok()
}
pub(super) fn setup_main_actions(host: &Rc<Workspace>, app: &Application) {
    let mode = gio::SimpleAction::new_stateful(
        "editing-mode",
        Some(glib::VariantTy::STRING),
        &"editing".to_variant(),
    );
    let weak = Rc::downgrade(host);
    mode.connect_activate(move |_, value| {
        let Some(host) = weak.upgrade() else { return };
        if host.window.visible_dialog().is_some() {
            return;
        }
        let Some(ui) = selected_ui(&host) else { return };
        let Some(value) = value
            .and_then(|v| v.str())
            .filter(|s| ["editing", "reviewing"].contains(s))
        else {
            return;
        };
        let result = {
            let mut current = ui.current.borrow_mut();
            let Some(d) = current.as_mut() else { return };
            if d.session.doc.settings.track_changes == (value == "reviewing") {
                return;
            }
            d.session
                .run(
                    "review.trackChanges",
                    &serde_json::json!({"value":value == "reviewing"}),
                )
                .map(|_| ())
        };
        match result {
            Ok(()) => {
                after_content_change(&ui);
                let scroll = (
                    ui.scroll.hadjustment().value(),
                    ui.scroll.vadjustment().value(),
                );
                refresh_pages(&ui);
                let weak = Rc::downgrade(&ui);
                glib::idle_add_local_once(move || {
                    if let Some(ui) = weak.upgrade().filter(|u| !u.closed.get()) {
                        ui.scroll.hadjustment().set_value(scroll.0);
                        ui.scroll.vadjustment().set_value(scroll.1);
                    }
                });
            }
            Err(e) => ui.toasts.add_toast(Toast::new(&e.to_string())),
        }
        refresh_main_actions(&host);
    });
    host.window.add_action(&mode);
    window_action(host, "new-tab", |h| {
        if let Some(app) = host_app(h) {
            blank_tab(&app, h);
        }
    });
    window_action(host, "new-window", |h| {
        if let Some(app) = host_app(h) {
            make_window(&app, false, false, false, false, false, false, false, None);
        }
    });
    window_action(host, "tab-overview", |h| h.overview.set_open(true));
    window_action(host, "open", |h| {
        if let Some(ui) = selected_ui(h) {
            ui.open_button.emit_clicked();
        }
    });
    recent::install(host);
    reopen::install(host);
    document_drop::install(host);
    comparison::install(host);
    drawings::install(host);
    file_actions::install(host);
    page_background::install(host);
    picture_weight::install(host);
    window_action(host, "text-to-table", |h| {
        if let Some(ui) = selected_ui(h) {
            table_data::text_to_table(&ui);
        }
    });
    window_action(host, "clean-text", |h| {
        if let Some(ui) = selected_ui(h) {
            clean_text(&ui);
        }
    });
    window_action(host, "fullscreen", |h| {
        h.window.set_fullscreened(!h.window.is_fullscreen());
    });
    window_action(host, "insert-date", |h| {
        if let Some(ui) = selected_ui(h) {
            insert_text::show_dates(&ui, &h.window);
        }
    });
    window_action(host, "insert-symbol", |h| {
        if let Some(ui) = selected_ui(h) {
            insert_text::show_symbols(&ui, &h.window);
        }
    });
    window_action(host, "save-template", |h| {
        if let Some(ui) = selected_ui(h) {
            template_save::show(&ui, &h.window);
        }
    });
    window_action(host, "go-to-page", |h| {
        if let Some(ui) = selected_ui(h) {
            page_jump::show(&ui, &h.window);
        }
    });
    for (name, forward) in [("find-next", true), ("find-previous", false)] {
        window_action(host, name, move |h| {
            let ui = selected_ui(h);
            if let Some(panel) = ui.and_then(|ui| ui.search.borrow().clone()) {
                panel.step(forward);
            }
        });
    }
    window_action(host, "word-count", |h| {
        if let Some(ui) = selected_ui(h) {
            word_count::show(&ui, &h.window);
        }
    });
    window_action(host, "undo", |h| {
        if let Some(ui) = selected_ui(h) {
            apply_user_edit(&ui, Edit::Undo);
            ui.document_box.grab_focus();
        }
    });
    window_action(host, "redo", |h| {
        if let Some(ui) = selected_ui(h) {
            apply_user_edit(&ui, Edit::Redo);
            ui.document_box.grab_focus();
        }
    });
    window_action(host, "repeat", |h| {
        if let Some(ui) = selected_ui(h) {
            repeat_last(&ui);
        }
    });
    window_action(host, "save", |h| {
        if let Some(ui) = selected_ui(h) {
            save_document(&ui, &h.window, false, Box::new(|| {}));
        }
    });
    window_action(host, "save-as", |h| {
        if let Some(ui) = selected_ui(h) {
            save_document(&ui, &h.window, true, Box::new(|| {}));
        }
    });
    for (kind, _) in break_items() {
        window_action(host, &format!("break-{kind}"), move |host| {
            if let Some(ui) = selected_ui(host) {
                insert_break(&ui, kind);
            }
        });
    }
    window_action(host, "insert-table", |h| {
        if let Some(ui) = selected_ui(h) {
            show_insert_table(&ui, &h.window);
        }
    });
    install_reference_actions(host);
    for page in ["table", "image", "toc"] {
        window_action(host, &format!("elements-{page}"), move |h| {
            if let Some(ui) = selected_ui(h) {
                if let Some(panel) = ui.elements.borrow().as_ref() {
                    panel.show(page);
                }
            }
        });
    }
    window_action(host, "insert-picture", |h| {
        if let Some(ui) = selected_ui(h) {
            choose_picture(&ui, &h.window, false);
        }
    });
    window_action(host, "insert-bookmark", |h| {
        if let Some(ui) = selected_ui(h) {
            show_annotation_dialog(&ui, AnnotationEdit::Bookmark);
        }
    });
    window_action(host, "insert-comment", |h| {
        if let Some(ui) = selected_ui(h) {
            compose_comment(&ui, None);
        }
    });
    window_action(host, "insert-header", |h| {
        if let Some(ui) = selected_ui(h) {
            enter_header(&ui, Region::Header);
        }
    });
    window_action(host, "insert-footer", |h| {
        if let Some(ui) = selected_ui(h) {
            enter_header(&ui, Region::Footer);
        }
    });
    window_action(host, "insert-page-number", |h| {
        if let Some(ui) = selected_ui(h) {
            show_page_number(&ui, &h.window);
        }
    });
    window_action(host, "check-spelling", |h| {
        if let Some(ui) = selected_ui(h) {
            show_spelling(&ui, &h.window);
        }
    });
    window_action(host, "text-language", |h| {
        if let Some(ui) = selected_ui(h) {
            show_text_language(&ui, &h.window);
        }
    });
    window_action(host, "columns", |h| {
        if let Some(ui) = selected_ui(h) {
            show_columns(&ui, &h.window);
        }
    });
    window_action(host, "document-properties", |h| {
        if let Some(ui) = selected_ui(h) {
            show_document_properties(&ui, &h.window);
        }
    });
    window_action(host, "print", |h| {
        if let Some(ui) = selected_ui(h) {
            print_document(&ui, &h.window);
        }
    });
    window_action(host, "export-pdf", |h| {
        if let Some(ui) = selected_ui(h) {
            export_pdf_dialog(&ui, &h.window);
        }
    });
    window_action(host, "preferences", |h| {
        show_preferences(&h.window);
    });
    window_action(host, "shortcuts", |h| show_keyboard_shortcuts(&h.window));
    window_action(host, "help", |h| show_editor_help(&h.window));
    window_action(host, "about", |h| {
        let w = adw::AboutDialog::new();
        w.set_application_name("Leaf");
        w.set_application_icon(APP_ID);
        w.set_version(APP_VERSION);
        w.set_developer_name(wordcraft_gnome::t!("Leaf Project"));
        w.set_license_type(gtk::License::Gpl30);
        let language_licenses = wordcraft_engine::proof::packs::licence_texts()
            .into_iter()
            .map(|(title, text)| format!("{title}\n\n{text}"))
            .collect::<Vec<_>>()
            .join("\n\n");
        w.add_legal_section(
            wordcraft_gnome::t!("Language Data"),
            None,
            gtk::License::Custom,
            Some(&glib::markup_escape_text(&language_licenses)),
        );
        w.set_website("https://github.com/frandavid100/leaf");
        w.set_issue_url("https://github.com/frandavid100/leaf/issues");
        w.set_comments(wordcraft_gnome::t!(
            "Document editor for GNOME powered by WordCraft."
        ));
        w.add_link(
            wordcraft_gnome::t!("Help Translate Leaf"),
            "https://github.com/frandavid100/leaf/blob/main/docs/TRANSLATING.md",
        );
        w.present(Some(&h.window));
    });
    for (name, keys) in [
        ("new-tab", vec!["<Control>n", "<Control>t"]),
        ("new-window", vec!["<Control><Shift>n"]),
        ("tab-overview", vec!["<Control><Shift>o"]),
        ("open", vec!["<Control>o"]),
        ("preferences", vec!["<Control>comma"]),
        ("shortcuts", vec!["<Control>question"]),
        ("help", vec!["F1"]),
        ("insert-footnote", vec!["<Control><Alt>f"]),
        ("print", vec!["<Control>p"]),
        ("check-spelling", vec!["F7"]),
        ("word-count", vec!["<Control><Shift>g"]),
        ("go-to-page", vec!["<Control>g"]),
        ("fullscreen", vec!["F11"]),
        ("repeat", vec!["F4"]),
        ("insert-symbol", vec!["<Control>period"]),
        ("insert-date", vec!["<Alt><Shift>d"]),
        ("find-next", vec!["F3"]),
        ("find-previous", vec!["<Control><Shift>F3"]),
        ("reopen-tab", vec!["<Control><Shift>t"]),
    ] {
        app.set_accels_for_action(&format!("win.{name}"), &keys);
    }
    let weak = Rc::downgrade(host);
    host.tabs.connect_selected_page_notify(move |_| {
        if let Some(h) = weak.upgrade() {
            refresh_main_actions(&h);
            sync_window_title(&h);
        }
    });
}
pub(super) fn menu_item(menu: &gio::Menu, label: &str, action: &str, accel: Option<&str>) {
    let item = gio::MenuItem::new(Some(label), Some(&format!("win.{action}")));
    // Display history shortcuts without stealing Ctrl+Z from native text fields.
    if let Some(accel) = accel {
        item.set_attribute_value("accel", Some(&accel.to_variant()));
    }
    menu.append_item(&item);
}
pub(super) fn install_main_menu(button: &gtk::MenuButton) {
    let root = gio::Menu::new();
    let files = gio::Menu::new();
    menu_item(
        &files,
        wordcraft_gnome::t!("New Window"),
        "new-window",
        Some("<Control><Shift>n"),
    );
    menu_item(
        &files,
        wordcraft_gnome::t!("New Tab"),
        "new-tab",
        Some("<Control>n"),
    );
    menu_item(
        &files,
        wordcraft_gnome::t!("Show All Tabs"),
        "tab-overview",
        Some("<Control><Shift>o"),
    );
    menu_item(
        &files,
        wordcraft_gnome::t!("Open…"),
        "open",
        Some("<Control>o"),
    );
    files.append_submenu(Some(wordcraft_gnome::t!("Open Recent")), &recent::menu());
    root.append_section(None, &files);
    let help = gio::Menu::new();
    menu_item(
        &help,
        wordcraft_gnome::t!("Preferences"),
        "preferences",
        Some("<Control>comma"),
    );
    menu_item(
        &help,
        wordcraft_gnome::t!("Keyboard Shortcuts"),
        "shortcuts",
        Some("<Control>question"),
    );
    menu_item(&help, wordcraft_gnome::t!("Help"), "help", Some("F1"));
    menu_item(&help, wordcraft_gnome::t!("About Leaf"), "about", None);
    root.append_section(None, &help);
    let theme = gio::MenuItem::new(None, None);
    theme.set_attribute_value("custom", Some(&"theme-selector".to_variant()));
    root.insert_item(0, &theme);
    button.set_menu_model(Some(&root));
    if let Some(pop) = button
        .popover()
        .and_then(|p| p.downcast::<gtk::PopoverMenu>().ok())
    {
        pop.add_child(&theme_selector(), "theme-selector");
    }
}
fn break_items() -> [(&'static str, &'static str); 7] {
    [
        ("textWrapping", wordcraft_gnome::t!("Line Break")),
        ("page", wordcraft_gnome::t!("Page Break")),
        ("column", wordcraft_gnome::t!("Column Break")),
        ("nextPage", wordcraft_gnome::t!("Section Break (Next Page)")),
        (
            "continuous",
            wordcraft_gnome::t!("Section Break (Continuous)"),
        ),
        ("evenPage", wordcraft_gnome::t!("Section Break (Even Page)")),
        ("oddPage", wordcraft_gnome::t!("Section Break (Odd Page)")),
    ]
}

pub(super) fn insert_break(ui: &Rc<Ui>, kind: &str) {
    let odt = ui
        .save_path
        .borrow()
        .as_deref()
        .or(ui.source_path.borrow().as_deref())
        .and_then(Path::extension)
        .is_some_and(|ext| ext.eq_ignore_ascii_case("odt"));
    if odt && matches!(kind, "column" | "continuous" | "evenPage" | "oddPage") {
        ui.toasts.add_toast(Toast::new(wordcraft_gnome::t!(
            "Save as DOCX to use this break. The current ODT exporter cannot preserve it."
        )));
        return;
    }
    let result = {
        let mut current = ui.current.borrow_mut();
        let Some(doc) = current.as_mut() else { return };
        let (start, end) = doc.session.sel.ordered();
        if start.story != wordcraft_doc::StoryRef::Body
            || end.story != wordcraft_doc::StoryRef::Body
        {
            return;
        }
        doc.session
            .run("layout.break", &serde_json::json!({ "kind": kind }))
    };
    match result {
        Ok(_) => {
            ui.document_box.grab_focus();
            after_content_change(ui);
            caret_ensure_visible(ui);
        }
        Err(error) => ui.toasts.add_toast(Toast::new(&error.to_string())),
    }
}

/// Clean the selection or the whole text, and say what went away.
fn clean_text(ui: &Rc<Ui>) {
    let result = match ui.current.borrow_mut().as_mut() {
        Some(doc) => wordcraft_gnome::cleaning::clean(&mut doc.session),
        None => return,
    };
    let text = match result {
        Ok(done) if done == Default::default() => {
            wordcraft_gnome::t!("There are no spare spaces or empty paragraphs").to_owned()
        }
        Ok(done) => {
            after_content_change(ui);
            wordcraft_gnome::i18n::interpolate(
                wordcraft_gnome::t!("Removed: {spaces} spaces, {paragraphs} empty paragraphs"),
                &[
                    ("spaces", done.spaces.to_string()),
                    ("paragraphs", done.paragraphs.to_string()),
                ],
            )
        }
        Err(error) => error,
    };
    ui.toasts.add_toast(Toast::new(&text));
    ui.document_box.grab_focus();
}

fn fields_menu() -> gio::Menu {
    let fields = gio::Menu::new();
    for (label, action) in [
        (wordcraft_gnome::t!("Page Number"), "field-page"),
        (wordcraft_gnome::t!("Total Pages"), "field-pages"),
        (wordcraft_gnome::t!("Author"), "field-author"),
        (wordcraft_gnome::t!("Document Title"), "field-title"),
        (wordcraft_gnome::t!("File Name"), "field-filename"),
        (wordcraft_gnome::t!("Date"), "field-date"),
        (wordcraft_gnome::t!("Time"), "field-time"),
    ] {
        menu_item(&fields, label, action, None);
    }
    fields
}

fn breaks_menu() -> gio::Menu {
    let breaks = gio::Menu::new();
    for (kind, label) in break_items() {
        menu_item(&breaks, label, &format!("break-{kind}"), None);
    }
    breaks
}

/// The menu a toolbar button opens for these two groups of elements.
pub(super) fn elements_submenu(id: &str) -> Option<gio::Menu> {
    match id {
        "fields" => Some(fields_menu()),
        "breaks" => Some(breaks_menu()),
        _ => None,
    }
}

/// What is used less often, one level below the Elements menu.
fn more_elements() -> gio::Menu {
    let more = gio::Menu::new();
    let content = gio::Menu::new();
    for (label, action, accel) in [
        (
            wordcraft_gnome::t!("Table of Contents"),
            "elements-toc",
            None,
        ),
        (wordcraft_gnome::t!("Equation…"), "insert-equation", None),
        (
            wordcraft_gnome::t!("Symbols and Emoji…"),
            "insert-symbol",
            Some("<Control>period"),
        ),
        (
            wordcraft_gnome::t!("Date and Time…"),
            "insert-date",
            Some("<Alt><Shift>d"),
        ),
        (
            wordcraft_gnome::t!("Bookmark…"),
            "insert-bookmark",
            Some("<Control><Shift>F5"),
        ),
    ] {
        menu_item(&content, label, action, accel);
    }
    content.append_submenu(
        Some(wordcraft_gnome::t!("Automatic Fields")),
        &fields_menu(),
    );
    more.append_section(None, &content);
    let text = gio::Menu::new();
    let caps = gio::Menu::new();
    for (label, action) in [
        (wordcraft_gnome::t!("Beside the Text"), "drop-cap-dropped"),
        (wordcraft_gnome::t!("In the Margin"), "drop-cap-margin"),
        (wordcraft_gnome::t!("None"), "drop-cap-none"),
    ] {
        menu_item(&caps, label, action, None);
    }
    text.append_submenu(Some(wordcraft_gnome::t!("Drop Cap")), &caps);
    menu_item(
        &text,
        wordcraft_gnome::t!("Text to Table"),
        "text-to-table",
        None,
    );
    menu_item(
        &text,
        wordcraft_gnome::t!("Another Document…"),
        "insert-document",
        None,
    );
    let notes = gio::Menu::new();
    for (label, action) in [
        (
            wordcraft_gnome::t!("Footnotes to Endnotes"),
            "notes-to-endnotes",
        ),
        (
            wordcraft_gnome::t!("Endnotes to Footnotes"),
            "notes-to-footnotes",
        ),
    ] {
        menu_item(&notes, label, action, None);
    }
    text.append_submenu(Some(wordcraft_gnome::t!("Convert Notes")), &notes);
    more.append_section(None, &text);
    more
}

/// The everyday elements are in sight and the rest under "More Elements". A new entry goes
/// there: GTK does not open a popover that is taller than the space it has.
pub(super) fn elements_menu() -> gio::Menu {
    let add = gio::Menu::new();
    let content = gio::Menu::new();
    for (label, action) in [
        (wordcraft_gnome::t!("Table"), "elements-table"),
        (wordcraft_gnome::t!("Image"), "elements-image"),
    ] {
        menu_item(&content, label, action, None);
    }
    drawings::append_menu(&content);
    add.append_section(None, &content);
    let context = gio::Menu::new();
    for (label, action, accel) in [
        (wordcraft_gnome::t!("Link…"), "insert-link", "<Control>k"),
        (
            wordcraft_gnome::t!("Comment…"),
            "insert-comment",
            "<Control><Alt>m",
        ),
        (
            wordcraft_gnome::t!("Footnote"),
            "insert-footnote",
            "<Control><Alt>f",
        ),
    ] {
        menu_item(&context, label, action, Some(accel));
    }
    add.append_section(None, &context);
    let sections = gio::Menu::new();
    let headers = gio::Menu::new();
    for (label, action) in [
        (wordcraft_gnome::t!("Header"), "insert-header"),
        (wordcraft_gnome::t!("Footer"), "insert-footer"),
    ] {
        menu_item(&headers, label, action, None);
    }
    sections.append_submenu(Some(wordcraft_gnome::t!("Header and Footer")), &headers);
    sections.append_submenu(Some(wordcraft_gnome::t!("Breaks")), &breaks_menu());
    sections.append_submenu(Some(wordcraft_gnome::t!("More Elements")), &more_elements());
    add.append_section(None, &sections);
    add
}
pub(super) fn append_insert_menu(root: &gio::Menu) {
    root.append_submenu(Some(wordcraft_gnome::t!("Elements")), &elements_menu());
}

pub(super) fn install_document_menu(button: &gtk::MenuButton, ui: &Rc<Ui>) {
    let root = gio::Menu::new();
    let controls = ui.history_controls.borrow().as_ref().unwrap().clone();
    root.append_section(None, &controls.document_model);
    let save = gio::Menu::new();
    menu_item(
        &save,
        wordcraft_gnome::t!("Save"),
        "save",
        Some("<Control>s"),
    );
    menu_item(
        &save,
        wordcraft_gnome::t!("Save As…"),
        "save-as",
        Some("<Control><Shift>s"),
    );
    menu_item(
        &save,
        wordcraft_gnome::t!("Export to PDF…"),
        "export-pdf",
        None,
    );
    menu_item(
        &save,
        wordcraft_gnome::t!("Print…"),
        "print",
        Some("<Control>p"),
    );
    save.append_submenu(Some(wordcraft_gnome::t!("File")), &file_actions::menu());
    root.append_section(None, &save);
    let properties = gio::Menu::new();
    menu_item(
        &properties,
        wordcraft_gnome::t!("Document Properties"),
        "document-properties",
        None,
    );
    let tools = gio::Menu::new();
    let look = gio::Menu::new();
    for (label, action, accel) in [
        (
            wordcraft_gnome::t!("Word Count"),
            "word-count",
            Some("<Control><Shift>g"),
        ),
        (
            wordcraft_gnome::t!("Go to Page…"),
            "go-to-page",
            Some("<Control>g"),
        ),
        (
            wordcraft_gnome::t!("Page Background…"),
            "page-background",
            None,
        ),
    ] {
        menu_item(&look, label, action, accel);
    }
    tools.append_section(None, &look);
    let changes = gio::Menu::new();
    for (label, action) in [
        (
            wordcraft_gnome::t!("Compare with an Earlier Version…"),
            "compare",
        ),
        (wordcraft_gnome::t!("Clean Up Text"), "clean-text"),
        (
            wordcraft_gnome::t!("Reduce Picture Size"),
            "reduce-pictures",
        ),
    ] {
        menu_item(&changes, label, action, None);
    }
    tools.append_section(None, &changes);
    properties.append_submenu(Some(wordcraft_gnome::t!("Tools")), &tools);
    root.append_section(None, &properties);
    let zoom = gio::MenuItem::new(None, None);
    zoom.set_attribute_value("custom", Some(&"zoom-controls".to_variant()));
    let zoom_section = gio::Menu::new();
    zoom_section.append_item(&zoom);
    root.prepend_section(None, &zoom_section);
    let modes = gio::Menu::new();
    for (label, mode) in [
        (wordcraft_gnome::t!("Edit"), "editing"),
        (wordcraft_gnome::t!("Suggest"), "reviewing"),
    ] {
        let item = gio::MenuItem::new(Some(label), None);
        item.set_action_and_target_value(Some("win.editing-mode"), Some(&mode.to_variant()));
        modes.append_item(&item);
    }
    root.append_section(None, &modes);
    button.set_menu_model(Some(&root));
    if let Some(pop) = button
        .popover()
        .and_then(|p| p.downcast::<gtk::PopoverMenu>().ok())
    {
        pop.insert_action_group("history", Some(&controls.actions));
        ui.document_menu
            .replace(Some(pop.clone().upcast::<gtk::Popover>().downgrade()));
        let weak = Rc::downgrade(ui);
        pop.connect_show(move |_| {
            if let Some(ui) = weak.upgrade() {
                ui.document_menu_open.set(true);
                refresh_history_controls(&ui);
            }
        });
        let weak = Rc::downgrade(ui);
        pop.connect_closed(move |_| {
            if let Some(ui) = weak.upgrade() {
                ui.document_menu_open.set(false);
            }
        });
    }
}
pub(super) fn show_editor_help(parent: &ApplicationWindow) {
    let w = adw::Dialog::builder()
        .title(wordcraft_gnome::t!("Leaf Help"))
        .content_width(520)
        .content_height(520)
        .build();
    let toolbar = ToolbarView::new();
    toolbar.add_top_bar(&HeaderBar::new());
    let text = wordcraft_gnome::t!(
        "DOCUMENTS\nOpen DOCX/ODT documents from the main menu. Ctrl+S saves; Ctrl+Shift+S saves a copy. Use DOCX for notes, equations, automatic references, comments and advanced tracked changes.\n\nNAVIGATION AND REVIEW\nF9 shows or hides Pages, Navigation and Review. Ctrl+F searches; Ctrl+H replaces. Review filters corrections, tracked changes and comments. Apply or ignore a correction occurrence, accept/reject changes, and reply to or resolve comments. F7 opens corrections. Edit/Suggest controls whether new edits are tracked.\n\nFORMATTING AND ELEMENTS\nStyle, Paragraph, Text and Elements are in the adaptive header or bottom toolbar. Format rows show current values; mixed checkboxes enable the option across the selection. Arrows open internal options with Back. Reapply remembers that feature’s applied settings. Pins keep panels floating. Elements shares table, image and contents tools with right-click, while keeping Insert available. Ctrl+Z undoes; Ctrl+Shift+Z redoes. Ruler drags snap to 0.5 cm; Escape cancels.\n\nAUTOSAVE\nPreferences can disable autosave, use recovery copies or save directly to the document. Pending recovery documents appear above the blank page in each new tab or window."
    );
    let l = gtk::Label::new(Some(text));
    l.set_wrap(true);
    l.set_selectable(true);
    l.set_xalign(0.0);
    l.set_margin_start(24);
    l.set_margin_end(24);
    l.set_margin_top(18);
    l.set_margin_bottom(24);
    let scroll = gtk::ScrolledWindow::new();
    scroll.set_child(Some(&l));
    toolbar.set_content(Some(&scroll));
    w.set_child(Some(&toolbar));
    w.present(Some(parent));
}
pub(super) fn show_keyboard_shortcuts(parent: &ApplicationWindow) {
    let groups = [
        (
            wordcraft_gnome::t!("Documents"),
            vec![
                (wordcraft_gnome::t!("New Tab"), "<Control>n"),
                (wordcraft_gnome::t!("New Window"), "<Control><Shift>n"),
                (wordcraft_gnome::t!("Show All Tabs"), "<Control><Shift>o"),
                (wordcraft_gnome::t!("Open"), "<Control>o"),
                (wordcraft_gnome::t!("Save"), "<Control>s"),
                (wordcraft_gnome::t!("Save As"), "<Control><Shift>s"),
                (wordcraft_gnome::t!("Close Tab"), "<Control>w"),
                (
                    wordcraft_gnome::t!("Reopen Closed Tab"),
                    "<Control><Shift>t",
                ),
                (wordcraft_gnome::t!("Print"), "<Control>p"),
                (wordcraft_gnome::t!("Full Screen"), "F11"),
            ],
        ),
        (
            wordcraft_gnome::t!("Editing and Search"),
            vec![
                (wordcraft_gnome::t!("Undo"), "<Control>z"),
                (wordcraft_gnome::t!("Redo"), "<Control><Shift>z"),
                (wordcraft_gnome::t!("Repeat"), "F4"),
                (
                    wordcraft_gnome::t!("Paste without Formatting"),
                    "<Control><Shift>v",
                ),
                (wordcraft_gnome::t!("Copy Formatting"), "<Control><Shift>c"),
                (
                    wordcraft_gnome::t!("Delete Previous Word"),
                    "<Control>BackSpace",
                ),
                (wordcraft_gnome::t!("Delete Next Word"), "<Control>Delete"),
                (wordcraft_gnome::t!("Previous Paragraph"), "<Control>Up"),
                (wordcraft_gnome::t!("Next Paragraph"), "<Control>Down"),
                (wordcraft_gnome::t!("Move Paragraph Up"), "<Alt><Shift>Up"),
                (
                    wordcraft_gnome::t!("Move Paragraph Down"),
                    "<Alt><Shift>Down",
                ),
                (wordcraft_gnome::t!("Search"), "<Control>f"),
                (wordcraft_gnome::t!("Next Match"), "F3"),
                (wordcraft_gnome::t!("Previous Match"), "<Control><Shift>F3"),
                (wordcraft_gnome::t!("Go to Page"), "<Control>g"),
                (wordcraft_gnome::t!("Replace"), "<Control>h"),
                (wordcraft_gnome::t!("Spelling and Grammar"), "F7"),
                (wordcraft_gnome::t!("Word Count"), "<Control><Shift>g"),
            ],
        ),
        (
            wordcraft_gnome::t!("Formatting"),
            vec![
                (wordcraft_gnome::t!("Bold"), "<Control>b"),
                (wordcraft_gnome::t!("Italic"), "<Control>i"),
                (wordcraft_gnome::t!("Underline"), "<Control>u"),
                (wordcraft_gnome::t!("Heading 1"), "<Control><Alt>1"),
                (wordcraft_gnome::t!("Heading 2"), "<Control><Alt>2"),
                (wordcraft_gnome::t!("Heading 3"), "<Control><Alt>3"),
                (wordcraft_gnome::t!("Heading 4"), "<Control><Alt>4"),
                (wordcraft_gnome::t!("Heading 5"), "<Control><Alt>5"),
                (wordcraft_gnome::t!("Heading 6"), "<Control><Alt>6"),
                (wordcraft_gnome::t!("Align Left"), "<Control>l"),
                (wordcraft_gnome::t!("Center"), "<Control>e"),
                (wordcraft_gnome::t!("Align Right"), "<Control>r"),
                (wordcraft_gnome::t!("Justify"), "<Control>j"),
                (wordcraft_gnome::t!("Increase Indent"), "<Control>m"),
                (wordcraft_gnome::t!("Decrease Indent"), "<Control><Shift>m"),
                (wordcraft_gnome::t!("Bulleted List"), "<Control><Shift>l"),
                (wordcraft_gnome::t!("Numbered List"), "<Control><Shift>k"),
                (wordcraft_gnome::t!("Strikethrough"), "<Control><Shift>x"),
                (wordcraft_gnome::t!("Subscript"), "<Control><Shift>b"),
                (wordcraft_gnome::t!("Superscript"), "<Control><Shift>p"),
                (wordcraft_gnome::t!("Change Case"), "<Shift>F3"),
                (wordcraft_gnome::t!("Single Line Spacing"), "<Control>1"),
                (wordcraft_gnome::t!("1.5 Line Spacing"), "<Control>5"),
                (wordcraft_gnome::t!("Double Line Spacing"), "<Control>2"),
            ],
        ),
        (
            wordcraft_gnome::t!("Insert"),
            vec![
                (wordcraft_gnome::t!("Page Break"), "<Control>Return"),
                (wordcraft_gnome::t!("Symbols and Emoji"), "<Control>period"),
                (wordcraft_gnome::t!("Date and Time"), "<Alt><Shift>d"),
                (wordcraft_gnome::t!("Em Dash"), "<Control><Alt>minus"),
                (wordcraft_gnome::t!("En Dash"), "<Control><Alt><Shift>minus"),
                (
                    wordcraft_gnome::t!("Nonbreaking Space"),
                    "<Control><Shift>space",
                ),
                (wordcraft_gnome::t!("Link"), "<Control>k"),
                (wordcraft_gnome::t!("Footnote"), "<Control><Alt>f"),
                (wordcraft_gnome::t!("Comment"), "<Control><Alt>m"),
                (wordcraft_gnome::t!("Bookmark"), "<Control><Shift>F5"),
                (wordcraft_gnome::t!("Equation"), "<Alt>equal"),
            ],
        ),
        (
            wordcraft_gnome::t!("Interface"),
            vec![
                (wordcraft_gnome::t!("Show or Hide Sidebar"), "F9"),
                (wordcraft_gnome::t!("Zoom In"), "<Control>plus"),
                (wordcraft_gnome::t!("Zoom Out"), "<Control>minus"),
                (wordcraft_gnome::t!("Fit Width"), "<Control>0"),
                (wordcraft_gnome::t!("Preferences"), "<Control>comma"),
                (wordcraft_gnome::t!("Switch Pane"), "F6"),
                (wordcraft_gnome::t!("Focus ruler"), "<Control><Alt>r"),
                (wordcraft_gnome::t!("Main Menu"), "F10"),
                (wordcraft_gnome::t!("Help"), "F1"),
            ],
        ),
    ];
    let dialog = adw::PreferencesDialog::new();
    dialog.set_title(wordcraft_gnome::t!("Keyboard Shortcuts"));
    dialog.set_content_width(640);
    dialog.set_content_height(600);
    let page = adw::PreferencesPage::new();
    for (title, shortcuts) in groups {
        let group = adw::PreferencesGroup::new();
        group.set_title(title);
        for (title, key) in shortcuts {
            let row = adw::ActionRow::new();
            row.set_title(title);
            row.add_suffix(&gtk::ShortcutLabel::new(key));
            group.add(&row);
        }
        page.add(&group);
    }
    dialog.add(&page);
    dialog.present(Some(parent));
}
