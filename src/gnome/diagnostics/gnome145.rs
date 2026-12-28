//! Docked format panels, tools of what is selected, sidebar views, notices and deselecting.
use super::*;

async fn settle() {
    glib::timeout_future(std::time::Duration::from_millis(500)).await;
}
fn mapped(root: &impl IsA<gtk::Widget>, name: &str) -> bool {
    find_widget(root, name).is_some_and(|widget| widget.is_mapped())
}

/// A pinned panel leaves the page free: beside it, or below it in a narrow window.
async fn docked_panels(ui: &Rc<Ui>, window: &ApplicationWindow) {
    let pop = format_bar::group_pop(ui, "text");
    let header = ui.text_tools.borrow().as_ref().unwrap().header.clone();
    format_bar::open_group(ui, "text", None);
    settle().await;
    assert!(pop.is_visible() && !format_dock::docked(&pop));
    header.pin.set_active(true);
    settle().await;
    assert!(!pop.is_visible() && format_dock::docked(&pop) && format_dock::shown(&pop));
    assert!(mapped(window, "format-side") && !mapped(window, "format-sheet"));
    let side = find_widget(window, "format-side").unwrap();
    let page = ui.current.borrow().as_ref().unwrap().page_frames[0].clone();
    let (side_x, page) = (
        side.compute_bounds(window).unwrap().x(),
        page.compute_bounds(window).unwrap(),
    );
    assert!(
        page.x() + page.width() <= side_x + 1.,
        "the panel covers the page: {page:?}, {side_x}"
    );

    // Another panel takes the place of the first.
    format_bar::open_group(ui, "paragraph", None);
    settle().await;
    assert!(!format_dock::docked(&pop) && pop.child().is_some());
    assert!(format_dock::docked(&format_bar::group_pop(ui, "paragraph")));

    window.set_default_size(480, 850);
    settle().await;
    settle().await;
    assert!(mapped(window, "format-sheet") && !mapped(window, "format-side"));
    window.set_default_size(1280, 850);
    settle().await;
    settle().await;
    assert!(mapped(window, "format-side") && !mapped(window, "format-sheet"));

    // Closing it gives the content back, and the next one floats.
    ui.format_group.dock.borrow().clone().unwrap().close();
    settle().await;
    assert!(!mapped(window, "format-side") && !header.pin.is_active());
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

async fn sidebar_views(ui: &Rc<Ui>, window: &ApplicationWindow) {
    let button = |name: &str| {
        find_widget(window, name)
            .and_downcast::<gtk::ToggleButton>()
            .unwrap()
    };
    ui.sidebar.set_show_sidebar(true);
    settle().await;
    for (name, page) in [
        ("sidebar-view-structure", "outline"),
        ("sidebar-review", "review"),
        ("sidebar-view-pages", "thumbnails"),
    ] {
        button(name).emit_clicked();
        settle().await;
        assert_eq!(
            ui.navigation_pages.visible_child_name().as_deref(),
            Some(page)
        );
        for other in [
            "sidebar-view-structure",
            "sidebar-review",
            "sidebar-view-pages",
        ] {
            assert_eq!(
                button(other).is_active(),
                other == name,
                "{other} in {name}"
            );
        }
        assert_eq!(
            ui.sidebar.sidebar().unwrap().width(),
            240,
            "the names of the views cannot widen the sidebar"
        );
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

/// Every element has one menu, to insert and to edit, with only what applies now.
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
        let rows = names(panel.pop.upcast_ref(), "elements-action-");
        panel.pop.popdown();
        rows
    };
    format_button(ui, "format-elements-menu").unwrap().popup();
    settle().await;
    let rows = names(panel.pop.upcast_ref(), "format-row-elements-");
    assert_eq!(
        rows,
        [
            "shape", "link", "comment", "note", "headers", "breaks", "toc", "bookmark", "equation",
            "symbol", "data", "document"
        ],
        "twelve elements, in one level"
    );
    panel.pop.popdown();

    assert_eq!(page("note"), ["footnote"]);
    selected_command(ui, "docEnd", false);
    gtk::prelude::ActionGroupExt::activate_action(window, "insert-footnote", None);
    settle().await;
    let rows = page("note");
    assert!(
        rows.contains(&"footnote-reference".into())
            && rows.contains(&"footnote-options".into())
            && !rows.contains(&"footnote".into()),
        "inside a note: {rows:?}"
    );
    apply_user_edit(ui, Edit::Undo);

    // Without an index there is nothing to update; with one, another can be added.
    panel.show("toc");
    settle().await;
    assert!(
        mapped(&panel.pop, "elements-insert-toc") && !mapped(&panel.pop, "elements-toc-update")
    );
    panel.pop.popdown();
    wordcraft_gnome::references::insert_toc(
        &mut ui.current.borrow_mut().as_mut().unwrap().session,
        &serde_json::json!({}),
    )
    .unwrap();
    refresh_selection(ui);
    panel.show("toc");
    settle().await;
    assert!(mapped(&panel.pop, "elements-insert-toc") && mapped(&panel.pop, "elements-toc-update"));
    panel.pop.popdown();
    apply_user_edit(ui, Edit::Undo);
    settle().await;

    assert!(!page("shape").contains(&"shape-options".into()));

    // The image and table buttons only insert until there is one to change.
    for (name, insert, context) in [
        ("image", "picture-insert", "picture-context"),
        ("table", "table-insert", "table-context"),
    ] {
        panel.show(name);
        settle().await;
        assert!(mapped(&panel.pop, insert) && !mapped(&panel.pop, context));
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
    assert!(mapped(&panel.pop, "table-insert") && mapped(&panel.pop, "table-context"));
    panel.pop.popdown();
    settle().await;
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
        sidebar_views(&ui, &window).await;
        notices(&ui);
        element_menus(&ui, &window).await;

        selected_command(&ui, "select-all", false);
        let empty = || {
            let current = ui.current.borrow();
            current.as_ref().unwrap().session.sel.is_collapsed()
        };
        assert!(!empty());
        selected_command(&ui, "deselect", false);
        assert!(empty(), "Ctrl+Shift+A leaves only the caret");
        eprintln!("GNOME145_UI_OK");
        std::process::exit(0);
    });
}
