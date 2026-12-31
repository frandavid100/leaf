//! Tab, Page Down, paragraph, case and spacing keys, and the correction switches.
use super::*;
use wordcraft_doc::StoryRef;

async fn until(ui: &Ui, what: &str, done: impl Fn(&Session) -> bool) {
    for _ in 0..400 {
        if done(&ui.current.borrow().as_ref().unwrap().session) {
            return;
        }
        glib::timeout_future(std::time::Duration::from_millis(25)).await;
    }
    let text = ui
        .current
        .borrow()
        .as_ref()
        .unwrap()
        .session
        .doc
        .plain_text(StoryRef::Body);
    panic!("timed out waiting for {what}: {:.200}", text);
}
fn body(s: &Session) -> String {
    s.doc.plain_text(StoryRef::Body)
}

pub(in crate::gnome) fn run(ui: &Rc<Ui>, window: &ApplicationWindow, _app: &Application) {
    let (ui, window) = (ui.clone(), window.clone());
    glib::spawn_future_local(async move {
        let text = (0..120).map(|i| format!("line {i}")).collect::<Vec<_>>();
        opened(
            &ui,
            Session::new(wordcraft_doc::Document::from_text(&text.join("\n"))),
            "Keys",
        );
        window.set_title(Some("Leaf Typing48"));
        window.present();
        ui.document_box.grab_focus();
        glib::timeout_future(std::time::Duration::from_millis(400)).await;

        // tools/typing48-key-test.sh presses the keys.
        eprintln!("TYPING48_READY tab");
        until(&ui, "Tab", |s| body(s).starts_with("\tline 0\n")).await;
        assert!(ui.document_box.has_focus(), "Tab stays in the document");
        eprintln!("TYPING48_READY space");
        until(&ui, "Ctrl+Shift+Space", |s| {
            body(s).starts_with("\t\u{a0}line 0\n")
        })
        .await;
        eprintln!("TYPING48_READY down");
        until(&ui, "Alt+Shift+Down", |s| {
            body(s).starts_with("line 1\n\t\u{a0}line 0\n")
        })
        .await;
        eprintln!("TYPING48_READY case");
        until(&ui, "Shift+F3", |s| body(s).contains("LINE 0\n")).await;
        eprintln!("TYPING48_READY double");
        until(&ui, "Ctrl+2", |s| {
            let p = s.doc.para_at(&s.sel.focus).unwrap();
            p.props.line_spacing.is_some()
        })
        .await;

        // A misspelled word is underlined, also on screen, when the caret leaves it.
        {
            let mut current = ui.current.borrow_mut();
            let session = &mut current.as_mut().unwrap().session;
            wordcraft_gnome::proofing_defaults::apply(session, "es-ES", true).unwrap();
        }
        after_content_change(&ui);
        apply_user_edit(&ui, Edit::Insert(" qqqtypedzz".into()));
        glib::timeout_future(std::time::Duration::from_millis(400)).await;
        let painted = || ui.current.borrow().as_ref().unwrap().painted_layout.clone();
        let typing = painted();
        selected_command(&ui, "left", false);
        assert!(!typing.ptr_eq(&painted()), "the page is drawn again");
        assert!(!ui.current.borrow_mut().as_mut().unwrap().pages_outdated());

        selected_command(&ui, "docStart", false);
        glib::timeout_future(std::time::Duration::from_millis(400)).await;
        assert_eq!(ui.scroll.vadjustment().value(), 0.0);
        eprintln!("TYPING48_READY page");
        until(&ui, "Page Down", |s| s.sel.focus.path.0[0] > 5).await;
        assert!(ui.scroll.vadjustment().value() > 100.0, "the view follows");
        eprintln!("TYPING48_READY up");
        until(&ui, "Page Up", |s| s.sel.focus.path.0[0] == 0).await;

        let dialog = show_preferences(&window);
        open_preferences(&dialog, "preferences-corrections");
        for correction in wordcraft_gnome::autocorrect::Correction::ALL {
            let name = format!("preferences-correct-{}", correction.key());
            let switch = find_widget(&dialog, &name)
                .and_downcast::<gtk::Switch>()
                .unwrap();
            assert!(switch.is_active());
            switch.set_active(false);
            assert!(!wordcraft_gnome::autocorrect::enabled(correction));
        }
        dialog.force_close();
        let quotes = ui
            .current
            .borrow()
            .as_ref()
            .unwrap()
            .session
            .prefs
            .autocorrect
            .smart_quotes;
        assert!(!quotes, "open documents follow the preference");
        eprintln!("TYPING48_UI_OK");
        std::process::exit(0);
    });
}
