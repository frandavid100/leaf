use super::*;
use wordcraft_gnome::annotations as model;

fn form(ui: &Rc<Ui>) -> AnnotationDialog {
    let window = ui.annotation_dialog.borrow().as_ref().unwrap().clone();
    wait_dialog_presented(&window);
    AnnotationDialog {
        name: find_widget(&window, "bookmark-name")
            .and_then(|w| w.downcast().ok())
            .unwrap_or_default(),
        text: find_widget(&window, "comment-text")
            .and_then(|w| w.downcast().ok())
            .unwrap_or_default(),
        submit: find_widget(&window, "annotation-submit")
            .unwrap()
            .downcast()
            .unwrap(),
        error: find_widget(&window, "annotation-error")
            .unwrap()
            .downcast()
            .unwrap(),
        window,
    }
}

/// The field of the open comment, and its button.
fn field(ui: &Rc<Ui>) -> (gtk::TextView, gtk::Button) {
    fn find(w: &gtk::Widget, test: &dyn Fn(&gtk::Widget) -> bool) -> Option<gtk::Widget> {
        if test(w) {
            return Some(w.clone());
        }
        std::iter::successors(w.first_child(), |c| c.next_sibling()).find_map(|c| find(&c, test))
    }
    assert_eq!(
        ui.navigation_pages.visible_child_name().as_deref(),
        Some("comment")
    );
    let page = find_widget(&ui.navigation_pages, "comment-page").unwrap();
    let text = find(&page, &|w| w.is::<gtk::TextView>()).and_downcast();
    let send = find(&page, &|w| {
        w.is::<gtk::Button>() && w.has_css_class("circular")
    });
    (text.unwrap(), send.and_downcast().unwrap())
}

fn open_comment(ui: &Rc<Ui>, id: u32) {
    find_widget(&ui.navigation_pages, &format!("comment-go-{id}"))
        .unwrap()
        .downcast::<gtk::Button>()
        .unwrap()
        .emit_clicked();
}

/// Choose from the menu of a message, which acts on the next idle cycle.
fn choose(ui: &Rc<Ui>, text: &str, action: &str) {
    fn find(w: &gtk::Widget, text: &str) -> Option<gtk::Widget> {
        if w.downcast_ref::<gtk::Label>()
            .is_some_and(|l| l.text() == text)
        {
            return w.parent();
        }
        std::iter::successors(w.first_child(), |c| c.next_sibling()).find_map(|c| find(&c, text))
    }
    let page = find_widget(&ui.navigation_pages, "comment-page").unwrap();
    find(&page, text)
        .unwrap()
        .activate_action(action, None)
        .unwrap();
    let context = glib::MainContext::default();
    while context.pending() {
        context.iteration(false);
    }
}

pub(in crate::gnome) fn annotations_ui_test(
    ui: &Rc<Ui>,
    parent: &ApplicationWindow,
    app: &Application,
) {
    let toggle = find_widget(&ui.sidebar_selector, "sidebar-review")
        .unwrap()
        .downcast::<gtk::ToggleButton>()
        .unwrap();
    let theme = gtk::IconTheme::for_display(&ui.document_box.display());
    assert!(theme.has_icon(toggle.icon_name().as_deref().unwrap()));
    opened(
        ui,
        Session::new(wordcraft_doc::Document::from_text(
            "Café con emoji 🦊.\n\u{c}Segundo párrafo para revisar.",
        )),
        "Annotations",
    );
    {
        let mut value = ui.current.borrow_mut();
        let d = value.as_mut().unwrap();
        d.session
            .run("para.heading1", &serde_json::json!({}))
            .unwrap();
        selection::select_range(&mut d.session, &Pos::body(0, 0), &Pos::body(0, 5)).unwrap();
    }
    gio::prelude::ActionGroupExt::activate_action(parent, "insert-bookmark", None);
    let bookmark = form(ui);
    assert!(!bookmark.submit.is_sensitive());
    bookmark.name.set_text("Café_1");
    bookmark.submit.emit_clicked();
    assert_dialog_closed(&bookmark.window);
    assert_eq!(
        model::bookmarks(&ui.current.borrow().as_ref().unwrap().session),
        ["Café_1"]
    );
    assert_eq!(
        ui.navigation_pages.visible_child_name().as_deref(),
        Some("outline")
    );
    assert!(find_widget(&ui.navigation_pages, "bookmark-go-Café_1").is_some());
    let go = find_widget(&ui.navigation_pages, "bookmark-go-Café_1")
        .unwrap()
        .downcast::<gtk::Button>()
        .unwrap();
    let label = go
        .child()
        .unwrap()
        .last_child()
        .unwrap()
        .downcast::<gtk::Label>()
        .unwrap();
    assert!(label.has_css_class("bookmark-name"));
    for state in [
        gtk::StateFlags::NORMAL,
        gtk::StateFlags::PRELIGHT,
        gtk::StateFlags::FOCUSED,
        gtk::StateFlags::SELECTED,
    ] {
        label.set_state_flags(state, true);
        assert_eq!(
            label.pango_context().font_description().unwrap().weight(),
            gtk::pango::Weight::Normal
        );
    }
    label.unset_state_flags(
        gtk::StateFlags::PRELIGHT | gtk::StateFlags::FOCUSED | gtk::StateFlags::SELECTED,
    );
    let heading = find_widget(&ui.navigation_pages, "outline-heading-0").unwrap();
    assert_eq!(
        heading.next_sibling(),
        find_widget(&ui.navigation_pages, "outline-bookmark-Café_1")
    );
    let expander = heading
        .first_child()
        .unwrap()
        .first_child()
        .unwrap()
        .downcast::<gtk::Button>()
        .unwrap();
    expander.emit_clicked();
    assert!(find_widget(&ui.navigation_pages, "bookmark-go-Café_1").is_none());
    find_widget(&ui.navigation_pages, "outline-heading-0")
        .unwrap()
        .first_child()
        .unwrap()
        .first_child()
        .unwrap()
        .downcast::<gtk::Button>()
        .unwrap()
        .emit_clicked();
    let rev = ui.current.borrow().as_ref().unwrap().session.rev();
    find_widget(&ui.navigation_pages, "bookmark-go-Café_1")
        .unwrap()
        .downcast::<gtk::Button>()
        .unwrap()
        .emit_clicked();
    assert_eq!(ui.current.borrow().as_ref().unwrap().session.rev(), rev);
    let duplicate = show_annotation_dialog(ui, AnnotationEdit::Bookmark).unwrap();
    wait_dialog_presented(&duplicate.window);
    duplicate.name.set_text("Café_1");
    duplicate.submit.emit_clicked();
    assert!(!duplicate.error.text().is_empty());
    duplicate.window.close();
    assert_dialog_closed(&duplicate.window);

    let anchor = {
        let mut current = ui.current.borrow_mut();
        let session = &mut current.as_mut().unwrap().session;
        let paragraph = session.doc.para_at(&Pos::body(0, 0)).unwrap();
        let start = paragraph.text.find("emoji").unwrap();
        let anchor = Pos::body(0, start);
        selection::select_range(session, &anchor, &Pos::body(0, start + 5)).unwrap();
        assert_eq!(session.sel.anchor, anchor);
        anchor
    };
    let pop = show_document_context(ui, parent, 100, 150, DocumentContext::Text);
    // Elements are inserted from their own menus.
    assert!(context_model_row(&pop, wordcraft_gnome::t!("Insert")).is_none());
    context_activate_row(&pop, wordcraft_gnome::t!("Comment…"));
    assert!(!pop.is_visible());
    let (text, submit) = field(ui);
    assert!(!submit.is_sensitive());
    // Navigating while composing must keep the original first-page anchor.
    {
        let mut current = ui.current.borrow_mut();
        selection::set_caret(
            &mut current.as_mut().unwrap().session,
            &Pos::body(1, 1),
            false,
        )
        .unwrap();
    }
    text.buffer().set_text("Review this café 🦊");
    submit.emit_clicked();
    let comments = model::comments(&ui.current.borrow().as_ref().unwrap().session);
    let root = comments[0].id;
    assert_eq!(comments[0].anchor.as_ref(), Some(&anchor));
    let panel = ui.annotations.borrow().as_ref().unwrap().clone();
    // Once written it stays in sight, and the same field answers it.
    assert!(matches!(*panel.open.borrow(), Some(Opened::Comment(id)) if id == root));
    let (text, submit) = field(ui);
    assert!(!submit.is_sensitive());
    text.buffer().set_text("Checked the wording.");
    submit.emit_clicked();
    assert!(
        model::comments(&ui.current.borrow().as_ref().unwrap().session)
            .iter()
            .any(|c| c.parent == Some(root))
    );
    let comments_view = find_widget(&ui.navigation_pages, "review-panel").unwrap();
    assert!(find_widget(&comments_view, "bookmark-go-Café_1").is_none());
    assert!(find_widget(&comments_view, &format!("comment-thread-{root}")).is_some());
    choose(ui, "Checked the wording.", "thread.edit");
    let edit = form(ui);
    edit.text
        .buffer()
        .set_text("Checked the wording.\nSecond line with an accent: á.");
    edit.submit.emit_clicked();
    panel.refresh();
    let page = find_widget(&ui.navigation_pages, "comment-page").unwrap();
    fn resolver(w: &gtk::Widget) -> Option<gtk::ToggleButton> {
        w.downcast_ref()
            .filter(|b: &&gtk::ToggleButton| b.icon_name().is_some())
            .cloned()
            .or_else(|| {
                std::iter::successors(w.first_child(), |c| c.next_sibling())
                    .find_map(|c| resolver(&c))
            })
    }
    let resolve = resolver(&page).unwrap();
    resolve.set_active(true);
    assert!(model::comments(&ui.current.borrow().as_ref().unwrap().session)[0].resolved);
    apply_user_edit(ui, Edit::Undo);
    panel.refresh();
    assert!(!model::comments(&ui.current.borrow().as_ref().unwrap().session)[0].resolved);
    assert!(!resolve.is_active(), "the page follows undo");
    apply_user_edit(ui, Edit::Redo);
    panel.refresh();
    assert!(resolve.is_active());

    // Switching to search must not lose the third navigation tab or its content.
    let search = ui.search.borrow().as_ref().unwrap().clone();
    search.show(false);
    panel.show();
    assert!(!search.toggle.is_active());
    assert_eq!(
        ui.navigation_pages.visible_child_name().as_deref(),
        Some("review")
    );

    // Add a comment on the second page and open each one from its card.
    {
        let mut current = ui.current.borrow_mut();
        selection::select_range(
            &mut current.as_mut().unwrap().session,
            &Pos::body(1, 1),
            &Pos::body(1, 8),
        )
        .unwrap();
    }
    gio::prelude::ActionGroupExt::activate_action(parent, "insert-comment", None);
    let (text, submit) = field(ui);
    text.buffer().set_text("Second page");
    submit.emit_clicked();
    let second = model::comments(&ui.current.borrow().as_ref().unwrap().session)
        .into_iter()
        .find(|comment| comment.text == "Second page")
        .unwrap()
        .id;
    for (id, page) in [(second, 1), (root, 0)] {
        let rev = ui.current.borrow().as_ref().unwrap().session.rev();
        open_comment(ui, id);
        assert_eq!(*panel.active.borrow(), HashSet::from([id]));
        assert_eq!(field(ui).0.buffer().char_count(), 0);
        let mut current = ui.current.borrow_mut();
        let session = &mut current.as_mut().unwrap().session;
        assert_eq!(session.rev(), rev);
        let focus = session.sel.focus.clone();
        let hint = session.page_hint;
        assert_eq!(session.layout().caret_on(&focus, hint).unwrap().page, page);
    }
    // A reply left half written waits for its comment.
    field(ui).0.buffer().set_text("Half");
    open_comment(ui, second);
    assert_eq!(field(ui).0.buffer().char_count(), 0);
    open_comment(ui, root);
    assert_eq!(field(ui).0.buffer().char_count(), 4);
    field(ui).0.buffer().set_text("");

    {
        let mut current = ui.current.borrow_mut();
        let session = &mut current.as_mut().unwrap().session;
        selection::set_caret(session, &Pos::body(0, 0), false).unwrap();
    }
    refresh_selection(ui);
    assert!(
        panel.active.borrow().is_empty(),
        "leaving the anchor clears the highlight"
    );

    // Replacing a document invalidates its pending comment.
    compose_comment(ui);
    let (text, stale) = field(ui);
    text.buffer()
        .set_text("Must not be attached to another document");
    let original = ui.current.borrow().as_ref().unwrap().session.doc.clone();
    opened(ui, Session::new(original.clone()), "Replacement");
    stale.emit_clicked();
    assert_eq!(ui.current.borrow().as_ref().unwrap().session.doc, original);
    panel.show();
    assert!(panel.open.borrow().is_none());
    if std::env::args().any(|a| a == "--bookmarks-demo") {
        ui.outline.borrow().as_ref().unwrap().show();
        eprintln!("ANNOTATIONS_DEMO_READY");
        return;
    }
    if std::env::args().any(|a| a == "--annotations-demo") {
        eprintln!("ANNOTATIONS_DEMO_READY");
        return;
    }
    let dialog = show_annotation_dialog(ui, AnnotationEdit::Bookmark).unwrap();
    wait_dialog_presented(&dialog.window);
    release_document(ui);
    assert_dialog_closed(&dialog.window);
    eprintln!("ANNOTATIONS_UI_OK");
    app.quit();
}
