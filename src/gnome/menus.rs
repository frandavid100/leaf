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
        if let Some(ui) = &ui {
            ui.suggesting.set_visible(reviewing);
        }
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
            Err(e) => ui.toasts.add_toast(toast(&e.to_string())),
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
    super::citations::install_citation_actions(host);
    for page in ["table", "image", "toc"].iter().chain(&ELEMENT_PAGES) {
        window_action(host, &format!("elements-{page}"), move |h| {
            if let Some(ui) = selected_ui(h) {
                if let Some(panel) = ui.elements.borrow().as_ref() {
                    panel.show(page);
                }
            }
        });
    }
    window_action(host, "quit", |_| windows::quit());
    window_action(host, "deselect", |h| {
        if let Some(ui) = selected_ui(h) {
            selected_command(&ui, "deselect", false);
        }
    });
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
    window_action(host, "export", |h| {
        if let Some(ui) = selected_ui(h) {
            show_export(&ui, &h.window);
        }
    });
    window_action(host, "preferences", |h| {
        show_preferences(&h.window);
    });
    window_action(host, "shortcuts", |h| show_keyboard_shortcuts(&h.window));
    window_action(host, "help", |h| show_editor_help(&h.window));
    window_action(host, "about", |h| {
        about::show(&h.window);
    });
    for (name, keys) in [
        ("new-tab", vec!["<Control>n", "<Control>t"]),
        ("new-window", vec!["<Control><Shift>n"]),
        ("quit", vec!["<Control>q"]),
        ("deselect", vec!["<Control><Shift>a"]),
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
        let keys: Vec<_> = keys.into_iter().map(keys::accel).collect();
        let keys: Vec<_> = keys.iter().map(AsRef::as_ref).collect();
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
/// Editing and suggesting look alike on the page, so the header says when changes are tracked.
pub(super) fn suggesting_button() -> gtk::MenuButton {
    let button = gtk::MenuButton::new();
    button.set_widget_name("suggesting");
    button.set_menu_model(Some(&mode_menu()));
    button.set_tooltip_text(Some(wordcraft_gnome::t!(
        "Your changes are kept as suggestions"
    )));
    button.set_visible(false);
    fit_suggesting_button(&button, 900);
    button
}
pub(super) fn fit_suggesting_button(button: &gtk::MenuButton, width: i32) {
    if width >= 640 {
        button.set_label(wordcraft_gnome::t!("Suggesting"));
    } else {
        button.set_icon_name("document-edit-symbolic");
    }
    accessible_name(button, wordcraft_gnome::t!("Suggesting"));
}
fn mode_menu() -> gio::Menu {
    let modes = gio::Menu::new();
    for (label, mode) in [
        (wordcraft_gnome::t!("Edit"), "editing"),
        (wordcraft_gnome::t!("Suggest"), "reviewing"),
    ] {
        let item = gio::MenuItem::new(Some(label), None);
        item.set_action_and_target_value(Some("win.editing-mode"), Some(&mode.to_variant()));
        modes.append_item(&item);
    }
    modes
}
pub(super) fn menu_item(menu: &gio::Menu, label: &str, action: &str, accel: Option<&str>) {
    let item = gio::MenuItem::new(Some(label), Some(&format!("win.{action}")));
    // Display history shortcuts without stealing Ctrl+Z from native text fields.
    if let Some(accel) = accel {
        item.set_attribute_value("accel", Some(&keys::accel(accel).to_variant()));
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
        Err(error) => ui.toasts.add_toast(toast(&error.to_string())),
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
            let text = wordcraft_gnome::i18n::interpolate(
                wordcraft_gnome::t!("Removed: {spaces} spaces, {paragraphs} empty paragraphs"),
                &[
                    ("spaces", done.spaces.to_string()),
                    ("paragraphs", done.paragraphs.to_string()),
                ],
            );
            offer_undo(ui, &text);
            ui.document_box.grab_focus();
            return;
        }
        Err(error) => error,
    };
    ui.toasts.add_toast(toast(&text));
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
        _ => None,
    }
}

/// The pages of the Elements panel that are only a list of actions.
pub(super) const ELEMENT_PAGES: [&str; 8] = [
    "shape",
    "more-shapes",
    "note",
    "headers",
    "breaks",
    "cite",
    "bookmark",
    "data",
];

/// What one element offers: how to insert it and, below, how to change the one at the cursor.
/// What cannot be used now is there too, but greyed out.
pub(super) fn element_page(ui: &Rc<Ui>, page: &str) -> gio::Menu {
    let menu = gio::Menu::new();
    let section = |title: Option<&str>, items: &[(&str, &str, bool)]| {
        let list = gio::Menu::new();
        for (label, action, enabled) in items {
            let item = gio::MenuItem::new(Some(label), Some(&format!("win.{action}")));
            if !enabled {
                item.set_attribute_value("unavailable", Some(&true.to_variant()));
            }
            list.append_item(&item);
        }
        menu.append_section(title, &list);
    };
    let current = ui.current.borrow();
    let Some(session) = current.as_ref().map(|doc| &doc.session) else {
        return menu;
    };
    match page {
        "shape" => {
            menu.append_section(None, &drawings::shapes_menu());
            let selected = wordcraft_gnome::drawings::shape(session).is_some();
            section(
                None,
                &drawings::EDIT.map(|(label, action)| (label(), action, selected)),
            );
        }
        "more-shapes" => menu.append_section(None, &drawings::more_shapes_menu()),
        "note" => {
            use wordcraft_doc::PartKind;
            let has = |kind| session.doc.parts.values().any(|part| part.kind == kind);
            let (footnotes, endnotes) = (has(PartKind::Footnote), has(PartKind::Endnote));
            let inside = matches!(session.sel.focus.story, wordcraft_doc::StoryRef::Part(_));
            section(
                None,
                &[(
                    wordcraft_gnome::t!("Insert Footnote"),
                    "insert-footnote",
                    !inside,
                )],
            );
            section(
                None,
                &[
                    (
                        wordcraft_gnome::t!("Edit Footnote"),
                        "edit-footnote",
                        wordcraft_gnome::references::at_footnote(session),
                    ),
                    (
                        wordcraft_gnome::t!("Go to Its Place in the Text"),
                        "footnote-reference",
                        wordcraft_gnome::references::in_footnote(session),
                    ),
                    (
                        wordcraft_gnome::t!("Footnote Options…"),
                        "footnote-options",
                        footnotes || endnotes,
                    ),
                    (
                        wordcraft_gnome::t!("Convert Footnotes to Endnotes"),
                        "notes-to-endnotes",
                        footnotes,
                    ),
                    (
                        wordcraft_gnome::t!("Convert Endnotes to Footnotes"),
                        "notes-to-footnotes",
                        endnotes,
                    ),
                ],
            );
        }
        "headers" => {
            section(
                None,
                &[
                    (wordcraft_gnome::t!("Header"), "insert-header", true),
                    (wordcraft_gnome::t!("Footer"), "insert-footer", true),
                    (
                        wordcraft_gnome::t!("Number the Pages…"),
                        "insert-page-number",
                        true,
                    ),
                ],
            );
            section(
                Some(wordcraft_gnome::t!("At the Cursor")),
                &[
                    (wordcraft_gnome::t!("Page Number"), "field-page", true),
                    (wordcraft_gnome::t!("Total Pages"), "field-pages", true),
                ],
            );
        }
        "breaks" => return breaks_menu(),
        "cite" => {
            let cited = wordcraft_gnome::citations::at_caret(session).is_some();
            let sources = !session.doc.sources.is_empty();
            let bibliography = if wordcraft_gnome::citations::has_bibliography(session) {
                (
                    wordcraft_gnome::t!("Update Bibliography"),
                    "update-bibliography",
                    sources,
                )
            } else {
                (
                    wordcraft_gnome::t!("Insert Bibliography"),
                    "insert-bibliography",
                    sources,
                )
            };
            section(
                None,
                &[
                    (
                        wordcraft_gnome::t!("Insert Citation…"),
                        "insert-citation",
                        true,
                    ),
                    bibliography,
                ],
            );
            section(
                None,
                &[
                    (
                        wordcraft_gnome::t!("Edit Citation…"),
                        "edit-citation",
                        cited,
                    ),
                    (wordcraft_gnome::t!("Sources…"), "manage-sources", true),
                ],
            );
        }
        "bookmark" => section(
            None,
            &[(
                wordcraft_gnome::t!("Add Bookmark…"),
                "insert-bookmark",
                true,
            )],
        ),
        _ => {
            section(
                None,
                &[(wordcraft_gnome::t!("Date and Time…"), "insert-date", true)],
            );
            section(
                Some(wordcraft_gnome::t!("Automatic Fields")),
                &[
                    (wordcraft_gnome::t!("Author"), "field-author", true),
                    (wordcraft_gnome::t!("Document Title"), "field-title", true),
                    (wordcraft_gnome::t!("File Name"), "field-filename", true),
                    (wordcraft_gnome::t!("Date"), "field-date", true),
                    (wordcraft_gnome::t!("Time"), "field-time", true),
                ],
            );
        }
    }
    menu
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
    menu_item(&save, wordcraft_gnome::t!("Export…"), "export", None);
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
            wordcraft_gnome::t!("Compare with an Earlier Version…"),
            "compare",
            None,
        ),
        (wordcraft_gnome::t!("Clean Up Text"), "clean-text", None),
        (
            wordcraft_gnome::t!("Reduce Image Size"),
            "reduce-pictures",
            None,
        ),
    ] {
        menu_item(&tools, label, action, accel);
    }
    properties.append_submenu(Some(wordcraft_gnome::t!("Tools")), &tools);
    root.append_section(None, &properties);
    let zoom = gio::MenuItem::new(None, None);
    zoom.set_attribute_value("custom", Some(&"zoom-controls".to_variant()));
    let zoom_section = gio::Menu::new();
    zoom_section.append_item(&zoom);
    root.prepend_section(None, &zoom_section);
    root.append_section(None, &mode_menu());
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
        "DOCUMENTS\nThe main menu opens documents and lists the recent ones. Ctrl+S saves; Ctrl+Shift+S saves a copy. Use DOCX for notes, equations, automatic references, comments and advanced tracked changes.\n\nNAVIGATION AND REVIEW\nF9 shows or hides the sidebar with Pages, Structure and Review. Ctrl+F searches; Ctrl+H replaces. Review filters corrections, tracked changes and comments. Apply or ignore a correction occurrence, accept/reject changes, and reply to or resolve comments. F7 opens corrections. The document menu chooses between editing and suggesting; while suggesting, the header says so.\n\nFORMATTING AND ELEMENTS\nThe bottom toolbar has the everyday tools and brings its own when an image or a table is selected. Each element has one menu, to insert it and to change it; what cannot be used now is greyed out. The last button has the elements that are not in the toolbar and the rest of the text and paragraph options. The alignment buttons also move the selected image. Format rows show current values; mixed checkboxes enable the option across the selection. Arrows open internal options with Back. Reapply remembers that feature’s applied settings. The pin keeps a panel open; in a narrow window panels open at the bottom. Ctrl+Z undoes; Ctrl+Shift+Z redoes. Escape cancels a drag on the ruler.\n\nAUTOSAVE\nPreferences decides whether changes are saved to the document as you work. Leaf always keeps a recovery copy of what is not saved. Pending recovery documents appear above the blank page in each new tab or window."
    );
    let l = gtk::Label::new(Some(&keys::text(text)));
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
                (wordcraft_gnome::t!("Quit"), "<Control>q"),
                (wordcraft_gnome::t!("Full Screen"), "F11"),
            ],
        ),
        (
            wordcraft_gnome::t!("Editing and Search"),
            vec![
                (wordcraft_gnome::t!("Undo"), "<Control>z"),
                (wordcraft_gnome::t!("Redo"), "<Control><Shift>z"),
                (wordcraft_gnome::t!("Repeat"), "F4"),
                (wordcraft_gnome::t!("Select All"), "<Control>a"),
                (wordcraft_gnome::t!("Deselect"), "<Control><Shift>a"),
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
                (wordcraft_gnome::t!("Focus Ruler"), "<Control><Alt>r"),
                (wordcraft_gnome::t!("Main Menu"), "F10"),
                (
                    wordcraft_gnome::t!("Keyboard Shortcuts"),
                    "<Control>question",
                ),
                (wordcraft_gnome::t!("Help"), "F1"),
            ],
        ),
    ];
    about::present_shortcuts(parent, &groups);
}
