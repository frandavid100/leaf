//! Page background, drop caps, lighter pictures, whole pages and the word counter.
use super::*;
use wordcraft_gnome::{page_background, preferences, viewer_layout::Fit};

async fn until(what: &str, done: impl Fn() -> bool) {
    for _ in 0..400 {
        if done() {
            return;
        }
        glib::timeout_future(std::time::Duration::from_millis(25)).await;
    }
    panic!("timed out waiting for {what}");
}
async fn pause(milliseconds: u64) {
    glib::timeout_future(std::time::Duration::from_millis(milliseconds)).await;
}
fn act(window: &ApplicationWindow, name: &str) {
    gio::prelude::ActionGroupExt::activate_action(window, name, None);
}
fn click(root: &impl IsA<gtk::Widget>, name: &str) {
    find_widget(root, name)
        .and_downcast::<gtk::Button>()
        .unwrap_or_else(|| panic!("no button {name}"))
        .emit_clicked();
}
fn text(paragraphs: usize) -> String {
    let line = "Once upon a time there was a small printing house near the river. ";
    vec![line.repeat(6).trim().to_owned(); paragraphs].join("\n")
}
/// Noise does not compress, so the file weighs what its pixels weigh.
fn photograph() -> Vec<u8> {
    let (width, height) = (1600_i32, 1200_i32);
    let mut seed = 7_u32;
    let pixels: Vec<u8> = (0..width * height * 3)
        .map(|_| {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (seed >> 24) as u8
        })
        .collect();
    gtk::gdk_pixbuf::Pixbuf::from_bytes(
        &glib::Bytes::from_owned(pixels),
        gtk::gdk_pixbuf::Colorspace::Rgb,
        false,
        8,
        width,
        height,
        width * 3,
    )
    .save_to_bufferv("jpeg", &[("quality", "95")])
    .unwrap()
}

pub(in crate::gnome) fn run(ui: &Rc<Ui>, window: &ApplicationWindow, app: &Application) {
    let (ui, window, app) = (ui.clone(), window.clone(), app.clone());
    glib::spawn_future_local(async move {
        let host = ui.host.upgrade().unwrap();
        opened(
            &ui,
            Session::new(wordcraft_doc::Document::from_text(&text(24))),
            "Design",
        );
        window.set_title(Some("Leaf Design48"));
        window.present();
        fit_width(&ui);
        pause(400).await;

        act(&window, "page-background");
        until("the background dialog", || {
            window
                .visible_dialog()
                .is_some_and(|d| d.widget_name() == "page-background")
        })
        .await;
        let dialog = window.visible_dialog().unwrap();
        find_widget(&dialog, "page-background-colored")
            .and_downcast::<adw::SwitchRow>()
            .unwrap()
            .set_active(true);
        find_widget(&dialog, "page-border-shown")
            .and_downcast::<adw::SwitchRow>()
            .unwrap()
            .set_active(true);
        find_widget(&dialog, "page-border-line")
            .and_downcast::<adw::ComboRow>()
            .unwrap()
            .set_selected(1);
        find_widget(&dialog, "page-border-width")
            .and_downcast::<adw::SpinRow>()
            .unwrap()
            .set_value(1.5);
        find_widget(&dialog, "page-background-watermark")
            .and_downcast::<adw::EntryRow>()
            .unwrap()
            .set_text("BORRADOR");
        pause(900).await;
        eprintln!("DESIGN48_READY background");
        pause(1500).await;
        until("the background", || {
            let current = ui.current.borrow();
            let background = page_background::current(&current.as_ref().unwrap().session);
            background.watermark == "BORRADOR"
                && background.color.is_some()
                && background.border
                    == Some(page_background::PageBorder {
                        style: "double".into(),
                        color: None,
                        width: 1.5,
                    })
        })
        .await;
        dialog.close();
        act(&window, "drop-cap-dropped");
        until("the dialog to close", || window.visible_dialog().is_none()).await;
        pause(700).await;
        eprintln!("DESIGN48_READY page");
        pause(1500).await;

        // Whole pages: one, then two in a row, inside the window.
        let menu = ui
            .document_menu
            .borrow()
            .clone()
            .unwrap()
            .upgrade()
            .unwrap();
        for (name, fit, columns) in [
            ("zoom-whole-page", Fit::Page, 1),
            ("zoom-two-pages", Fit::Spread, 2),
        ] {
            click(&menu, name);
            pause(400).await;
            {
                let current = ui.current.borrow();
                let doc = current.as_ref().unwrap();
                assert!(doc.sizes.len() > 1);
                assert_eq!(doc.arrangement.columns, columns);
                let height = ui.scroll.vadjustment().page_size();
                assert!(doc.arrangement.rows[0].height < height, "{name}");
            }
            assert_eq!(preferences::view(), preferences::View::Fit(fit));
        }
        eprintln!("DESIGN48_READY pages");
        pause(1500).await;

        assert!(
            !find_widget(&host.window, "word-counter")
                .unwrap()
                .get_visible()
        );
        act(&window, "word-count");
        until("the word count", || window.visible_dialog().is_some()).await;
        let dialog = window.visible_dialog().unwrap();
        find_widget(&dialog, "word-count-always")
            .and_downcast::<adw::SwitchRow>()
            .unwrap()
            .set_active(true);
        pause(700).await;
        dialog.force_close();
        until("the count to close", || window.visible_dialog().is_none()).await;
        let counter = find_widget(&host.window, "word-counter")
            .and_downcast::<gtk::Button>()
            .unwrap();
        let label = || counter.label().unwrap_or_default().to_string();
        until("the counter", || {
            counter.is_visible() && label().contains("1872")
        })
        .await;
        selected_command(&ui, "end", true);
        until("the selected words", || {
            label().contains("1872") && label().matches(' ').count() == 3
        })
        .await;
        eprintln!("DESIGN48_READY counter");
        pause(1500).await;

        // A new tab opens with the same view, and remembers a hidden sidebar.
        ui.sidebar_button.set_active(false);
        blank_tab(&app, &host);
        let other = selected_ui(&host).unwrap();
        pause(500).await;
        assert!(!Rc::ptr_eq(&other, &ui));
        assert_eq!(other.fit.get(), Fit::Spread);
        assert!(!other.sidebar.shows_sidebar());
        zoom_step(&other, true);
        let zoom = other.current.borrow().as_ref().unwrap().zoom;
        assert_eq!(preferences::view(), preferences::View::Zoom(zoom));

        let photograph = photograph();
        let weight = photograph.len();
        assert!(tools_change(&other, |s| {
            pictures::insert_data(s, &photograph)?;
            pictures::resize(s, 200., 150., true, true)
        }));
        act(&window, "reduce-pictures");
        let stored = || {
            let current = other.current.borrow();
            let session = &current.as_ref().unwrap().session;
            let (position, _, _) = pictures::selected(session)?;
            let paragraph = session.doc.para_at(&position)?;
            match paragraph.object_at(position.off)? {
                wordcraft_doc::para::InlineObject::Image { media, .. } => {
                    Some(session.doc.media.get(media)?.len())
                }
                _ => None,
            }
        };
        until("the lighter picture", || {
            stored().is_some_and(|size| size * 2 < weight)
        })
        .await;
        eprintln!("DESIGN48_READY picture");
        pause(1500).await;
        eprintln!("DESIGN48_UI_OK");
        std::process::exit(0);
    });
}
