use super::*;

pub(in crate::gnome) fn accessible_document_ui_test(ui: &Rc<Ui>, app: &Application) {
    let fixture =
        "First paragraph for Orca.\nCafé, español y 😀.\nFinal paragraph.\nBefore  after.";
    let mut session = Session::new(wordcraft_doc::Document::from_text(fixture));
    let picture = wordcraft_engine::cmd::insert::base64_decode(include_str!(
        "../../../tests/fixtures/picture.b64"
    ))
    .unwrap();
    selection::set_caret(&mut session, &Pos::body(3, "Before ".len()), false).unwrap();
    pictures::insert_data(&mut session, &picture).unwrap();
    session
        .run(
            "object.altText",
            &serde_json::json!({"text":"A blue rectangle"}),
        )
        .unwrap();
    selection::set_caret(&mut session, &Pos::body(0, 0), false).unwrap();
    opened(ui, session, "Orca test");
    let doc = ui.current.borrow().as_ref().unwrap().session.doc.clone();
    ui.document_box.grab_focus();
    let weak = Rc::downgrade(ui);
    let app = app.clone();
    let ticks = Rc::new(Cell::new(0));
    eprintln!("ACCESSIBLE_DOCUMENT_READY");
    glib::timeout_add_local(std::time::Duration::from_millis(100), move || {
        ticks.set(ticks.get() + 1);
        assert!(ticks.get() < 1400, "AT-SPI document test timed out");
        if !Path::new("a11y-finish").exists() {
            return glib::ControlFlow::Continue;
        }
        std::fs::remove_file("a11y-finish").unwrap();
        let ui = weak.upgrade().unwrap();
        let current = ui.current.borrow();
        let s = &current.as_ref().unwrap().session;
        assert_eq!(
            s.doc, doc,
            "read, selection and undo leave canonical document unchanged"
        );
        assert_eq!(s.sel.focus, Pos::body(0, 0));
        eprintln!("ACCESSIBLE_DOCUMENT_ENGINE_OK");
        app.quit();
        glib::ControlFlow::Break
    });
}
