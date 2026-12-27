//! Borders on selected cells (#265) and whole-table cell margins (#268)
//! through the real Table Properties controls.
use super::*;
use alpha43_checks::capture;
use serde_json::json;
use wordcraft_gnome::cell_borders;

async fn settle() {
    glib::timeout_future(std::time::Duration::from_millis(500)).await;
}
fn document(ui: &Ui) -> (wordcraft_doc::Document, usize) {
    let c = ui.current.borrow();
    let s = &c.as_ref().unwrap().session;
    (s.doc.clone(), s.undo_depth())
}
fn borders(ui: &Ui, whole: bool) -> serde_json::Value {
    cell_borders::state(&ui.current.borrow().as_ref().unwrap().session, whole).unwrap()
}
fn control<T: IsA<gtk::Widget>>(dialog: &adw::PreferencesDialog, name: &str) -> T {
    find_widget(dialog, name)
        .and_downcast()
        .unwrap_or_else(|| panic!("missing control {name}"))
}
async fn show_page(dialog: &adw::PreferencesDialog, name: &str) {
    let page = control::<gtk::Widget>(dialog, name)
        .ancestor(adw::PreferencesPage::static_type())
        .and_downcast::<adw::PreferencesPage>()
        .unwrap();
    dialog.set_visible_page(&page);
    settle().await;
}

pub(in crate::gnome) fn test(ui: &Rc<Ui>, window: &ApplicationWindow, app: &Application) {
    let (ui, window, app) = (ui.clone(), window.clone(), app.clone());
    glib::spawn_future_local(async move {
        window.set_default_size(1200, 1000);
        let mut s = Session::new(wordcraft_doc::Document::new());
        s.run("insert.table", &json!({"rows":4,"cols":4})).unwrap();
        s.run("table.borders", &json!({"kind":"none"})).unwrap();
        let from = s.sel.focus.clone();
        let mut to = from.clone();
        to.path.0[1] = 2;
        to.path.0[2] = 2;
        opened(&ui, s, "Cell borders");
        // A caret starts on the whole table; a block of cells on itself.
        for whole in [true, false] {
            if !whole {
                let mut c = ui.current.borrow_mut();
                selection::select_range(&mut c.as_mut().unwrap().session, &from, &to).unwrap();
            }
            refresh_selection(&ui);
            settle().await;
            let before = document(&ui);
            let dialog = show_table_properties(&ui, &window);
            settle().await;
            show_page(&dialog, "table-border-all").await;
            let scope: adw::ComboRow = control(&dialog, "table-border-scope");
            assert_eq!(scope.selected(), u32::from(whole));
            scope.set_selected(u32::from(!whole));
            scope.set_selected(u32::from(whole));
            settle().await;
            assert_eq!(document(&ui), before, "opening and scope are read-only");
            dialog.close();
            settle().await;
        }
        let dialog = show_table_properties(&ui, &window);
        settle().await;
        show_page(&dialog, "table-border-all").await;
        let style: adw::ComboRow = control(&dialog, "table-border-style");
        let width: gtk::SpinButton = control(&dialog, "table-border-width");
        let before = document(&ui);
        // Without lines these choose the next line; they must not add any.
        style.set_selected(3);
        width.set_value(2.);
        settle().await;
        assert_eq!(document(&ui), before);
        control::<gtk::Button>(&dialog, "table-border-outside").emit_clicked();
        settle().await;
        assert_eq!(document(&ui).1, before.1 + 1, "one Undo step");
        let v = borders(&ui, false);
        assert_eq!((&v["style"], &v["width"]), (&json!("dashed"), &json!(2.0)));
        for side in ["top", "bottom", "left", "right"] {
            assert_eq!(v["edges"][side], true);
        }
        assert_eq!(v["edges"]["insideH"], false);
        assert_eq!(borders(&ui, true)["edges"]["right"], false);
        assert!(
            control::<gtk::Button>(&dialog, "table-border-outside").has_css_class("current-style")
        );
        // Again keeps the line: there is no toggle.
        let bottom: gtk::Button = control(&dialog, "table-border-bottom");
        let before = document(&ui);
        bottom.emit_clicked();
        settle().await;
        assert_eq!(document(&ui), before);
        width.set_value(1.);
        settle().await;
        let v = borders(&ui, false);
        assert_eq!(
            (&v["width"], &v["edges"]["insideV"]),
            (&json!(1.0), &json!(false))
        );
        control::<adw::ExpanderRow>(&dialog, "table-border-color").set_expanded(true);
        #[allow(deprecated)]
        {
            use gtk::prelude::ColorChooserExt;
            let picker: gtk::Box = control(&dialog, "table-border-chooser");
            settle().await;
            find_widget(&picker, "color-custom-editor")
                .and_downcast::<gtk::ColorChooserWidget>()
                .unwrap()
                .emit_by_name::<()>("color-activated", &[&gdk::RGBA::parse("#C01C28").unwrap()]);
        }
        settle().await;
        assert_eq!(borders(&ui, false)["color"], "C01C28");
        capture(&window, &window, "cells265-borders").await;
        apply_user_edit(&ui, Edit::Undo);
        settle().await;
        assert_eq!(borders(&ui, false)["color"], "auto", "live after Undo");

        let top = "tool-control-table.cellMargins-top";
        show_page(&dialog, top).await;
        let before = document(&ui);
        let margin: gtk::SpinButton = control(&dialog, top);
        assert_eq!(margin.value(), 0.);
        margin.set_value(0.5);
        settle().await;
        let margins = {
            let c = ui.current.borrow();
            wordcraft_gnome::tables::default_margins(&c.as_ref().unwrap().session).unwrap()
        };
        assert!((margins[0] - 0.5 * 72. / 2.54).abs() < 0.01);
        assert_eq!((margins[1], margins[2], margins[3]), (5.4, 0., 5.4));
        assert_eq!(document(&ui).1, before.1 + 1);
        capture(&window, &window, "cells265-margins").await;
        dialog.close();
        settle().await;
        {
            let mut c = ui.current.borrow_mut();
            selection::set_caret(&mut c.as_mut().unwrap().session, &from, false).unwrap();
        }
        refresh_selection(&ui);
        capture(&window, &window, "cells265-document").await;
        println!("CELLS265_UI_OK");
        app.quit();
    });
}
