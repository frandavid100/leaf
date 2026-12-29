//! Shortcuts under a non-Latin layout (#300), the toolbar font size (#284) and
//! the incomplete PDF warning (#293), through the real controls.
use super::*;
use serde_json::json;

async fn settle() {
    glib::timeout_future(std::time::Duration::from_millis(400)).await;
}
async fn until(what: &str, done: impl Fn() -> bool) {
    for _ in 0..400 {
        if done() {
            return;
        }
        glib::timeout_future(std::time::Duration::from_millis(25)).await;
    }
    panic!("timed out waiting for {what}");
}

fn font_size(ui: &Rc<Ui>) {
    let control = tool_actions::sizing_control(ui);
    let holder = gtk::Window::new();
    holder.set_child(Some(&control));
    holder.present();
    fn shown_buttons(widget: &gtk::Widget) -> usize {
        let mut count = usize::from(widget.is::<gtk::Button>() && widget.is_visible());
        let mut child = widget.first_child();
        while let Some(next) = child {
            child = next.next_sibling();
            count += shown_buttons(&next);
        }
        count
    }
    let plain = shown_buttons(control.upcast_ref());
    // The menu button holds a toggle button of its own.
    let menu = shown_buttons(&control.last_child().unwrap());
    assert_eq!(plain - menu, 2, "one − and one + beside the font size");
    let spin = find_widget(&control, "format-quick-size-input")
        .and_downcast::<gtk::SpinButton>()
        .unwrap();
    assert!(spin.is_visible());
    spin.set_value(21.);
    assert_eq!(selection_character(ui)["size"].as_f64(), Some(21.));
    holder.destroy();
}

async fn incomplete_pdf(ui: &Rc<Ui>, window: &ApplicationWindow) {
    let folder = std::env::temp_dir().join(format!("leaf-pdf293-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let pdf = folder.join("missing.pdf");
    let doc = wordcraft_doc::Document::from_text("Unassigned \u{40000}");
    for accept in [false, true] {
        pdf_dialog::run_export(ui, doc.clone(), None, pdf.clone(), None, true);
        // A slow export shows its progress first.
        until("the PDF warning", || {
            window
                .visible_dialog()
                .is_some_and(|dialog| dialog.widget_name() == "pdf-incomplete-dialog")
        })
        .await;
        assert!(!pdf.exists(), "the warning comes before writing");
        let dialog = window
            .visible_dialog()
            .and_downcast::<adw::AlertDialog>()
            .unwrap();
        assert!(dialog.body().contains('1') && !dialog.body().contains('\n'));
        settle().await;
        if accept {
            // Return activates the default response, Export Anyway.
            gtk::prelude::WidgetExt::activate_default(&dialog);
            until("the accepted PDF", || pdf.exists()).await;
        } else {
            dialog.close();
            settle().await;
            assert!(!pdf.exists(), "Cancel writes nothing");
        }
        until("the closed warning", || window.visible_dialog().is_none()).await;
    }
    std::fs::remove_dir_all(&folder).unwrap();
}

pub(in crate::gnome) fn run(ui: &Rc<Ui>, window: &ApplicationWindow, _: &Application) {
    let (ui, window) = (ui.clone(), window.clone());
    glib::spawn_future_local(async move {
        opened(
            &ui,
            Session::new(wordcraft_doc::Document::from_text("Layout text")),
            "Layout 300",
        );
        settle().await;
        font_size(&ui);
        incomplete_pdf(&ui, &window).await;
        window.set_title(Some("Leaf Layout300"));
        window.present();
        ui.document_box.grab_focus();
        selected_command(&ui, "select-all", false);
        settle().await;
        // tools/layout300-key-test.sh now presses the physical keys.
        eprintln!("LAYOUT300_READY bold");
        until("Ctrl+B", || selection_character(&ui)["bold"] == json!(true)).await;
        eprintln!("LAYOUT300_READY help");
        until("Ctrl+?", || {
            window.visible_dialog().is_some() || workflows37_checks::shortcuts_window().is_some()
        })
        .await;
        eprintln!("LAYOUT300_UI_OK");
        std::process::exit(0);
    });
}
