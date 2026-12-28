//! Headings, dashes, repeating, cleaning, accepting all changes and the word lists.
use super::*;
use wordcraft_doc::StoryRef;

async fn until(what: &str, done: impl Fn() -> bool) {
    for _ in 0..400 {
        if done() {
            return;
        }
        glib::timeout_future(std::time::Duration::from_millis(25)).await;
    }
    panic!("timed out waiting for {what}");
}
fn body(ui: &Ui) -> String {
    let current = ui.current.borrow();
    let session = &current.as_ref().unwrap().session;
    session.doc.plain_text(StoryRef::Body)
}
fn style(ui: &Ui, block: usize) -> Option<String> {
    let current = ui.current.borrow();
    let session = &current.as_ref().unwrap().session;
    let place = Pos::body(block, 0);
    session.doc.para_at(&place)?.props.style.clone()
}
async fn pause() {
    glib::timeout_future(std::time::Duration::from_millis(700)).await;
}
fn button(root: &impl IsA<gtk::Widget>, name: &str) -> gtk::Button {
    find_widget(root, name)
        .and_downcast::<gtk::Button>()
        .unwrap_or_else(|| panic!("{name}"))
}
fn entry(root: &impl IsA<gtk::Widget>, name: &str) -> adw::EntryRow {
    find_widget(root, name)
        .and_downcast::<adw::EntryRow>()
        .unwrap_or_else(|| panic!("{name}"))
}

pub(in crate::gnome) fn run(ui: &Rc<Ui>, window: &ApplicationWindow, _app: &Application) {
    let (ui, window) = (ui.clone(), window.clone());
    glib::spawn_future_local(async move {
        opened(
            &ui,
            Session::new(wordcraft_doc::Document::from_text("one\ntwo  words\n\nend")),
            "Writing",
        );
        window.set_title(Some("Leaf Writing48"));
        window.present();
        ui.document_box.grab_focus();
        glib::timeout_future(std::time::Duration::from_millis(400)).await;

        eprintln!("WRITING48_READY heading");
        until("Ctrl+Alt+4", || {
            style(&ui, 0).as_deref() == Some("Heading4")
        })
        .await;
        eprintln!("WRITING48_READY move");
        until("Down", || {
            let current = ui.current.borrow();
            current.as_ref().unwrap().session.sel.focus.path.last() == 1
        })
        .await;
        eprintln!("WRITING48_READY repeat");
        until("F4", || style(&ui, 1).as_deref() == Some("Heading4")).await;
        eprintln!("WRITING48_READY dash");
        until("Ctrl+Alt+minus", || body(&ui).contains('—')).await;

        gtk::prelude::ActionGroupExt::activate_action(&window, "clean-text", None);
        assert_eq!(body(&ui).replace('—', ""), "one\ntwo words\nend");

        tools_change(&ui, |s| {
            s.run("review.trackChanges", &serde_json::json!({"value": true}))
                .map_err(|e| e.to_string())?;
            wordcraft_gnome::editing::apply(s, Edit::Insert("new".into())).map(|_| ())
        });
        let review = ui.review.borrow().clone().unwrap();
        review.show(Some(ReviewKind::Change));
        pause().await;
        let accept = button(&ui.sidebar, "review-accept-all");
        assert!(accept.is_mapped(), "the button appears with the changes");
        eprintln!("WRITING48_SHOT review");
        pause().await;
        accept.emit_clicked();
        until("the changes to go", || !accept.is_mapped()).await;
        assert!(body(&ui).contains("new"));

        let preferences = show_preferences(&window);
        pause().await;
        let open = |name: &str| {
            let row = find_widget(&preferences, name)
                .and_downcast::<adw::ActionRow>()
                .unwrap();
            adw::prelude::ActionRowExt::activate(&row);
        };
        open("preferences-own-replacements");
        pause().await;
        entry(&preferences, "own-replacement-from").set_text("tb");
        entry(&preferences, "own-replacement-to").set_text("también");
        button(&preferences, "own-replacement-add").emit_clicked();
        {
            let current = ui.current.borrow();
            let session = &current.as_ref().unwrap().session;
            let entries = &session.prefs.autocorrect.entries;
            assert!(entries.contains(&("tb".into(), "también".into())));
        }
        eprintln!("WRITING48_SHOT replacements");
        pause().await;
        preferences.pop_subpage();
        pause().await;
        open("preferences-personal-dictionary");
        pause().await;
        let word = entry(&preferences, "personal-dictionary-add");
        word.set_text("Zyrkania");
        word.emit_by_name::<()>("apply", &[]);
        assert_eq!(wordcraft_gnome::proofing::personal_words(), ["zyrkania"]);
        eprintln!("WRITING48_SHOT dictionary");
        pause().await;
        preferences.force_close();
        eprintln!("WRITING48_UI_OK");
        std::process::exit(0);
    });
}
