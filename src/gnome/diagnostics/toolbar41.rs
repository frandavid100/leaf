//! Acceptance checks for real controls in their direct and overflow locations.
use super::*;
use wordcraft_gnome::toolbar::Placement;
async fn settle() {
    glib::timeout_future(std::time::Duration::from_millis(400)).await;
}
fn click(root: &impl IsA<gtk::Widget>, name: &str) {
    let widget = find_widget(root, name).unwrap_or_else(|| panic!("missing {name}"));
    if let Ok(menu) = widget.clone().downcast::<gtk::MenuButton>() {
        menu.popup();
    } else {
        widget.downcast::<gtk::Button>().unwrap().emit_clicked();
    }
}
fn state(ui: &Ui) -> (wordcraft_doc::Document, usize) {
    let current = ui.current.borrow();
    let s = &current.as_ref().unwrap().session;
    (s.doc.clone(), s.undo_depth())
}
/// Choose in Preferences where a tool is.
async fn place(
    dialog: &impl IsA<gtk::Widget>,
    group: &str,
    id: &str,
    mode: wordcraft_gnome::toolbar::Placement,
) {
    let choice = find_widget(dialog, &format!("toolbar-placement-{group}-{id}"))
        .and_downcast::<gtk::DropDown>()
        .unwrap();
    let position = wordcraft_gnome::toolbar::Placement::ALL
        .iter()
        .position(|each| *each == mode);
    choice.set_selected(position.unwrap() as u32);
    settle().await;
    let saved = wordcraft_gnome::preferences::toolbar_placements(group);
    assert!(saved.contains(&(id.to_owned(), mode)), "{group}/{id}");
}
/// Move a tool with the keyboard, from its focused row.
async fn nudge(dialog: &impl IsA<gtk::Widget>, group: &str, id: &str, key: gdk::Key) {
    let row = find_widget(dialog, &format!("toolbar-preference-{group}-{id}")).unwrap();
    let controllers = row.observe_controllers();
    let keys = (0..controllers.n_items())
        .filter_map(|index| {
            controllers
                .item(index)
                .and_downcast::<gtk::EventController>()
        })
        .find(|keys| keys.name().as_deref() == Some("reorder"))
        .unwrap();
    let code: u32 = glib::translate::IntoGlib::into_glib(key);
    let handled: bool =
        keys.emit_by_name("key-pressed", &[&code, &0u32, &gdk::ModifierType::ALT_MASK]);
    assert!(handled);
    settle().await;
}
pub(in crate::gnome) fn test(ui: &Rc<Ui>, window: &ApplicationWindow, app: &Application) {
    let (ui, window, app) = (ui.clone(), window.clone(), app.clone());
    glib::spawn_future_local(async move {
        window.set_default_size(1280, 850);
        opened(
            &ui,
            Session::new(wordcraft_doc::Document::from_text("Alpha Beta")),
            "Toolbar acceptance",
        );
        ui.current
            .borrow_mut()
            .as_mut()
            .unwrap()
            .session
            .run("select.all", &serde_json::json!({"whole":true}))
            .unwrap();
        refresh_selection(&ui);
        settle().await;
        let paragraph = ui.paragraph.borrow().as_ref().unwrap().clone();
        let text = ui.text_tools.borrow().as_ref().unwrap().clone();
        let elements = ui.elements.borrow().as_ref().unwrap().clone();
        alpha42_checks::controls(&ui, &window).await;
        let before = state(&ui);
        let style = format_button(&ui, "style-menu").unwrap();
        assert!(style.has_css_class("raised") && style.has_frame());
        assert!(format_button(&ui, "style-actions").is_none());
        let underline = find_widget(&ui.format_toolbar, "format-quick-underline").unwrap();
        assert!(underline.parent().unwrap().is::<adw::SplitButton>());
        let bold = find_widget(&ui.format_toolbar, "format-quick-bold").unwrap();
        let italic = find_widget(&ui.format_toolbar, "format-quick-italic").unwrap();
        let a = bold.compute_bounds(&ui.format_toolbar).unwrap();
        let b = italic.compute_bounds(&ui.format_toolbar).unwrap();
        assert!(
            b.x() - a.x() - a.width() >= 5.,
            "independent buttons need native spacing"
        );
        if std::env::var_os("LEAF_TOOLBAR_DND").is_some() {
            window.set_title(Some("Leaf Toolbar41"));
            for (name, pop) in [
                ("alignment-options", paragraph.popover.upgrade().unwrap()),
                ("list-options", paragraph.popover.upgrade().unwrap()),
                ("underline-options", text.popover.upgrade().unwrap()),
                ("image", elements.pop.clone()),
            ] {
                let launcher =
                    find_widget(&ui.format_toolbar, &format!("format-quick-{name}")).unwrap();
                let bounds = launcher.compute_bounds(&window).unwrap();
                eprintln!(
                    "TOOLBAR41_TOGGLE {name} {} {}",
                    (bounds.x() + bounds.width() / 2.) as i32,
                    (bounds.y() + bounds.height() / 2.) as i32
                );
                for _ in 0..400 {
                    if pop.is_visible() {
                        break;
                    }
                    glib::timeout_future(std::time::Duration::from_millis(15)).await;
                }
                assert!(pop.is_visible(), "pointer must open {name}");
                assert_eq!(pop.parent().as_ref(), Some(&launcher));
                assert!(
                    !paragraph.stack.is_transition_running()
                        && !text.stack.is_transition_running()
                        && !elements.stack.is_transition_running(),
                    "direct {name} transitions: paragraph={} text={} elements={}",
                    paragraph.stack.is_transition_running(),
                    text.stack.is_transition_running(),
                    elements.stack.is_transition_running()
                );
                eprintln!(
                    "TOOLBAR41_OPEN {name} active={}",
                    launcher
                        .clone()
                        .downcast::<gtk::MenuButton>()
                        .unwrap()
                        .is_active()
                );
                for _ in 0..400 {
                    if !pop.is_visible() {
                        break;
                    }
                    glib::timeout_future(std::time::Duration::from_millis(15)).await;
                }
                assert!(!pop.is_visible(), "second pointer click must close {name}");
                eprintln!("TOOLBAR41_CLOSED {name}");
            }
            assert_eq!(state(&ui), before);
        }
        click(&ui.format_toolbar, "format-quick-alignment-options");
        settle().await;
        assert_eq!(state(&ui), before);
        assert!(!paragraph.header.arrow.is_visible());
        assert_eq!(
            paragraph.popover.upgrade().unwrap().parent().as_ref(),
            find_widget(&ui.format_toolbar, "format-quick-alignment-options").as_ref()
        );
        assert!(
            find_widget(&paragraph.main, "format-row-paragraph-alignment")
                .is_none_or(|row| !row.get_visible())
        );
        paragraph.popover.upgrade().unwrap().popdown();
        click(&ui.format_toolbar, "format-quick-list-options");
        settle().await;
        assert!(!paragraph.header.arrow.is_visible());
        for name in [
            "paragraph-more-bullets",
            "paragraph-more-numbering",
            "paragraph-more-multilevel",
            "paragraph-list-none",
        ] {
            assert!(find_widget(&paragraph.detail, name).unwrap().is_mapped());
        }
        paragraph.page("bullets");
        assert!(paragraph.header.arrow.is_visible());
        paragraph.popover.upgrade().unwrap().popdown();
        click(&ui.format_toolbar, "format-quick-underline-options");
        settle().await;
        assert_eq!(state(&ui), before);
        assert!(!text.header.arrow.is_visible());
        text.popover.upgrade().unwrap().popdown();
        // Opening every eligible picker must be read-only and start at its own root.
        for name in ["image", "table"] {
            click(&ui.format_toolbar, &format!("format-quick-{name}"));
            settle().await;
            assert!(!elements.header.arrow.is_visible());
            assert_eq!(state(&ui), before);
            let insert_name = if name == "image" {
                "picture-insert"
            } else {
                "table-insert"
            };
            let origin = if name == "image" {
                ui.picture.borrow().as_ref().unwrap().pop.clone()
            } else {
                ui.table_popover.borrow().as_ref().unwrap().clone()
            };
            eprintln!(
                "TOOLBAR41_ELEMENT {name} title={} visible={} borrowed={} source_child={}",
                elements.header.label.text(),
                elements.pop.is_visible(),
                elements.body_for(&origin).is_some(),
                origin.child().is_some()
            );
            let insert = find_widget(&elements.pop, insert_name)
                .unwrap_or_else(|| panic!("missing insertion footer for {name}"));
            assert!(insert.is_mapped());
            // Only ancestors inside this popover count, not the toolbar scroller.
            let mut ancestor = insert.parent();
            while let Some(widget) = ancestor {
                if widget == elements.pop.clone().upcast::<gtk::Widget>() {
                    break;
                }
                assert!(
                    !widget.is::<gtk::ScrolledWindow>(),
                    "insertion must be outside the popup's scrolling options"
                );
                ancestor = widget.parent();
            }
            elements.pop.popdown();
            settle().await;
        }
        // Style names cannot move the adjacent controls, including a long custom name.
        let style_group = find_widget(&ui.format_toolbar, "format-style-group").unwrap();
        let normal_width = style_group.width();
        let next = find_widget(&ui.format_toolbar, "format-paragraph-group").unwrap();
        let normal_x = next.compute_bounds(&ui.format_toolbar).unwrap().x();
        for long in [false, true] {
            {
                let mut c = ui.current.borrow_mut();
                let s = &mut c.as_mut().unwrap().session;
                wordcraft_gnome::styles::edit(s,if long {wordcraft_gnome::styles::Edit::Create("An unusually long custom paragraph style name for the width regression".into())} else {wordcraft_gnome::styles::Edit::Apply("Heading1".into())}).unwrap();
            }
            after_content_change(&ui);
            settle().await;
            assert_eq!(style_group.width(), normal_width);
            assert!((next.compute_bounds(&ui.format_toolbar).unwrap().x() - normal_x).abs() < 1.0);
            apply_user_edit(&ui, Edit::Undo);
            settle().await;
        }
        assert_eq!(state(&ui), before);
        // All three native preference groups support keyboard reordering and switches.
        let dialog = show_preferences(&window);
        dialog.set_visible_page_name("toolbar");
        settle().await;
        if std::env::var_os("LEAF_TOOLBAR_DND").is_some() {
            window.set_title(Some("Leaf Toolbar41"));
            // Text now precedes Paragraph. Bring the real row into the native
            // preferences viewport before asking XTest to drag its handle.
            find_widget(&dialog, "toolbar-preference-paragraph-list")
                .unwrap()
                .grab_focus();
            settle().await;
            let source = find_widget(&dialog, "toolbar-drag-paragraph-list")
                .unwrap()
                .compute_bounds(&window)
                .unwrap();
            let target = find_widget(&dialog, "toolbar-preference-paragraph-alignment")
                .unwrap()
                .compute_bounds(&window)
                .unwrap();
            eprintln!(
                "TOOLBAR41_DRAG {} {} {} {}",
                (source.x() + source.width() / 2.) as i32,
                (source.y() + source.height() / 2.) as i32,
                (target.x() + target.width() / 2.) as i32,
                (target.y() + target.height() / 2.) as i32
            );
            for _ in 0..500 {
                if wordcraft_gnome::preferences::toolbar("paragraph")[0].0 == "list" {
                    break;
                }
                glib::timeout_future(std::time::Duration::from_millis(15)).await;
            }
            assert_eq!(
                wordcraft_gnome::preferences::toolbar("paragraph")[0].0,
                "list",
                "real pointer drag must persist the new order"
            );
            nudge(&dialog, "paragraph", "list", gdk::Key::Down).await;
            assert_eq!(
                wordcraft_gnome::preferences::toolbar("paragraph")[0].0,
                "alignment"
            );
            eprintln!("TOOLBAR41_DRAG_OK real-pointer=true saved=true keyboard-restore=true");
        }
        for (group, id) in [
            ("paragraph", "list"),
            ("text", "italic"),
            ("elements", "table"),
        ] {
            nudge(&dialog, group, id, gdk::Key::Up).await;
            assert_eq!(wordcraft_gnome::preferences::toolbar(group)[0].0, id);
        }
        place(&dialog, "elements", "image", Placement::More).await;
        assert!(
            !find_widget(&ui.format_toolbar, "format-quick-image")
                .unwrap()
                .is_visible()
        );
        assert!(
            find_widget(&window, "more-tool-elements-image").is_some(),
            "it moves to the options of its section"
        );
        place(&dialog, "elements", "image", Placement::Always).await;
        assert!(
            find_widget(&ui.format_toolbar, "format-quick-image")
                .unwrap()
                .is_visible()
        );
        let table = find_widget(&ui.format_toolbar, "format-quick-table").unwrap();
        let image = find_widget(&ui.format_toolbar, "format-quick-image").unwrap();
        settle().await;
        assert!(
            table.compute_bounds(&ui.format_toolbar).unwrap().x()
                < image.compute_bounds(&ui.format_toolbar).unwrap().x()
        );
        place(&dialog, "text", "ink", Placement::Always).await;
        dialog.close();
        settle().await;
        let color_before = state(&ui);
        click(&ui.format_toolbar, "format-quick-ink-options");
        settle().await;
        assert!(!text.header.arrow.is_visible());
        assert_eq!(
            state(&ui),
            color_before,
            "opening a color picker cannot create an undo step"
        );
        assert!(find_widget(&ui.format_toolbar, "format-quick-ink-swatch").is_some());
        text.popover.upgrade().unwrap().popdown();
        settle().await;
        let saved = wordcraft_gnome::preferences::toolbar("elements");
        window.set_default_size(420, 850);
        settle().await;
        assert!(!table.is_mapped());
        // An element that does not fit is listed with the others.
        ui.quick_tools.borrow().as_ref().unwrap().root();
        settle().await;
        assert!(
            find_widget(&window, "overflow-tool-elements-table")
                .unwrap()
                .is_mapped()
        );
        assert_eq!(wordcraft_gnome::preferences::toolbar("elements"), saved);
        format_bar::open_group(&ui, "paragraph", None);
        settle().await;
        // A tool in overflow opens directly from the common root.
        ui.quick_tools.borrow().as_ref().unwrap().root();
        settle().await;
        click(&window, "overflow-tool-paragraph-spacing");
        settle().await;
        // From the menu, Back returns to it.
        assert!(paragraph.header.arrow.is_visible());
        format_dock::dismiss(&paragraph.popover.upgrade().unwrap());
        format_bar::open_group(&ui, "paragraph", None);
        settle().await;
        assert!(paragraph.header.arrow.is_visible());
        paragraph.header.button.emit_clicked();
        settle().await;
        assert!(
            find_widget(&window, "overflow-more-text")
                .unwrap()
                .is_mapped()
        );
        format_dock::dismiss(&paragraph.popover.upgrade().unwrap());
        window.set_default_size(1280, 850);
        settle().await;
        assert!(table.is_mapped() && image.is_mapped());
        assert_eq!(wordcraft_gnome::preferences::toolbar("elements"), saved);
        assert_eq!(state(&ui), before);
        // Leave every switch off: each command remains reachable once in overflow.
        for group in ["paragraph", "text", "elements"] {
            let off = wordcraft_gnome::preferences::toolbar(group)
                .into_iter()
                .map(|(id, _)| (id, false))
                .collect::<Vec<_>>();
            wordcraft_gnome::preferences::set_toolbar(group, &off).unwrap();
        }
        ui.quick_tools.borrow().as_ref().unwrap().layout();
        for group in ["paragraph", "text", "elements"] {
            for tool in wordcraft_gnome::toolbar::tools(group) {
                assert!(
                    !find_widget(&ui.format_toolbar, &format!("format-quick-{}", tool.id))
                        .unwrap()
                        .is_visible()
                );
            }
        }
        wordcraft_gnome::preferences::set_toolbar("elements", &saved).unwrap();
        ui.quick_tools.borrow().as_ref().unwrap().layout();
        // Start must use the same allocated width for long two-line template names.
        let folder = std::env::temp_dir().join(format!("leaf-start232-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let template = wordcraft_engine::io::save_bytes(
            "template.docx",
            &wordcraft_doc::Document::from_text("Template preview"),
        )
        .unwrap();
        for name in [
            "A two line personal template name",
            "A very long personal template name which must use two full lines before an ellipsis because it cannot possibly fit inside this sidebar",
        ] {
            std::fs::write(folder.join(format!("{name}.docx")), &template).unwrap();
        }
        wordcraft_gnome::preferences::set_template_folder(&folder).unwrap();
        // The controls above left the sidebar hidden, and new tabs remember it.
        wordcraft_gnome::preferences::set_sidebar_shown(true).unwrap();
        let host = ui.host.upgrade().unwrap();
        blank_tab(&app, &host);
        let blank = selected_ui(&host).unwrap();
        for _ in 0..500 {
            if find_widget(&blank.template_slot, "personal-template").is_some() {
                break;
            }
            glib::timeout_future(std::time::Duration::from_millis(10)).await;
        }
        settle().await;
        let sidebar_width = blank.sidebar.sidebar().unwrap().width();
        let page_x = blank.current.borrow().as_ref().unwrap().page_frames[0]
            .compute_bounds(&window)
            .unwrap()
            .x();
        let button = find_widget(&blank.template_slot, "personal-template")
            .unwrap()
            .downcast::<gtk::Button>()
            .unwrap();
        assert!(
            button.is_mapped(),
            "Start templates must be rendered, not merely present in a hidden widget tree"
        );
        assert_eq!(
            blank.sidebar_pages.visible_child_name().as_deref(),
            Some("start")
        );
        assert!(
            find_widget(&blank.template_slot, "start-recovery-document").is_none(),
            "live work must not be offered for recovery or discard"
        );
        let content = button.child().unwrap();
        let title = content
            .last_child()
            .unwrap()
            .downcast::<gtk::Label>()
            .unwrap();
        assert_eq!(title.lines(), 2);
        assert_eq!(
            title.layout().line_count(),
            2,
            "the template name must actually use two lines"
        );
        assert!(blank.start_footer.is_mapped());
        assert!(!blank.sidebar_selector.is_mapped());
        let footer_y = blank.start_footer.compute_bounds(&window).unwrap().y();
        let window_before = (window.width(), window.height(), blank.sidebar.height());
        let footer_stack_before = blank.sidebar_footer.compute_bounds(&window).unwrap();
        let footer_child_before = blank.start_footer.compute_bounds(&window).unwrap();
        let preview = content.first_child().unwrap();
        assert!((168..=170).contains(&preview.width()));
        // Every card, whichever comes first: files written at once have no order of their own.
        let mut card = button.parent().unwrap().first_child();
        let mut cards = 0;
        while let Some(next) = card {
            let paper = find_widget(&next, "template-preview").unwrap();
            assert!(
                (168..=170).contains(&paper.width()),
                "a title widened its page to {}",
                paper.width()
            );
            cards += 1;
            card = next.next_sibling();
        }
        assert_eq!(cards, 2);
        assert!(preview.height() >= 210);
        // With their border, which the width of a widget leaves out.
        let outside = |widget: &gtk::Widget| widget.compute_bounds(widget).unwrap().width() as i32;
        let preview = outside(&preview);
        apply_user_edit(&blank, Edit::Insert("x".into()));
        settle().await;
        assert_eq!(blank.sidebar.sidebar().unwrap().width(), sidebar_width);
        assert!(blank.sidebar_selector.is_mapped());
        // A busy machine can still be laying out the first thumbnail.
        let thumbnail = || outside(blank.current.borrow().as_ref().unwrap().thumbs[0].upcast_ref());
        for _ in 0..50 {
            if thumbnail() > 0 {
                break;
            }
            glib::timeout_future(std::time::Duration::from_millis(100)).await;
        }
        let thumbnail = thumbnail();
        assert!(
            thumbnail > 0 && (thumbnail - preview).abs() <= 2,
            "the first page is {thumbnail} wide and its template {preview}"
        );
        assert!(
            (blank.sidebar_selector.compute_bounds(&window).unwrap().y() - footer_y).abs() < 1.,
            "footer moved: Start={footer_child_before:?}, stack={footer_stack_before:?}, Navigation={:?}, stack-after={:?}, start-after={:?} visible={}/{} window-before={window_before:?} window-after={:?}",
            blank.sidebar_selector.compute_bounds(&window),
            blank.sidebar_footer.compute_bounds(&window),
            blank.start_footer.compute_bounds(&window),
            blank.start_footer.get_visible(),
            blank.sidebar_selector.get_visible(),
            (window.width(), window.height(), blank.sidebar.height())
        );

        assert!(
            (blank.current.borrow().as_ref().unwrap().page_frames[0]
                .compute_bounds(&window)
                .unwrap()
                .x()
                - page_x)
                .abs()
                < 1.0
        );
        apply_user_edit(&blank, Edit::Backspace);
        settle().await;
        assert_eq!(blank.sidebar.sidebar().unwrap().width(), sidebar_width);
        assert!(
            (blank.current.borrow().as_ref().unwrap().page_frames[0]
                .compute_bounds(&window)
                .unwrap()
                .x()
                - page_x)
                .abs()
                < 1.0
        );
        let preview = find_widget(&blank.template_slot, "template-preview").unwrap();
        let preview_y = preview.compute_bounds(&window).unwrap().y();
        let reference = find_widget(&window, "document-primary-header")
            .unwrap()
            .compute_bounds(&window)
            .unwrap();
        let page_y = reference.y() + reference.height() + viewer_layout::PAGE_GAP as f32;
        assert!(
            (preview_y - page_y).abs() < 2.,
            "Start preview and single-document page origin: {preview_y}/{page_y}"
        );
        std::fs::remove_dir_all(folder).unwrap();
        // Leave all three placements represented for the separate cold launch.
        let mut modes = wordcraft_gnome::preferences::toolbar_placements("elements");
        modes.iter_mut().find(|(id, _)| id == "table").unwrap().1 =
            wordcraft_gnome::toolbar::Placement::IfRoom;
        modes.iter_mut().find(|(id, _)| id == "image").unwrap().1 =
            wordcraft_gnome::toolbar::Placement::Always;
        wordcraft_gnome::preferences::set_toolbar_placements("elements", &modes).unwrap();
        // Keep a real application window alive while the tested last workspace
        // closes, so GTK versions cannot end the loop before final assertions.
        let keeper = ApplicationWindow::builder()
            .application(&app)
            .title("Leaf close verification")
            .default_width(180)
            .default_height(100)
            .build();
        keeper.present();
        alpha42_checks::closing(&ui, &blank, &window, &app).await;
        eprintln!(
            "TOOLBAR41_UI_OK direct=true overflow=true options-read-only=true insertion-fixed=true preferences=true keyboard-reorder=true saved-resize=true"
        );
        keeper.close();
        app.quit();
    });
}

pub(in crate::gnome) fn reopen(ui: &Rc<Ui>, app: &Application) {
    for (group, first) in [
        ("paragraph", "list"),
        ("text", "italic"),
        ("elements", "table"),
    ] {
        assert_eq!(wordcraft_gnome::preferences::toolbar(group)[0].0, first);
    }
    assert!(
        wordcraft_gnome::preferences::toolbar("paragraph")
            .iter()
            .all(|(_, on)| !on)
    );
    assert!(
        wordcraft_gnome::preferences::toolbar("text")
            .iter()
            .all(|(_, on)| !on)
    );
    let elements = wordcraft_gnome::preferences::toolbar("elements");
    assert!(elements.iter().find(|(id, _)| id == "image").unwrap().1);
    assert!(
        find_widget(&ui.format_toolbar, "format-quick-table")
            .unwrap()
            .is_visible()
    );
    let modes = wordcraft_gnome::preferences::toolbar_placements("elements");
    assert_eq!(
        modes.iter().find(|(id, _)| id == "table").unwrap().1,
        wordcraft_gnome::toolbar::Placement::IfRoom
    );
    assert_eq!(
        modes.iter().find(|(id, _)| id == "image").unwrap().1,
        wordcraft_gnome::toolbar::Placement::Always
    );
    assert_eq!(
        modes.iter().find(|(id, _)| id == "toc").unwrap().1,
        wordcraft_gnome::toolbar::Placement::More
    );
    eprintln!("TOOLBAR41_REOPEN_OK groups=3 order=true placements=3");
    app.quit();
}
