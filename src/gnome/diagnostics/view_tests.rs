use super::*;

// Real GTK regression: focus restoration after a bottom popover must not pan
// the tall canvas before the subsequent pointer event is hit-tested.
pub(in crate::gnome) fn view_pointer_test(
    ui: &Rc<Ui>,
    menu: &gtk::MenuButton,
    window: &ApplicationWindow,
    app: &Application,
) {
    let text=(0..140).map(|i|format!("Párrafo {i}: texto de prueba para comprobar el cursor al cerrar un menú y volver al documento.\n")).collect::<String>();
    opened(
        ui,
        Session::new(wordcraft_doc::Document::from_text(&text)),
        "Prueba del visor",
    );
    apply_user_edit(ui, Edit::Insert("x".into()));
    assert!(ui.title.subtitle().is_empty());
    assert!(ui.modified.is_visible());
    ui.current.borrow_mut().as_mut().unwrap().fit_to_width = false;
    zoom_to(ui, 0.5);
    let ui = ui.clone();
    let menu = menu.clone();
    let window = window.clone();
    let app = app.clone();
    glib::timeout_add_local_once(std::time::Duration::from_millis(300), move || {
        {
            assert!(
                ui.sidebar_selector
                    .ancestor(gtk::ScrolledWindow::static_type())
                    .is_none()
            );
            let value = ui.current.borrow();
            let d = value.as_ref().unwrap();
            assert_eq!(d.arrangement.columns, 2);
            let a = d.page_frames[0].compute_bounds(&ui.document_box).unwrap();
            let b = d.page_frames[1].compute_bounds(&ui.document_box).unwrap();
            assert!((a.y() - b.y()).abs() < 1.0);
            assert!(b.x() > a.x() + a.width());
            let button = d.thumb_buttons[0]
                .compute_bounds(&ui.thumbnails_box)
                .unwrap();
            let inside = d.thumbs[0].parent().unwrap();
            let image = inside.compute_bounds(&ui.thumbnails_box).unwrap();
            assert!(
                inside
                    .last_child()
                    .unwrap()
                    .downcast::<gtk::Label>()
                    .unwrap()
                    .text()
                    == wordcraft_gnome::i18n::interpolate(
                        wordcraft_gnome::t!("{current} of {total}"),
                        &[
                            ("current", "1".into()),
                            ("total", d.sizes.len().to_string())
                        ]
                    )
            );
            let left = image.x() - button.x();
            let right = button.x() + button.width() - image.x() - image.width();
            let top = image.y() - button.y();
            let bottom = button.y() + button.height() - image.y() - image.height();
            assert!(left >= 11.0 && (7.0..=10.0).contains(&top));
            assert!(
                (left - right).abs() < 1.1 && (top - bottom).abs() < 1.1,
                "thumbnail inset must be symmetric"
            );
        }
        zoom_to(&ui, 0.85);
        let next = ui.clone();
        glib::timeout_add_local_once(std::time::Duration::from_millis(300), move || {
            let (page, top) = {
                let mut value = next.current.borrow_mut();
                let d = value.as_mut().unwrap();
                assert_eq!(d.arrangement.columns, 1);
                let c = d
                    .session
                    .layout()
                    .caret_on(&wordcraft_doc::Pos::body(80, 5), 0)
                    .unwrap();
                (
                    c.page,
                    d.arrangement.pages[c.page].y + c.top as f64 * d.zoom as f64,
                )
            };
            assert!(page > 0);
            let adj = next.scroll.vadjustment();
            adj.set_value(top - adj.page_size() * 0.35);
            let ui = next.clone();
            glib::timeout_add_local_once(std::time::Duration::from_millis(250), move || {
                let (x, y) = {
                    let value = ui.current.borrow();
                    let d = value.as_ref().unwrap();
                    let r = &d.arrangement.pages[page];
                    (r.x + r.width - 65.0, top + 4.0)
                };
                // Formatting now lives in the bottom bar. Its paragraph popup
                // can cover the left page edge; use the far right of this same
                // text line so the dismissing click really is outside it.
                let expected = pos_at_canvas(&ui, x, y).unwrap();
                assert!(expected.path.last() > 50);
                let canvas = ui.document_box.compute_bounds(&window).unwrap();
                let m = menu.compute_bounds(&window).unwrap();
                let scroll = ui.scroll.vadjustment().value();
                eprintln!(
                    "VIEW_POINTER_READY {} {} {} {}",
                    (m.x() + m.width() / 2.0) as i32,
                    (m.y() + m.height() / 2.0) as i32,
                    (canvas.x() as f64 + x) as i32,
                    (canvas.y() as f64 + y) as i32
                );
                glib::timeout_add_local_once(std::time::Duration::from_secs(1), move || {
                    assert!(
                        (ui.scroll.vadjustment().value() - scroll).abs() < 2.0,
                        "popover dismissal moved the viewport"
                    );
                    // GtkPopover consumes the dismissing click. Verify it first,
                    // then let xdotool send a fresh canvas click at the same point.
                    eprintln!("VIEW_POINTER_DISMISSED");
                    glib::timeout_add_local_once(std::time::Duration::from_secs(2), move || {
                        assert!(
                            (ui.scroll.vadjustment().value() - scroll).abs() < 2.0,
                            "canvas focus moved the viewport"
                        );
                        let value = ui.current.borrow();
                        let d = value.as_ref().unwrap();
                        assert_eq!(
                            d.session.sel.focus.path, expected.path,
                            "click must stay on the clicked paragraph"
                        );
                        assert!(d.session.sel.focus.off.abs_diff(expected.off) <= 1);
                        eprintln!("VIEW_POINTER_OK");
                        app.quit();
                    });
                });
            });
        });
    });
}

// Start without a fixture: the shipped application must open a clean document.
pub(in crate::gnome) fn chrome_ui_test(ui: &Rc<Ui>, menu: &gtk::MenuButton, app: &Application) {
    assert_eq!(
        &*ui.document_name.borrow(),
        wordcraft_gnome::t!("New Document")
    );
    assert!(
        ui.current
            .borrow()
            .as_ref()
            .unwrap()
            .session
            .is_untouched_blank()
    );
    assert!(
        ui.sidebar_selector
            .ancestor(gtk::ScrolledWindow::static_type())
            .is_none()
    );
    assert!(menu.popover().unwrap().is::<gtk::PopoverMenu>());
    let model = menu.menu_model().unwrap();
    // Undo and Redo are in the header, not here.
    assert_eq!(model.n_items(), 4);
    let histories = ["undo-history", "redo-history"].map(|name| {
        find_widget(&ui.host.upgrade().unwrap().window, name)
            .and_downcast::<gtk::MenuButton>()
            .unwrap()
    });
    assert!(find_widget(&ui.format_toolbar, "ruler-pin").is_none());
    assert!(
        ui.host
            .upgrade()
            .unwrap()
            .window
            .lookup_action("new-template")
            .is_none()
    );
    assert!(find_widget(&ui.format_toolbar, "table-menu").is_none());
    assert!(find_widget(&ui.format_toolbar, "picture-menu").is_none());
    // Insertion now lives in the shared Elements header, not document options.
    assert!(
        ui.elements
            .borrow()
            .as_ref()
            .is_some_and(|p| p.menu.widget_name() == "elements-menu")
    );
    let add = elements_menu();
    let actions = |m: gio::MenuModel| {
        (0..m.n_items())
            // Submenus have no action.
            .filter_map(|i| m.item_attribute_value(i, "action", None)?.get::<String>())
            .collect::<Vec<_>>()
    };
    assert_eq!(add.n_items(), 3);
    assert_eq!(
        actions(add.item_link(0, "section").unwrap()),
        ["win.elements-table", "win.elements-image"]
    );
    assert_eq!(
        actions(add.item_link(1, "section").unwrap()),
        [
            "win.insert-link",
            "win.insert-comment",
            "win.insert-footnote"
        ]
    );
    let sections = add.item_link(2, "section").unwrap();
    assert_eq!(sections.n_items(), 3);
    assert_eq!(
        actions(
            sections
                .item_link(0, "submenu")
                .unwrap()
                .item_link(0, "section")
                .unwrap()
        ),
        ["win.insert-header", "win.insert-footer"]
    );
    assert_eq!(
        actions(elements_submenu("fields").unwrap().upcast()),
        [
            "win.field-page",
            "win.field-pages",
            "win.field-author",
            "win.field-title",
            "win.field-filename",
            "win.field-date",
            "win.field-time"
        ]
    );
    assert_eq!(sections.item_link(1, "submenu").unwrap().n_items(), 7);
    let more = sections.item_link(2, "submenu").unwrap();
    assert_eq!(
        actions(more.item_link(0, "section").unwrap()),
        [
            "win.elements-toc",
            "win.insert-equation",
            "win.insert-symbol",
            "win.insert-date",
            "win.insert-bookmark"
        ]
    );
    assert_eq!(
        actions(more.item_link(1, "section").unwrap()),
        ["win.text-to-table", "win.insert-document"]
    );
    assert_eq!(
        actions(model.item_link(1, "section").unwrap()),
        ["win.save", "win.save-as", "win.export-pdf", "win.print"]
    );
    assert_eq!(
        actions(model.item_link(2, "section").unwrap()),
        ["win.page-setup", "win.document-properties"]
    );
    let tools = model
        .item_link(2, "section")
        .unwrap()
        .item_link(2, "submenu")
        .unwrap();
    assert_eq!(
        actions(tools.item_link(0, "section").unwrap()),
        ["win.word-count", "win.go-to-page", "win.page-background"]
    );
    assert_eq!(
        actions(tools.item_link(1, "section").unwrap()),
        ["win.compare", "win.clean-text", "win.reduce-pictures"]
    );
    let h = ui.host.upgrade().unwrap();
    assert!(h.window.lookup_action("print").unwrap().is_enabled());
    assert!(h.window.lookup_action("example").is_none());
    assert!(!h.window.lookup_action("undo").unwrap().is_enabled());
    apply_user_edit(ui, Edit::Insert("Prueba".into()));
    refresh_main_actions(&h);
    assert!(h.window.lookup_action("undo").unwrap().is_enabled());
    histories[0].popup();
    let undo = histories[0]
        .popover()
        .and_downcast::<gtk::PopoverMenu>()
        .and_then(|menu| menu.menu_model())
        .unwrap();
    assert_eq!(undo.n_items(), 1);
    assert_eq!(
        undo.item_attribute_value(0, "action", None)
            .unwrap()
            .get::<String>()
            .unwrap(),
        "history.travel"
    );
    assert_eq!(
        undo.item_attribute_value(0, "accel", None)
            .unwrap()
            .get::<String>()
            .unwrap(),
        "<Control>z"
    );
    histories[0].popdown();
    gio::prelude::ActionGroupExt::activate_action(&h.window, "undo", None);
    assert!(ui.current.borrow().as_ref().unwrap().session.can_redo());
    gio::prelude::ActionGroupExt::activate_action(&h.window, "redo", None);
    assert!(ui.current.borrow().as_ref().unwrap().session.can_undo());
    eprintln!("DOCUMENT_CHROME_OK");
    app.quit();
}
