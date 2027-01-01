use super::*;

// Native table controls. Document changes remain upstream commands.
pub(super) fn use_table_target(s: &mut Session) -> Result<(), String> {
    if wordcraft_gnome::tables::in_table(s) {
        return Ok(());
    }
    let target = wordcraft_gnome::captions::table_target(s)
        .ok_or(wordcraft_gnome::t!("Place the cursor in a table."))?;
    let wordcraft_gnome::captions::Target::Table { path, .. } = target else {
        return Err(wordcraft_gnome::t!("Place the cursor in a table.").into());
    };
    let element = wordcraft_gnome::navigation::elements(&s.doc)
        .into_iter()
        .find(|e| e.table.as_ref() == Some(&path))
        .ok_or(wordcraft_gnome::t!("Place the cursor in a table."))?;
    wordcraft_gnome::navigation::activate_element(s, &element)
}
pub(super) fn table_command(ui: &Rc<Ui>, command: &str, args: serde_json::Value) {
    tools_change(ui, |s| {
        // Creation remains available without an existing table. Only commands
        // that operate on an existing table resolve a caption's owner first.
        if command.starts_with("table.") {
            use_table_target(s)?;
        }
        if command == "leaf.clearCells" {
            use_table_target(s)?;
            return wordcraft_gnome::tables::clear_contents(s);
        }
        if command.starts_with("leaf.") {
            use_table_target(s)?;
            if let Some(result) = table_data::run(s, command) {
                return result;
            }
        }
        s.run(command, &args).map_err(|e| e.to_string())?;
        Ok(())
    });
    after_table_command(ui);
}

fn after_table_command(ui: &Rc<Ui>) {
    if !ui.format_group.pinned.get() {
        caret_ensure_visible(ui);
        ui.document_box.grab_focus();
    }
    if let Some(menu) = find_widget(&ui.format_toolbar, "table-menu")
        .and_then(|w| w.downcast::<gtk::MenuButton>().ok())
    {
        if let Some(pop) = menu.popover() {
            refresh_table_controls(ui, &pop);
        }
    }
}

pub(super) fn join_next_table(ui: &Rc<Ui>) {
    tools_change(ui, wordcraft_gnome::tables::join_next);
    after_table_command(ui);
}

pub(super) fn table_navigate(ui: &Rc<Ui>, backwards: bool, literal: bool) {
    let result = {
        let mut state = ui.current.borrow_mut();
        state
            .as_mut()
            .map(|d| wordcraft_gnome::tables::navigate(&mut d.session, backwards, literal))
    };
    match result {
        Some(Ok(true)) => after_content_change(ui),
        Some(Err(e)) => ui.toasts.add_toast(toast(&e)),
        _ => refresh_selection(ui),
    }
    caret_ensure_visible(ui);
}

pub(super) fn show_insert_table(ui: &Rc<Ui>, parent: &ApplicationWindow) {
    let dialogs::ActionDialog {
        dialog: w,
        page: p,
        apply: b,
    } = dialogs::action(
        wordcraft_gnome::t!("Insert Table"),
        "insert-table",
        wordcraft_gnome::t!("Insert"),
    );
    let g = panel_group(&p, wordcraft_gnome::t!("Table Size"));
    let grid = gtk::Grid::new();
    grid.set_widget_name("insert-table-grid");
    grid.set_row_spacing(3);
    grid.set_column_spacing(3);
    grid.set_halign(gtk::Align::Center);
    let label = gtk::Label::new(Some(wordcraft_gnome::t!("Choose Columns × Rows")));
    g.add(&label);
    for row in 1..=5 {
        for col in 1..=6 {
            let b = gtk::Button::with_label("□");
            let size = wordcraft_gnome::i18n::interpolate(
                wordcraft_gnome::t!("{col} columns × {row} rows"),
                &[("col", col.to_string()), ("row", row.to_string())],
            );
            b.set_tooltip_text(Some(&size));
            accessible_name(
                &b,
                &wordcraft_gnome::i18n::interpolate(
                    wordcraft_gnome::t!("Insert a table with {col} columns and {row} rows"),
                    &[("col", format!("{}", col)), ("row", format!("{}", row))],
                ),
            );
            b.set_size_request(30, 28);
            grid.attach(&b, col - 1, row - 1, 1, 1);
            let motion = gtk::EventControllerMotion::new();
            let l = label.clone();
            motion.connect_enter(move |_, _, _| l.set_text(&size));
            b.add_controller(motion);
            let ui = ui.clone();
            let win = w.clone();
            let valid = panel_target(&ui, &win);
            b.connect_clicked(glib::clone!(
                #[weak]
                ui,
                #[weak]
                win,
                move |_| {
                    if !valid() {
                        return;
                    }
                    if let Err(e) = format_execute(
                        &ui,
                        "insert.table",
                        serde_json::json!({"rows":row,"cols":col}),
                    ) {
                        ui.toasts.add_toast(toast(&e));
                        win.close();
                    } else {
                        win.close();
                        ui.document_box.grab_focus();
                        caret_ensure_visible(&ui);
                    }
                }
            ));
        }
    }
    g.add(&grid);
    let g = panel_group(&p, wordcraft_gnome::t!("Custom Size"));
    let rows = panel_number(&g, wordcraft_gnome::t!("Rows"), 3.0, 1.0, 1000.0);
    rows.set_digits(0);
    rows.set_increments(1.0, 5.0);
    let cols = panel_number(&g, wordcraft_gnome::t!("Columns"), 3.0, 1.0, 63.0);
    cols.set_digits(0);
    cols.set_increments(1.0, 5.0);
    let ui = ui.clone();
    let win = w.clone();
    let valid = panel_target(&ui, &win);
    b.connect_clicked(glib::clone!(
        #[weak]
        ui,
        #[weak]
        win,
        move |_| {
            if !valid() {
                return;
            }
            rows.update();
            cols.update();
            if let Err(e) = format_execute(
                &ui,
                "insert.table",
                serde_json::json!({"rows":rows.value_as_int(),"cols":cols.value_as_int()}),
            ) {
                ui.toasts.add_toast(toast(&e));
                win.close();
            } else {
                win.close();
                ui.document_box.grab_focus();
                caret_ensure_visible(&ui);
            }
        }
    ));
    w.present(Some(parent));
}

pub(super) fn table_property_toggle(
    g: &adw::PreferencesGroup,
    label: &str,
    on: bool,
    key: &'static str,
    ui: &Rc<Ui>,
    w: &adw::PreferencesDialog,
) {
    let row = adw::ActionRow::new();
    row.set_title(label);
    let check = gtk::CheckButton::new();
    check.set_widget_name(&format!("tool-control-table.properties-{key}"));
    check.set_active(on);
    check.set_valign(gtk::Align::Center);
    accessible_name(&check, label);
    row.add_suffix(&check);
    row.set_activatable_widget(Some(&check));
    g.add(&row);
    let valid = panel_target(ui, w);
    let weak = Rc::downgrade(ui);
    let window = w.downgrade();
    check.connect_toggled(move |check| {
        let (Some(ui), Some(w)) = (weak.upgrade(), window.upgrade()) else {
            return;
        };
        if !valid() || ui.format_syncing.get() {
            return;
        }
        check.set_inconsistent(false);
        if let Err(e) = format_execute(
            &ui,
            "table.properties",
            serde_json::json!({key:check.is_active()}),
        ) {
            w.add_toast(toast(&e));
        }
    });
}

pub(super) fn table_measurement(
    g: &adw::PreferencesGroup,
    label: &str,
    value: f64,
    min: f64,
    max: f64,
    ui: &Rc<Ui>,
    w: &adw::PreferencesDialog,
    command: &'static str,
    key: &'static str,
    extra: Rc<RefCell<serde_json::Value>>,
) {
    let row = adw::ActionRow::new();
    row.set_title(label);
    let n = gtk::SpinButton::with_range(min / units::points(), max / units::points(), 0.1);
    n.set_widget_name(&format!("tool-control-{command}-{key}"));
    n.set_digits(3);
    n.set_width_chars(6);
    n.set_value(value / units::points());
    n.set_valign(gtk::Align::Center);
    accessible_name(&n, label);
    row.set_activatable_widget(Some(&n));
    row.add_suffix(&n);
    g.add(&row);
    let weak = Rc::downgrade(ui);
    let weak_window = w.downgrade();
    let valid = panel_target(ui, w);
    bind_numeric(ui, &n, move |value| {
        if !valid() {
            return Err(
                wordcraft_gnome::t!("The document has changed; open this dialog again.").into(),
            );
        }
        let ui = weak.upgrade().ok_or("Document closed")?;
        let mut args = extra.borrow().clone();
        args[key] = serde_json::json!(value * units::points());
        let result = immediate_format(&ui, command, args);
        if let Err(e) = &result {
            if let Some(w) = weak_window.upgrade() {
                w.add_toast(toast(e));
            }
        }
        result
    });
}

pub(super) fn show_table_properties(
    ui: &Rc<Ui>,
    parent: &ApplicationWindow,
) -> adw::PreferencesDialog {
    let state = {
        let mut state = ui.current.borrow_mut();
        let Some(doc) = state.as_mut() else {
            return preferences_dialog(wordcraft_gnome::t!("Table Properties"));
        };
        if let Err(e) = use_table_target(&mut doc.session) {
            ui.toasts.add_toast(toast(&e));
            return preferences_dialog(wordcraft_gnome::t!("Table Properties"));
        }
        match doc.session.run("table.properties", &serde_json::json!({})) {
            Ok(v) => v,
            Err(e) => {
                ui.toasts.add_toast(toast(&e.to_string()));
                return preferences_dialog(wordcraft_gnome::t!("Table Properties"));
            }
        }
    };
    let state = table_properties::state(ui).unwrap_or(state);
    let w = preferences_dialog(wordcraft_gnome::t!("Table Properties"));
    w.set_search_enabled(false);
    let p = panel_page(&w, wordcraft_gnome::t!("Size"));
    let g = panel_group(&p, wordcraft_gnome::t!("Table"));
    panel_choice(
        &g,
        wordcraft_gnome::t!("Table Alignment"),
        &[
            (wordcraft_gnome::t!("Left"), "left"),
            (wordcraft_gnome::t!("Centered"), "center"),
            (wordcraft_gnome::t!("Right"), "right"),
        ],
        ui,
        &w,
        "table.properties",
        "align",
    );
    table_measurement(
        &g,
        &units::label(wordcraft_gnome::t!("Table Width")),
        state["width"].as_f64().unwrap_or(72.),
        6.,
        1584.,
        ui,
        &w,
        "table.properties",
        "width",
        Rc::new(RefCell::new(serde_json::json!({}))),
    );
    table_measurement(
        &g,
        &units::label(wordcraft_gnome::t!("Table Indent")),
        state["indent"].as_f64().unwrap_or(0.),
        -1584.,
        1584.,
        ui,
        &w,
        "table.properties",
        "indent",
        Rc::new(RefCell::new(serde_json::json!({}))),
    );
    panel_choice(
        &g,
        wordcraft_gnome::t!("Fit Width"),
        &[
            (wordcraft_gnome::t!("Fit Contents"), "contents"),
            (wordcraft_gnome::t!("Page Width"), "window"),
            (wordcraft_gnome::t!("Fixed Width"), "fixed"),
        ],
        ui,
        &w,
        "table.autofit",
        "mode",
    );
    panel_action(
        &g,
        wordcraft_gnome::t!("Distribute Columns Evenly"),
        ui,
        &w,
        "table.distributeColumns",
        serde_json::json!({}),
    );
    panel_action(
        &g,
        wordcraft_gnome::t!("Distribute Rows Evenly"),
        ui,
        &w,
        "table.distributeRows",
        serde_json::json!({}),
    );
    let g = panel_group(
        &p,
        &units::label(wordcraft_gnome::t!("Selected Columns and Rows")),
    );
    table_measurement(
        &g,
        wordcraft_gnome::t!("Column Width"),
        state["columnWidth"].as_f64().unwrap_or(72.0),
        6.0,
        1584.,
        ui,
        &w,
        "table.columnWidth",
        "width",
        Rc::new(RefCell::new(serde_json::json!({}))),
    );
    let rule = adw::ComboRow::new();
    rule.set_title(wordcraft_gnome::t!("Row Height Rule"));
    rule.set_widget_name("tool-control-table.properties-rowHeightRule");
    rule.set_model(Some(&gtk::StringList::new(&[
        wordcraft_gnome::t!("Mixed"),
        wordcraft_gnome::t!("Automatic"),
        wordcraft_gnome::t!("At Least"),
        wordcraft_gnome::t!("Exactly"),
    ])));
    g.add(&rule);
    let row_extra = Rc::new(RefCell::new(
        serde_json::json!({"rowHeightRule":state["row"]["heightRule"].as_str().filter(|s|*s!="auto").unwrap_or("atLeast")}),
    ));
    {
        let weak = Rc::downgrade(ui);
        let window = w.downgrade();
        let valid = panel_target(ui, &w);
        let extra = row_extra.clone();
        rule.connect_selected_notify(move |r| {
            let Some(ui) = weak.upgrade() else { return };
            if let Some(rule) =
                ["auto", "atLeast", "exact"].get(r.selected().wrapping_sub(1) as usize)
            {
                if *rule != "auto" {
                    *extra.borrow_mut() = serde_json::json!({"rowHeightRule":rule});
                }
                if ui.format_syncing.get() || !valid() {
                    return;
                }
                if let Some(window) = window.upgrade() {
                    if let Some(height) =
                        find_widget(&window, "tool-control-table.properties-rowHeight")
                            .and_downcast::<gtk::SpinButton>()
                    {
                        height.set_sensitive(true);
                        if *rule != "auto"
                            && table_properties::state(&ui)
                                .is_some_and(|s| s["_hasAutomaticHeight"] == true)
                        {
                            let old = ui.format_syncing.replace(true);
                            height.set_text("");
                            ui.format_syncing.set(old);
                            height.set_tooltip_text(Some(wordcraft_gnome::t!(
                                "Enter and confirm a height to apply this rule."
                            )));
                            height.grab_focus();
                            return;
                        }
                    }
                }
                let args = if *rule == "auto" {
                    serde_json::json!({"rowHeight":null})
                } else {
                    serde_json::json!({"rowHeightRule":rule})
                };
                if let Err(e) = format_execute(&ui, "table.properties", args) {
                    if let Some(w) = window.upgrade() {
                        w.add_toast(toast(&e));
                    }
                }
            }
        });
    }
    table_measurement(
        &g,
        wordcraft_gnome::t!("Row Height"),
        state["row"]["height"].as_f64().unwrap_or(18.0),
        1.0,
        1584.,
        ui,
        &w,
        "table.properties",
        "rowHeight",
        row_extra,
    );
    panel_action(
        &g,
        wordcraft_gnome::t!("Restore Automatic Height for Current Row"),
        ui,
        &w,
        "table.properties",
        serde_json::json!({"rowHeight":null}),
    );
    let g = panel_group(&p, wordcraft_gnome::t!("Current Row Pagination"));
    table_property_toggle(
        &g,
        wordcraft_gnome::t!("Repeat as Header"),
        state["row"]["header"].as_bool().unwrap_or(false),
        "headerRow",
        ui,
        &w,
    );
    table_property_toggle(
        &g,
        wordcraft_gnome::t!("Allow Row to Split Across Pages"),
        !state["row"]["cantSplit"].as_bool().unwrap_or(false),
        "allowBreak",
        ui,
        &w,
    );
    let p = panel_page(&w, wordcraft_gnome::t!("Cells"));
    let g = panel_group(&p, wordcraft_gnome::t!("Content Alignment"));
    panel_choice(
        &g,
        wordcraft_gnome::t!("Vertical Alignment"),
        &[
            (wordcraft_gnome::t!("Top"), "top"),
            (wordcraft_gnome::t!("Center"), "center"),
            (wordcraft_gnome::t!("Bottom"), "bottom"),
        ],
        ui,
        &w,
        "table.properties",
        "valign",
    );
    panel_choice(
        &g,
        wordcraft_gnome::t!("Text Direction"),
        &[
            (wordcraft_gnome::t!("Horizontal"), "horizontal"),
            (wordcraft_gnome::t!("Vertical Downwards"), "down"),
            (wordcraft_gnome::t!("Vertical Upwards"), "up"),
        ],
        ui,
        &w,
        "table.textDirection",
        "value",
    );
    let margins = table_margins::build(&p, ui, &w);
    let p = panel_page(&w, wordcraft_gnome::t!("Appearance"));
    let borders = table_borders::build(&p, ui, &w);
    let g = panel_group(&p, wordcraft_gnome::t!("Selected Cell Background"));
    panel_color(
        &g,
        wordcraft_gnome::t!("Background Color"),
        ui,
        &w,
        "table.shading",
    );
    panel_action(
        &g,
        wordcraft_gnome::t!("No Background Color"),
        ui,
        &w,
        "table.shading",
        serde_json::json!({"color":null}),
    );
    table_properties::bind_refresh(ui, &w, margins, borders);
    w.present(Some(parent));
    w
}

pub(super) fn show_split_cells(ui: &Rc<Ui>, parent: &ApplicationWindow) {
    let dialogs::ActionDialog {
        dialog: w,
        page: p,
        apply: b,
    } = dialogs::action(
        wordcraft_gnome::t!("Split Cells"),
        "table-split",
        wordcraft_gnome::t!("Split"),
    );
    let g = panel_group(&p, "");
    let cols = panel_number(&g, wordcraft_gnome::t!("Columns"), 2.0, 1.0, 63.0);
    cols.set_digits(0);
    cols.set_increments(1.0, 1.0);
    let rows = panel_number(&g, wordcraft_gnome::t!("Rows"), 1.0, 1.0, 63.0);
    rows.set_digits(0);
    rows.set_increments(1.0, 1.0);
    g.set_description(Some(wordcraft_gnome::t!(
        "Multiple selected cells are merged before splitting."
    )));
    {
        let ui = ui.clone();
        let w = w.clone();
        let valid = panel_target(&ui, &w);
        b.connect_clicked(glib::clone!(
            #[weak]
            ui,
            #[weak]
            w,
            move |_| {
                if !valid() {
                    return;
                }
                cols.update();
                rows.update();
                if let Err(e) = format_execute(
                    &ui,
                    "table.split",
                    serde_json::json!({"columns":cols.value_as_int(),"rows":rows.value_as_int()}),
                ) {
                    ui.toasts.add_toast(toast(&e));
                }
                w.close();
                ui.document_box.grab_focus();
            }
        ));
    }
    w.present(Some(parent));
}

/// The Delete menus. The first entry empties cells; the others remove structure, and
/// deleting a cell says where the rest of its row goes.
pub(super) const DELETE: [(fn() -> &'static str, &str); 5] = [
    (|| wordcraft_gnome::t!("Cell Contents"), "leaf.clearCells"),
    (
        || wordcraft_gnome::t!("Cell, Shifting the Rest Left"),
        "table.deleteCells",
    ),
    (|| wordcraft_gnome::t!("Row"), "table.deleteRow"),
    (|| wordcraft_gnome::t!("Column"), "table.deleteColumn"),
    (|| wordcraft_gnome::t!("Table"), "table.deleteTable"),
];

/// The names of the rows start at the same place, as in the other panels.
fn align_labels(root: &gtk::Widget) {
    if let Some(label) = root.downcast_ref::<gtk::Label>() {
        label.set_xalign(0.);
        label.set_hexpand(true);
        label.set_halign(gtk::Align::Fill);
    }
    let mut child = root.first_child();
    while let Some(widget) = child {
        child = widget.next_sibling();
        if !widget.is::<gtk::Popover>() {
            align_labels(&widget);
        }
    }
}

/// One command of the table, which closes the menu that shows it.
fn table_row(
    ui: &Rc<Ui>,
    parent: &ApplicationWindow,
    outer: &gtk::Popover,
    inner: Option<&gtk::Popover>,
    label: &str,
    command: &'static str,
    name: &str,
) -> gtk::Button {
    let b = gtk::Button::with_label(label);
    b.add_css_class("flat");
    b.set_widget_name(name);
    let weak = Rc::downgrade(ui);
    let outer = outer.downgrade();
    let inner = inner.map(|p| p.downgrade());
    let parent = parent.downgrade();
    b.connect_clicked(move |_| {
        let Some(ui) = weak.upgrade().filter(|u| !u.closed.get()) else {
            return;
        };
        if let Some(p) = inner.as_ref().and_then(|p| p.upgrade()) {
            p.popdown();
        }
        if let Some(p) = outer.upgrade() {
            close_format_popover(&p);
        }
        if command == "leaf.sort" {
            if let Some(parent) = parent.upgrade() {
                table_data::show_sort(&ui, &parent);
            }
        } else if command == "leaf.splitCells" {
            if tools_change(&ui, use_table_target) {
                if let Some(parent) = parent.upgrade() {
                    show_split_cells(&ui, &parent);
                }
            }
        } else {
            table_command(&ui, command, serde_json::json!({}));
        }
    });
    b
}

fn table_submenu(
    ui: &Rc<Ui>,
    parent: &ApplicationWindow,
    outer: &gtk::Popover,
    title: &str,
    name: &str,
    items: &[(&str, &'static str)],
) -> gtk::MenuButton {
    let menu = gtk::MenuButton::new();
    menu.set_label(title);
    menu.add_css_class("flat");
    menu.set_widget_name(name);
    menu.set_hexpand(true);
    menu.set_direction(gtk::ArrowType::Right);
    accessible_name(&menu, title);
    let pop = gtk::Popover::new();
    let body = gtk::Box::new(gtk::Orientation::Vertical, 3);
    for &(label, command) in items {
        let name = format!("table-action-{command}");
        body.append(&table_row(
            ui,
            parent,
            outer,
            Some(&pop),
            label,
            command,
            &name,
        ));
    }
    pop.set_child(Some(&body));
    menu.set_popover(Some(&pop));
    menu
}

pub(super) fn install_table_controls(
    ui: &Rc<Ui>,
    parent: &ApplicationWindow,
    bar: &gtk::Box,
) -> gtk::MenuButton {
    let menu = gtk::MenuButton::new();
    menu.set_widget_name("table-menu");
    format_menu_label(&menu, wordcraft_gnome::t!("Table"));
    menu.set_direction(gtk::ArrowType::Up);
    menu.set_tooltip_text(Some(wordcraft_gnome::t!("Insert and Edit Tables")));
    let pop = gtk::Popover::new();
    pop.add_css_class("format-popover");
    let content = gtk::Box::new(gtk::Orientation::Vertical, 6);
    content.set_margin_top(8);
    content.set_margin_bottom(8);
    content.set_margin_start(8);
    content.set_margin_end(8);
    let header = format_popover_header(
        &pop,
        &content,
        wordcraft_gnome::t!("Table"),
        &ui.format_group,
    );
    let insert = gtk::Button::with_label(wordcraft_gnome::t!("Insert Table…"));
    insert.add_css_class("flat");
    insert.set_widget_name("table-insert");
    // Stable creation stays below the existing-object properties.
    {
        let ui = ui.clone();
        let p = parent.clone();
        let pop = pop.clone();
        insert.connect_clicked(glib::clone!(
            #[weak]
            ui,
            #[weak]
            p,
            #[weak]
            pop,
            move |_| {
                close_format_popover(&pop);
                show_insert_table(&ui, &p);
            }
        ));
    }
    let from_text =
        gtk::Button::with_label(wordcraft_gnome::t!("Turn the Selected Text into a Table"));
    from_text.add_css_class("flat");
    from_text.set_widget_name("table-from-text");
    let (weak, outer) = (Rc::downgrade(ui), pop.downgrade());
    from_text.connect_clicked(move |_| {
        if let Some(ui) = weak.upgrade() {
            if let Some(pop) = outer.upgrade() {
                close_format_popover(&pop);
            }
            table_data::text_to_table(&ui);
        }
    });
    let context = gtk::Box::new(gtk::Orientation::Vertical, 6);
    context.set_widget_name("table-context");
    content.append(&context);
    let caption = gtk::CheckButton::with_label(wordcraft_gnome::t!("Show Caption"));
    caption.set_widget_name("table-show-caption");
    context.append(&caption);
    {
        let weak = Rc::downgrade(ui);
        let pop = pop.downgrade();
        caption.connect_toggled(move |button| {
            let Some(ui) = weak.upgrade() else {
                return;
            };
            let show = button.is_active();
            let current = ui
                .current
                .borrow()
                .as_ref()
                .and_then(|d| {
                    wordcraft_gnome::captions::table_target(&d.session)
                        .and_then(|t| wordcraft_gnome::captions::for_target(&d.session.doc, &t))
                })
                .is_some_and(|c| c.visible);
            if current == show {
                return;
            }
            if tools_change(&ui, |s| {
                use_table_target(s)?;
                s.run("table.selectTable", &serde_json::json!({}))
                    .map_err(|e| e.to_string())?;
                wordcraft_gnome::captions::set_visible(s, show)
            }) {
                if let Some(pop) = pop.upgrade() {
                    close_format_popover(&pop);
                }
                ui.document_box.grab_focus();
                caret_ensure_visible(&ui);
            }
        });
    }
    context.remove(&caption);
    for (title, name, items) in [
        (
            wordcraft_gnome::t!("Select"),
            "table-select",
            vec![
                (wordcraft_gnome::t!("Cell"), "table.selectCell"),
                (wordcraft_gnome::t!("Row"), "table.selectRow"),
                (wordcraft_gnome::t!("Column"), "table.selectColumn"),
                (wordcraft_gnome::t!("Table"), "table.selectTable"),
            ],
        ),
        (
            wordcraft_gnome::t!("Insert"),
            "table-add",
            vec![
                (wordcraft_gnome::t!("Row Above"), "table.insertRowAbove"),
                (wordcraft_gnome::t!("Row Below"), "table.insertRowBelow"),
                (
                    wordcraft_gnome::t!("Column to the Left"),
                    "table.insertColumnLeft",
                ),
                (
                    wordcraft_gnome::t!("Column to the Right"),
                    "table.insertColumnRight",
                ),
            ],
        ),
        (
            wordcraft_gnome::t!("Delete"),
            "table-delete",
            DELETE.map(|(title, command)| (title(), command)).to_vec(),
        ),
    ] {
        context.append(&table_submenu(ui, parent, &pop, title, name, &items));
    }
    let merge = gtk::Button::with_label(wordcraft_gnome::t!("Merge Cells"));
    merge.set_widget_name("table-merge");
    merge.add_css_class("flat");
    let weak = Rc::downgrade(ui);
    let outer = pop.downgrade();
    merge.connect_clicked(move |_| {
        if let Some(ui) = weak.upgrade() {
            if let Some(p) = outer.upgrade() {
                close_format_popover(&p);
            }
            table_command(&ui, "table.merge", serde_json::json!({}));
        }
    });
    context.append(&merge);
    context.append(&table_submenu(
        ui,
        parent,
        &pop,
        wordcraft_gnome::t!("Split"),
        "table-split",
        &[
            (wordcraft_gnome::t!("Split Cells"), "leaf.splitCells"),
            (wordcraft_gnome::t!("Split Table"), "table.splitTable"),
        ],
    ));
    let calculate = table_data::CALCULATE.map(|(title, command)| (title(), command));
    context.append(&table_submenu(
        ui,
        parent,
        &pop,
        wordcraft_gnome::t!("Calculate"),
        "table-calculate",
        &calculate,
    ));
    context.append(&table_submenu(
        ui,
        parent,
        &pop,
        wordcraft_gnome::t!("Sort and Convert"),
        "table-convert",
        &[
            (wordcraft_gnome::t!("Sort Table…"), "leaf.sort"),
            (wordcraft_gnome::t!("Table to Text"), "leaf.toText"),
        ],
    ));
    let join = gtk::Button::with_label(wordcraft_gnome::t!("Join with Next Table"));
    join.set_widget_name("table-join");
    join.add_css_class("flat");
    let weak = Rc::downgrade(ui);
    let outer = pop.downgrade();
    join.connect_clicked(move |_| {
        if let Some(ui) = weak.upgrade() {
            if let Some(p) = outer.upgrade() {
                close_format_popover(&p);
            }
            join_next_table(&ui);
        }
    });
    context.append(&join);
    let properties = gtk::Button::with_label(wordcraft_gnome::t!("Size, Cells and Borders…"));
    properties.set_widget_name("table-properties");
    properties.add_css_class("flat");
    context.append(&properties);
    {
        let ui = ui.clone();
        let parent = parent.clone();
        let pop = pop.clone();
        properties.connect_clicked(glib::clone!(
            #[weak]
            ui,
            #[weak]
            parent,
            #[weak]
            pop,
            move |_| {
                close_format_popover(&pop);
                show_table_properties(&ui, &parent);
            }
        ));
    }
    let description = gtk::Button::with_label(wordcraft_gnome::t!("Title and Description…"));
    description.set_widget_name("table-description");
    description.add_css_class("flat");
    context.append(&description);
    {
        let (weak, pop) = (Rc::downgrade(ui), pop.downgrade());
        description.connect_clicked(move |_| {
            if let Some(ui) = weak.upgrade() {
                if let Some(pop) = pop.upgrade() {
                    close_format_popover(&pop);
                }
                table_description::show(&ui);
            }
        });
    }
    context.append(&caption);
    {
        let ui = ui.clone();
        pop.connect_show(glib::clone!(
            #[weak]
            ui,
            move |p| refresh_table_controls(&ui, p)
        ));
    }
    for id in [
        "table-select",
        "table-add",
        "table-delete",
        "table-merge",
        "table-split",
        "table-join",
        "table-calculate",
        "table-convert",
        "table-properties",
        "table-description",
        "table-caption",
    ] {
        let name = if id == "table-caption" {
            "table-show-caption"
        } else {
            id
        };
        if let Some(widget) = find_widget(&context, name) {
            let prev = widget.prev_sibling();
            context.remove(&widget);
            let slot = gtk::Box::new(gtk::Orientation::Vertical, 0);
            slot.set_widget_name(&format!("format-row-elements-{id}"));
            slot.append(&widget);
            context.insert_child_after(&slot, prev.as_ref());
        }
    }
    let row = |label: &str, command: &'static str| {
        let name = format!("table-menu-{command}");
        table_row(ui, parent, &pop, None, label, command, &name).upcast::<gtk::Widget>()
    };
    let slot = |id: &str| {
        subject_menu::take(&find_widget(&context, &format!("format-row-elements-{id}")).unwrap())
    };
    // The usual calculation is one click, and the arrow leads to the others.
    let calculate_row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    let title = gtk::Label::new(Some(wordcraft_gnome::t!("Calculate")));
    title.set_xalign(0.);
    title.set_hexpand(true);
    calculate_row.append(&title);
    let sum = adw::SplitButton::new();
    sum.set_label(calculate[0].0);
    sum.set_widget_name("table-menu-calculate");
    let list = table_submenu(ui, parent, &pop, "", "", &calculate);
    let others = list.popover();
    list.set_popover(gtk::Popover::NONE);
    sum.set_popover(others.as_ref());
    let (weak, outer) = (Rc::downgrade(ui), pop.downgrade());
    sum.connect_clicked(move |_| {
        if let Some(ui) = weak.upgrade() {
            if let Some(pop) = outer.upgrade() {
                close_format_popover(&pop);
            }
            table_command(&ui, "leaf.sum", serde_json::json!({}));
        }
    });
    calculate_row.append(&sum);
    let subjects = vec![
        (
            wordcraft_gnome::t!("Style"),
            "style",
            table_styles::page(ui),
        ),
        (
            wordcraft_gnome::t!("Rows and Columns"),
            "rows",
            subject_menu::page(&[
                row(
                    wordcraft_gnome::t!("Insert Row Above"),
                    "table.insertRowAbove",
                ),
                row(
                    wordcraft_gnome::t!("Insert Row Below"),
                    "table.insertRowBelow",
                ),
                row(
                    wordcraft_gnome::t!("Insert Column to the Left"),
                    "table.insertColumnLeft",
                ),
                row(
                    wordcraft_gnome::t!("Insert Column to the Right"),
                    "table.insertColumnRight",
                ),
                row(wordcraft_gnome::t!("Delete Row"), "table.deleteRow"),
                row(wordcraft_gnome::t!("Delete Column"), "table.deleteColumn"),
            ]),
        ),
        (
            wordcraft_gnome::t!("Data"),
            "data",
            subject_menu::page(&[
                row(wordcraft_gnome::t!("Sort Table…"), "leaf.sort"),
                calculate_row.upcast(),
            ]),
        ),
        (
            wordcraft_gnome::t!("Table"),
            "table",
            subject_menu::page(&[
                slot("table-properties"),
                row(wordcraft_gnome::t!("Split at This Row"), "table.splitTable"),
                slot("table-join"),
                row(wordcraft_gnome::t!("Table to Text"), "leaf.toText"),
                row(wordcraft_gnome::t!("Delete Table"), "table.deleteTable"),
            ]),
        ),
        (
            wordcraft_gnome::t!("Text"),
            "text",
            subject_menu::page(&[
                subject_menu::switch_row(&caption, "table-menu-caption"),
                slot("table-description"),
            ]),
        ),
    ];
    subject_menu::hide_rest(&context);
    let subjects = subject_menu::SubjectMenu::install(ui, "table", &pop, &header, subjects);
    context.prepend(&subjects.stack);
    content.remove(&context);
    let body = gtk::Box::new(gtk::Orientation::Vertical, 6);
    body.append(&context);
    let scroll = gtk::ScrolledWindow::new();
    scroll.set_policy(gtk::PolicyType::Never, gtk::PolicyType::Automatic);
    scroll.set_max_content_height(440);
    scroll.set_propagate_natural_height(true);
    scroll.set_child(Some(&body));
    content.append(&scroll);
    for row in [
        context.upcast_ref::<gtk::Widget>(),
        insert.upcast_ref(),
        from_text.upcast_ref(),
    ] {
        align_labels(row);
    }
    content.append(&gtk::Separator::new(gtk::Orientation::Horizontal));
    content.append(&insert);
    content.append(&from_text);
    pop.set_child(Some(&content));
    menu.set_popover(Some(&pop));
    bar.append(&menu);
    menu
}

pub(super) fn refresh_table_controls(ui: &Rc<Ui>, pop: &gtk::Popover) {
    let root = format_dock::body(pop)
        .or_else(|| ui.elements.borrow().as_ref().and_then(|e| e.body_for(pop)));
    let Some(root) = root else {
        return;
    };
    let value = ui.current.borrow();
    let doc = value.as_ref();
    if let Some(w) = find_widget(&root, "table-context") {
        let targeted = doc.is_some_and(|d| {
            wordcraft_gnome::tables::in_table(&d.session)
                || wordcraft_gnome::captions::table_target(&d.session).is_some()
        });
        w.set_sensitive(targeted);
        if !targeted {
            subject_menu::leave(ui, "table");
        }
        if let Some(insert) = find_widget(&root, "table-insert").and_downcast::<gtk::Button>() {
            insert.set_label(if targeted {
                wordcraft_gnome::t!("Insert Another Table…")
            } else {
                wordcraft_gnome::t!("Insert Table…")
            });
        }
        if let Some(from_text) = find_widget(&root, "table-from-text") {
            from_text.set_sensitive(
                !targeted
                    && doc.is_some_and(|d| {
                        !d.session.sel.is_collapsed()
                            && wordcraft_gnome::drawings::selected(&d.session).is_none()
                    }),
            );
        }
    }
    let gallery = ui.table_gallery.borrow().clone();
    if let Some(gallery) = gallery.filter(|g| g.page.is_mapped()) {
        gallery.refresh();
    }
    if let Some(w) = find_widget(&root, "table-merge") {
        let merge = doc.is_some_and(|d| wordcraft_gnome::tables::can_merge(&d.session));
        w.set_sensitive(merge);
        w.follow_tooltip((!merge).then_some(wordcraft_gnome::t!(
            "Select a rectangle of two or more whole cells."
        )));
    }
    if let Some(w) = find_widget(&root, "table-action-table.deleteCells") {
        let delete = doc.is_some_and(|d| wordcraft_gnome::tables::can_delete_cell(&d.session));
        w.set_sensitive(delete);
        w.follow_tooltip((!delete).then_some(wordcraft_gnome::t!(
            "Only one unmerged cell can be deleted, and its row must have others."
        )));
    }
    // Comparing the two tables measures their text: only do it for a menu being shown.
    if let Some(w) = find_widget(&root, "table-join")
        && (format_dock::shown(pop) || root.is_mapped())
    {
        let reason = doc.and_then(|d| wordcraft_gnome::tables::join_unavailable(&d.session));
        w.set_sensitive(reason.is_none());
        w.follow_tooltip(reason);
    }
    if let Some(button) =
        find_widget(&root, "table-show-caption").and_then(|w| w.downcast::<gtk::CheckButton>().ok())
    {
        let shown = doc
            .and_then(|d| {
                wordcraft_gnome::captions::table_target(&d.session)
                    .and_then(|t| wordcraft_gnome::captions::for_target(&d.session.doc, &t))
            })
            .is_some_and(|c| c.visible);
        let body =
            doc.is_some_and(|d| wordcraft_gnome::captions::table_target(&d.session).is_some());
        button.set_sensitive(
            body && doc.is_some_and(|d| !wordcraft_engine::cmd::protect::enforced(&d.session.doc)),
        );
        button.follow_tooltip((!body).then_some(wordcraft_gnome::t!(
            "Captions are available in the document body."
        )));
        button.set_active(shown);
    }
}
