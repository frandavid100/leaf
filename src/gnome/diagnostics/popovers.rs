use super::*;

pub(in crate::gnome) struct PinTest {
    pub(in crate::gnome) ui: Rc<Ui>,
    pub(in crate::gnome) sm: gtk::MenuButton,
    pub(in crate::gnome) s: Rc<StylePopover>,
    pub(in crate::gnome) p: Rc<ParagraphPopover>,
    pub(in crate::gnome) tp: gtk::Popover,
    pub(in crate::gnome) tb: gtk::MenuButton,
    pub(in crate::gnome) app: Application,
}

pub(in crate::gnome) fn pin_ui_test(
    ui: &Rc<Ui>,
    sm: &gtk::MenuButton,
    s: &Rc<StylePopover>,
    _pm: &gtk::MenuButton,
    p: &Rc<ParagraphPopover>,
    _tm: &gtk::MenuButton,
    tp: &gtk::Popover,
    tb: &gtk::MenuButton,
    app: &Application,
) {
    pin_test_step(
        Rc::new(PinTest {
            ui: ui.clone(),
            sm: sm.clone(),
            s: s.clone(),
            p: p.clone(),
            tp: tp.clone(),
            tb: tb.clone(),
            app: app.clone(),
        }),
        0,
    );
}

pub(in crate::gnome) fn pin_test_step(t: Rc<PinTest>, step: u8) {
    let ui = &t.ui;
    match step {
        0 => {
            t.sm.popup();
            let sp = t.sm.popover().unwrap();
            let rev = ui.current.borrow().as_ref().unwrap().session.rev();
            // The pin takes the panel out of its popup and puts it beside the page.
            popover_pin(&sp).set_active(true);
            assert!(!sp.is_visible() && format_dock::shown(&sp));
            popover_pin(&sp).set_active(false);
            assert!(!format_dock::shown(&sp) && sp.child().is_some());
            t.sm.popup();
            popover_pin(&sp).set_active(true);
            assert!(!sp.is_visible() && format_dock::shown(&sp));
            assert_eq!(rev, ui.current.borrow().as_ref().unwrap().session.rev());
            style_click(&t.s, "style-apply-Heading1");
        }
        1 => {
            let sp = t.sm.popover().unwrap();
            assert!(
                format_dock::shown(&sp),
                "pinned style must stay drawn after apply and focus"
            );
            format_bar::open_group(ui, "paragraph", None);
            let pp = format_bar::group_pop(ui, "paragraph");
            assert!(!format_dock::shown(&sp) && format_dock::shown(&pp));
            assert!(
                popover_pin(&pp).is_active(),
                "pin must carry to replacement panel"
            );
            t.sm.popup();
            assert!(!format_dock::shown(&pp));
            assert!(popover_pin(&sp).is_active());
            style_click(&t.s, "style-manage-Heading1");
            assert_eq!(t.s.stack.visible_child_name().as_deref(), Some("detail"));
            popover_pin(&sp).set_active(false);
            assert!(!format_dock::shown(&sp), "unpin must close the panel");
            t.sm.popup();
        }
        2 => {
            assert!(
                t.sm.popover().unwrap().is_mapped(),
                "the next panel must float again"
            );
            t.s.main();
            style_click(&t.s, "style-apply-Normal");
            assert!(!t.sm.popover().unwrap().is_visible());
            format_bar::open_group(ui, "paragraph", None);
            let pp = format_bar::group_pop(ui, "paragraph");
            popover_pin(&pp).set_active(true);
            t.p.execute("para.align", serde_json::json!({"value":"center"}));
            assert_eq!(selection_paragraph(ui)["align"], "center");
        }
        3 => {
            let pp = format_bar::group_pop(ui, "paragraph");
            assert!(format_dock::shown(&pp), "pinned paragraph must stay drawn");
            t.p.page("spacing");
            assert_eq!(t.p.stack.visible_child_name().as_deref(), Some("detail"));
            popover_pin(&pp).set_active(false);
            format_bar::open_group(ui, "paragraph", None);
            t.p.execute("para.align", serde_json::json!({"value":"left"}));
            assert!(!pp.is_visible());
            format_bar::open_group(ui, "text", None);
            popover_pin(&t.tp).set_active(true);
            ui.format_bold.set_active(!ui.format_bold.is_active());
        }
        4 => {
            assert!(
                format_dock::shown(&t.tp),
                "pinned text must stay drawn after toggling bold"
            );
            popover_pin(&t.tp).set_active(false);
            format_bar::open_group(ui, "text", None);
            ui.size_input.set_value(18.0);
            assert!(t.tp.is_visible(), "editing a value keeps its popover open");
            assert_eq!(
                wordcraft_engine::cmd::format::state(
                    &ui.current.borrow().as_ref().unwrap().session
                )["size"],
                18.0
            );
            t.tp.popdown();
            format_execute(ui, "insert.table", serde_json::json!({"rows":2,"cols":2})).unwrap();
            t.tb.popup();
            let table = t.tb.popover().unwrap();
            popover_pin(&table).set_active(true);
            let submenu = find_widget(&format_dock::body(&table).unwrap(), "table-add")
                .unwrap()
                .downcast::<gtk::MenuButton>()
                .unwrap();
            submenu.popup();
            find_widget(
                &submenu.popover().unwrap(),
                "table-action-table.insertRowBelow",
            )
            .unwrap()
            .downcast::<gtk::Button>()
            .unwrap()
            .emit_clicked();
        }
        5 => {
            let table = t.tb.popover().unwrap();
            assert!(format_dock::shown(&table), "pinned table must stay drawn");
            let submenu = find_widget(&format_dock::body(&table).unwrap(), "table-delete")
                .unwrap()
                .downcast::<gtk::MenuButton>()
                .unwrap();
            submenu.popup();
            find_widget(
                &submenu.popover().unwrap(),
                "table-action-table.deleteTable",
            )
            .unwrap()
            .downcast::<gtk::Button>()
            .unwrap()
            .emit_clicked();
            assert!(
                !find_widget(&format_dock::body(&table).unwrap(), "table-context")
                    .unwrap()
                    .is_sensitive()
            );
        }
        _ => {
            let table = t.tb.popover().unwrap();
            assert!(
                format_dock::shown(&table),
                "deleting table must not hide pinned popup"
            );
            popover_pin(&table).set_active(false);
            close_format_popover(&table);
            assert!(!table.is_visible());
            assert_eq!(t.app.windows().len(), 1);
            eprintln!("POPOVER_PIN_OK");
            t.app.quit();
            return;
        }
    }
    glib::timeout_add_local_once(std::time::Duration::from_millis(220), move || {
        pin_test_step(t, step + 1)
    });
}
