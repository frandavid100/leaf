//! Format panels, tools of what is selected, zoom, element menus, notices and deselecting.
use super::*;
use wordcraft_gnome::toolbar::Placement;

async fn settle() {
    glib::timeout_future(std::time::Duration::from_millis(500)).await;
}
fn mapped(root: &impl IsA<gtk::Widget>, name: &str) -> bool {
    find_widget(root, name).is_some_and(|widget| widget.is_mapped())
}

/// A pinned panel floats over a wide window, and goes below the page in a narrow one.
async fn docked_panels(ui: &Rc<Ui>, window: &ApplicationWindow) {
    let pop = format_bar::group_pop(ui, "text");
    let header = ui.text_tools.borrow().as_ref().unwrap().header.clone();
    let width = || ui.scroll.width();
    let wide = width();
    format_bar::open_group(ui, "text", None);
    settle().await;
    header.pin.set_active(true);
    settle().await;
    assert!(pop.is_visible() && !format_dock::docked(&pop));
    assert_eq!(width(), wide, "a pinned panel takes no width from the page");
    header.pin.set_active(false);
    pop.popdown();
    settle().await;

    window.set_default_size(480, 850);
    settle().await;
    settle().await;
    format_bar::open_group(ui, "text", None);
    settle().await;
    assert!(mapped(window, "format-sheet") && format_dock::docked(&pop));
    // Another panel takes the place of the first.
    format_bar::open_group(ui, "paragraph", None);
    settle().await;
    assert!(!format_dock::docked(&pop) && pop.child().is_some());
    assert!(format_dock::docked(&format_bar::group_pop(ui, "paragraph")));
    ui.format_group.dock.borrow().clone().unwrap().close();
    settle().await;
    assert!(!mapped(window, "format-sheet"));
    window.set_default_size(1280, 850);
    settle().await;
    settle().await;
    format_bar::open_group(ui, "text", None);
    settle().await;
    assert!(pop.is_visible() && !format_dock::docked(&pop));
    pop.popdown();
    settle().await;
}

/// A table brings its own tools, without changing the saved toolbar.
async fn subject_tools(ui: &Rc<Ui>) {
    let saved = wordcraft_gnome::preferences::toolbar_placements("elements");
    assert!(mapped(&ui.format_toolbar, "format-quick-bold"));
    assert!(!mapped(&ui.format_toolbar, "format-quick-table-merge"));
    selected_command(ui, "docEnd", false);
    table_command(
        ui,
        "insert.table",
        serde_json::json!({"rows": 2, "cols": 2}),
    );
    settle().await;
    assert!(mapped(&ui.format_toolbar, "format-quick-table-merge"));
    selected_command(ui, "docStart", false);
    settle().await;
    assert!(!mapped(&ui.format_toolbar, "format-quick-table-merge"));
    assert_eq!(
        wordcraft_gnome::preferences::toolbar_placements("elements"),
        saved
    );
}

/// Always in the toolbar, there if it fits, or only in "More Options".
async fn placements(ui: &Rc<Ui>) {
    let tools = ui.quick_tools.borrow().as_ref().unwrap().clone();
    let shown = |id: &str| {
        find_widget(&ui.format_toolbar, &format!("format-quick-{id}"))
            .unwrap()
            .ancestor(adw::SplitButton::static_type())
            .or_else(|| find_widget(&ui.format_toolbar, &format!("format-quick-{id}")))
            .unwrap()
            .get_visible()
    };
    let always = ["bold", "italic", "underline", "alignment", "list"];
    let width = ui.format_toolbar.width();
    tools.width(300);
    assert!(always.into_iter().all(shown), "they never leave");
    assert!(!shown("size") && !shown("image") && !shown("table"));
    let bar = find_widget(&ui.format_toolbar, "format-pinned-scroll").unwrap();
    assert!(bar.is::<gtk::ScrolledWindow>());
    tools.root();
    settle().await;
    for id in ["size", "ink", "highlight"] {
        assert!(mapped(&tools.overflow, &format!("overflow-tool-text-{id}")));
    }
    for group in ["text", "paragraph", "elements"] {
        for name in ["section", "more"] {
            assert!(mapped(&tools.overflow, &format!("overflow-{name}-{group}")));
        }
    }
    assert!(!mapped(&tools.overflow, "overflow-tool-text-strike"));
    tools.overflow.popdown();
    settle().await;
    // With room for everything, a section is only the row of its "More Options".
    tools.width(4000);
    assert!(
        always
            .into_iter()
            .chain(["size", "image", "breaks", "symbol"])
            .all(shown)
    );
    assert!(!shown("strike") && !shown("headers"));
    tools.root();
    settle().await;
    assert!(mapped(&tools.overflow, "overflow-more-text"));
    assert!(!mapped(&tools.overflow, "overflow-section-text"));
    tools.overflow.popdown();
    settle().await;
    tools.width(width);
}

/// The menus of images and tables have a submenu for each subject.
async fn submenus(ui: &Rc<Ui>) {
    let panel = ui.elements.borrow().as_ref().unwrap().clone();
    for (subject, row) in [
        ("rows", "table-menu-table.insertRowBelow"),
        ("data", "table-menu-calculate"),
        ("table", "table-properties"),
        ("text", "table-menu-caption"),
    ] {
        panel.show("table");
        settle().await;
        assert!(!mapped(&panel.pop, row), "{row} is one level down");
        find_widget(&panel.pop, &format!("table-subject-{subject}"))
            .and_downcast::<gtk::Button>()
            .unwrap()
            .emit_clicked();
        settle().await;
        assert!(mapped(&panel.pop, row) && mapped(&panel.pop, "table-insert"));
        panel.header.button.emit_clicked();
        settle().await;
        assert!(mapped(&panel.pop, &format!("table-subject-{subject}")));
        assert_eq!(panel.header.label.text(), wordcraft_gnome::t!("Table"));
        panel.pop.popdown();
        settle().await;
    }
}

fn notices(ui: &Rc<Ui>) {
    use notices::Kind;
    let banner = ui.notices.banner();
    assert!(!banner.is_revealed());
    ui.notices
        .show(Kind::Fonts, "fonts <b>".into(), "Fonts", |_| {});
    ui.notices
        .show(Kind::NotSaved, "save".into(), "Save", |_| {});
    assert_eq!(banner.title(), "save", "the most serious one goes first");
    ui.notices.hide(Kind::NotSaved);
    assert_eq!(banner.title(), "fonts <b>");
    assert!(banner.is_revealed());
    ui.notices.clear();
    assert!(!banner.is_revealed());
}

fn names(root: &gtk::Widget, prefix: &str) -> Vec<String> {
    let mut found = Vec::new();
    insert48_checks::find_all(root, &mut |widget| {
        if let Some(name) = widget.widget_name().strip_prefix(prefix)
            && widget.is_mapped()
        {
            found.push(name.to_owned());
        }
    });
    found
}

/// The zoom is one row with a list, that leaves the document menu open.
async fn zoom_list(ui: &Rc<Ui>, window: &ApplicationWindow) {
    let owner = ui.document_menu.borrow().as_ref().unwrap().upgrade();
    let menu = owner.and_then(|menu| menu.parent()).unwrap();
    let menu = menu.downcast::<gtk::MenuButton>().unwrap();
    menu.popup();
    settle().await;
    let level = find_widget(window, "zoom-level")
        .and_downcast::<gtk::MenuButton>()
        .unwrap();
    for (name, zoom) in [("zoom-150", 1.5), ("zoom-100", 1.)] {
        level.popup();
        settle().await;
        find_widget(&level.popover().unwrap(), name)
            .and_downcast::<gtk::Button>()
            .unwrap()
            .emit_clicked();
        settle().await;
        let current = ui.current.borrow();
        let document = current.as_ref().unwrap();
        assert!((document.zoom - zoom).abs() < 0.01 && !document.fit_to_width);
        assert_eq!(ui.zoom_label.text(), format!("{:.0} %", zoom * 100.));
    }
    // The steps are in the list too, and it stays open.
    level.popup();
    settle().await;
    ui.zoom_in.emit_clicked();
    ui.zoom_in.emit_clicked();
    settle().await;
    assert!(ui.zoom_in.is_mapped() && ui.current.borrow().as_ref().unwrap().zoom > 1.05);
    level.popdown();
    settle().await;
    assert!(level.is_mapped() && !level.popover().unwrap().is_visible());
    menu.popdown();
    settle().await;
}

/// The pages of the sidebar are one stop for Tab, and the arrows go from page to page.
async fn page_stops(ui: &Rc<Ui>, window: &ApplicationWindow) {
    let text = "A line of a long document.\n".repeat(150);
    opened(
        ui,
        Session::new(wordcraft_doc::Document::from_text(&text)),
        "One stop for the pages",
    );
    settle().await;
    let pages = ui.current.borrow().as_ref().unwrap().thumb_buttons.clone();
    assert!(pages.len() > 2 && ui.thumbnails_box.is_mapped());
    ui.document_box.grab_focus();
    let list = ui.thumbnails_box.clone();
    let focused = || gtk::prelude::GtkWindowExt::focus(window);
    assert!(list.child_focus(gtk::DirectionType::TabForward));
    assert_eq!(focused().as_ref(), Some(pages[0].upcast_ref()));
    assert!(list.child_focus(gtk::DirectionType::Down));
    assert_eq!(focused().as_ref(), Some(pages[1].upcast_ref()));
    assert!(!list.child_focus(gtk::DirectionType::TabForward));
}

/// The pages are listed under the name of their part, and a part can change places.
async fn page_groups(ui: &Rc<Ui>) {
    let run = |ui: &Rc<Ui>, command: &str, args: serde_json::Value| {
        assert!(tools_change(ui, |s| s
            .run(command, &args)
            .map(|_| ())
            .map_err(|e| e.to_string())));
    };
    opened(
        ui,
        Session::new(wordcraft_doc::Document::from_text("Cover\nOne\nTwo\nThree")),
        "Pages in groups",
    );
    for para in 1..4 {
        run(
            ui,
            "caret.set",
            serde_json::json!({"pos": Pos::body(para, 0)}),
        );
        run(ui, "para.heading1", serde_json::json!({}));
        run(ui, "para.pageBreakBefore", serde_json::json!({}));
    }
    settle().await;
    settle().await;
    let label = |clamp: &adw::Clamp| {
        let button = clamp.child().and_downcast::<gtk::MenuButton>().unwrap();
        let content = button.child().unwrap();
        content.first_child().and_downcast::<gtk::Label>().unwrap()
    };
    // What the list has from top to bottom: a name, or the number of a page.
    let listed = || {
        let pages = ui.current.borrow().as_ref().unwrap().thumb_buttons.clone();
        let mut rows = Vec::new();
        let mut next = ui.thumbnails_box.first_child();
        while let Some(widget) = next {
            rows.push(match pages.iter().position(|p| *p == widget) {
                Some(page) => (page + 1).to_string(),
                None => {
                    let clamp = widget.downcast_ref::<adw::Clamp>().unwrap();
                    label(clamp).text().to_string()
                }
            });
            next = widget.next_sibling();
        }
        rows
    };
    assert_eq!(listed(), ["1", "One", "2", "Two", "3", "Three", "4"]);
    let name = |i: usize| {
        find_widget(&ui.thumbnails_box, &format!("page-group-{i}"))
            .and_then(|w| w.downcast::<gtk::MenuButton>().ok())
            .unwrap()
    };
    let act = |i: usize, action: &str| {
        name(i).popup();
        name(i)
            .activate_action(&format!("group.{action}"), None)
            .unwrap();
        name(i).popdown();
    };
    act(0, "up");
    assert_eq!(listed(), ["1", "One", "2", "Two", "3", "Three", "4"]);
    act(0, "down");
    settle().await;
    assert_eq!(listed(), ["1", "Two", "2", "One", "3", "Three", "4"]);
    act(2, "up");
    settle().await;
    assert_eq!(listed(), ["1", "Two", "2", "Three", "3", "One", "4"]);
    // A name keeps within the edges of the pages, and a long one is cut.
    run(ui, "caret.set", serde_json::json!({"pos": Pos::body(1, 0)}));
    let long = "A very long name that no thumbnail has room for ";
    run(ui, "text.insert", serde_json::json!({"text": long}));
    settle().await;
    settle().await;
    let edges = |widget: &gtk::Widget| {
        let r = widget.compute_bounds(&ui.thumbnails_box).unwrap();
        (r.x(), r.x() + r.width())
    };
    let page = edges(ui.current.borrow().as_ref().unwrap().thumbs[1].upcast_ref());
    for i in 0..3 {
        let content = name(i).child().unwrap();
        let (start, end) = edges(&content);
        assert!((start - page.0).abs() <= 1., "{start} {page:?}");
        assert!(end <= page.1 + 1., "{end} {page:?}");
        let cut = content.first_child().and_downcast::<gtk::Label>().unwrap();
        assert_eq!(cut.layout().is_ellipsized(), i == 0);
    }
    run(ui, "edit.undo", serde_json::json!({}));
    // Without headings there are only pages.
    run(ui, "edit.undo", serde_json::json!({}));
    run(ui, "edit.undo", serde_json::json!({}));
    run(ui, "select.all", serde_json::json!({}));
    run(ui, "para.normal", serde_json::json!({}));
    settle().await;
    settle().await;
    assert_eq!(listed(), ["1", "2", "3", "4"]);
}

/// Every element has one menu, to insert and to edit. What cannot be used now is greyed.
async fn element_menus(ui: &Rc<Ui>, window: &ApplicationWindow) {
    opened(
        ui,
        Session::new(wordcraft_doc::Document::from_text("Elements")),
        "One menu for each element",
    );
    settle().await;
    let panel = ui.elements.borrow().as_ref().unwrap().clone();
    let page = |name: &str| {
        panel.show(name);
        let mut rows = Vec::new();
        insert48_checks::find_all(panel.pop.upcast_ref(), &mut |widget| {
            if let Some(name) = widget.widget_name().strip_prefix("elements-action-")
                && widget.is_mapped()
            {
                rows.push((name.to_owned(), widget.is_sensitive()));
            }
        });
        panel.pop.popdown();
        rows
    };
    let usable = |rows: &[(String, bool)], name: &str| {
        rows.iter()
            .find(|(id, _)| id == name)
            .unwrap_or_else(|| panic!("{name} in {rows:?}"))
            .1
    };
    assert!(find_widget(window, "format-elements-menu").is_none());
    let tools = ui.quick_tools.borrow().as_ref().unwrap().clone();
    tools.root();
    settle().await;
    let rows = names(window.upcast_ref(), "overflow-tool-elements-");
    let with = |mode| {
        let saved = wordcraft_gnome::preferences::toolbar_placements("elements");
        saved
            .into_iter()
            .filter(|(id, each)| {
                *each == mode && wordcraft_gnome::toolbar::ELEMENTS.contains(&id.as_str())
            })
            .map(|(id, _)| id)
            .collect::<Vec<_>>()
    };
    let mut expected = with(Placement::IfRoom);
    expected.retain(|id| !mapped(&ui.format_toolbar, &format!("format-quick-{id}")));
    assert_eq!(rows, expected, "the elements that do not fit");
    // The others are one level down, and from there everything leads back.
    let press = |name: &str| {
        find_widget(window, name)
            .and_downcast::<gtk::Button>()
            .unwrap_or_else(|| panic!("{name}"))
            .emit_clicked();
    };
    press("overflow-more-elements");
    settle().await;
    let rows = names(window.upcast_ref(), "more-tool-elements-");
    assert_eq!(rows, with(Placement::More));
    press("more-tool-elements-headers");
    settle().await;
    assert!(!mapped(window, "more-tool-elements-headers"));
    panel.header.button.emit_clicked();
    settle().await;
    assert!(mapped(window, "more-tool-elements-headers"));
    let back = || {
        let pop = tools.overflow.popover().unwrap();
        let entries = ui.format_group.entries.borrow();
        let header = entries
            .iter()
            .find(|(p, _)| p.upgrade().as_ref() == Some(&pop));
        header.unwrap().1.clone()
    };
    back().button.emit_clicked();
    settle().await;
    assert!(mapped(window, "overflow-more-elements"));
    // Tools of a kind share one row, and every list leads back to the one before.
    press("overflow-more-text");
    settle().await;
    assert!(mapped(window, "more-tool-text-strike") && !mapped(window, "more-tool-text-shadow"));
    press("overflow-more-effects");
    settle().await;
    assert!(mapped(window, "more-tool-text-shadow"));
    back().button.emit_clicked();
    settle().await;
    assert!(mapped(window, "more-tool-text-strike"));
    press("more-tool-text-phonetic");
    settle().await;
    back().button.emit_clicked();
    settle().await;
    assert!(mapped(window, "more-tool-text-strike"), "back to its list");
    tools.overflow.popdown();
    settle().await;

    let rows = page("note");
    assert!(usable(&rows, "footnote") && !usable(&rows, "footnote-options"));
    selected_command(ui, "docEnd", false);
    gtk::prelude::ActionGroupExt::activate_action(window, "insert-footnote", None);
    settle().await;
    let rows = page("note");
    assert!(
        usable(&rows, "footnote-reference")
            && usable(&rows, "footnote-options")
            && !usable(&rows, "footnote"),
        "inside a note: {rows:?}"
    );
    apply_user_edit(ui, Edit::Undo);

    // Without an index there is nothing to update; with one, another can be added.
    panel.show("toc");
    settle().await;
    let active = |name: &str| {
        let widget = find_widget(&panel.pop, name).unwrap();
        assert!(widget.is_mapped(), "{name}");
        widget.is_sensitive()
    };
    assert!(active("elements-insert-toc") && !active("elements-toc-update"));
    panel.pop.popdown();
    wordcraft_gnome::references::insert_toc(
        &mut ui.current.borrow_mut().as_mut().unwrap().session,
        &serde_json::json!({}),
    )
    .unwrap();
    refresh_selection(ui);
    panel.show("toc");
    settle().await;
    assert!(active("elements-insert-toc") && active("elements-toc-update"));
    panel.pop.popdown();
    apply_user_edit(ui, Edit::Undo);
    settle().await;

    assert!(!usable(&page("shape"), "shape-options"));

    // The settings of images and tables are visible, but greyed until there is one to change.
    for (name, insert, context) in [
        ("image", "picture-insert", "picture-context"),
        ("table", "table-insert", "table-context"),
    ] {
        panel.show(name);
        settle().await;
        assert!(active(insert) && !active(context));
        panel.pop.popdown();
        settle().await;
    }
    table_command(
        ui,
        "insert.table",
        serde_json::json!({"rows": 2, "cols": 2}),
    );
    panel.show("table");
    settle().await;
    assert!(active("table-insert") && active("table-context"));
    panel.pop.popdown();
    settle().await;
    submenus(ui).await;
}

/// Every control named after another one still has it (issue 437).
fn emptied_labels(widget: &gtk::Widget, labels: &mut usize) {
    let relation = gtk::AccessibleRelation::LabelledBy;
    if gtk::test_accessible_has_relation(widget, relation) {
        *labels += 1;
        // The only way to read the list: GTK describes it when it is not the one expected.
        let list: Option<glib::GString> = unsafe {
            glib::translate::from_glib_full(gtk::ffi::gtk_test_accessible_check_relation(
                glib::translate::ToGlibPtr::to_glib_none(widget.upcast_ref::<gtk::Accessible>()).0,
                glib::translate::IntoGlib::into_glib(relation),
                widget.as_ptr(),
                std::ptr::null_mut::<gtk::ffi::GtkWidget>(),
            ))
        };
        let empty = list.is_some_and(|list| list.contains("<null>"));
        assert!(!empty, "{} lost what names it", widget.widget_name());
    }
    let mut child = widget.first_child();
    while let Some(widget) = child {
        emptied_labels(&widget, labels);
        child = widget.next_sibling();
    }
}

pub(in crate::gnome) fn run(ui: &Rc<Ui>, window: &ApplicationWindow, _: &Application) {
    let (ui, window) = (ui.clone(), window.clone());
    glib::spawn_future_local(async move {
        let text = "A paragraph for the panels.\nAnother one.";
        opened(
            &ui,
            Session::new(wordcraft_doc::Document::from_text(text)),
            "Panels beside the page",
        );
        window.set_default_size(1280, 850);
        settle().await;
        docked_panels(&ui, &window).await;
        subject_tools(&ui).await;
        placements(&ui).await;
        notices(&ui);
        zoom_list(&ui, &window).await;
        element_menus(&ui, &window).await;
        page_stops(&ui, &window).await;
        page_groups(&ui).await;
        // Orca passes over a decoration.
        let number = adw::SpinRow::with_range(0., 9., 1.);
        assert_eq!(number.accessible_role(), gtk::AccessibleRole::ListItem);

        selected_command(&ui, "select-all", false);
        let empty = || {
            let current = ui.current.borrow();
            current.as_ref().unwrap().session.sel.is_collapsed()
        };
        assert!(!empty());
        selected_command(&ui, "deselect", false);
        assert!(empty(), "Ctrl+Shift+A leaves only the caret");
        if std::env::var_os("GTK_A11Y").is_some() {
            let mut labels = 0;
            emptied_labels(window.upcast_ref(), &mut labels);
            assert!(labels > 20, "GTK must tell its relations here: {labels}");
        }
        eprintln!("GNOME145_UI_OK");
        std::process::exit(0);
    });
}
