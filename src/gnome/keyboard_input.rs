//! Native keyboard shortcuts and scroll-controller dispatch.
use super::*;

/// The Latin key at the pressed position while a Hebrew, Cyrillic, Greek or
/// similar layout is active. GTK does this for its own accelerators only.
pub(super) fn latin_key(
    controller: &gtk::EventControllerKey,
    keycode: u32,
    modifiers: gdk::ModifierType,
) -> Option<gdk::Key> {
    use wordcraft_gnome::shortcut_keys::{KeyMeaning, latin_character};
    if !modifiers.intersects(gdk::ModifierType::CONTROL_MASK | gdk::ModifierType::ALT_MASK) {
        return None;
    }
    let display = controller.widget()?.display();
    if cfg!(target_os = "macos") && modifiers.contains(gdk::ModifierType::ALT_MASK) {
        // Option types another character, as if it were another layout.
        let level = i32::from(modifiers.contains(gdk::ModifierType::SHIFT_MASK));
        return display
            .map_keycode(keycode)?
            .iter()
            .find(|(key, _)| key.group() == 0 && key.level() == level)
            .map(|(_, value)| *value);
    }
    let latin_layouts: Vec<_> = display
        .map_keyval(gdk::Key::s)
        .unwrap_or_default()
        .iter()
        .filter(|key| key.level() == 0)
        .map(|key| key.group())
        .collect();
    let meanings: Vec<_> = display
        .map_keycode(keycode)
        .unwrap_or_default()
        .iter()
        .filter_map(|(key, value)| {
            Some(KeyMeaning {
                layout: key.group(),
                level: key.level(),
                character: value.to_unicode()?,
            })
        })
        .collect();
    latin_character(
        controller.group() as i32,
        &latin_layouts,
        &meanings,
        keycode,
        modifiers.contains(gdk::ModifierType::SHIFT_MASK),
    )
    .map(|c| unsafe { glib::translate::from_glib(gdk::unicode_to_keyval(c as u32)) })
}

/// Run a menu shortcut that GTK cannot match in the active layout.
fn activate_accelerator(
    app: &Application,
    window: &ApplicationWindow,
    key: gdk::Key,
    modifiers: gdk::ModifierType,
) -> bool {
    let mut modifiers = modifiers & gtk::accelerator_get_default_mod_mask();
    if !key.to_unicode().is_some_and(char::is_alphabetic) {
        // Shift already chose the symbol, as in Ctrl+?.
        modifiers.remove(gdk::ModifierType::SHIFT_MASK);
    }
    let accel = gtk::accelerator_name(key.to_lower(), modifiers);
    app.actions_for_accel(&keys::accel(&accel))
        .iter()
        .any(|action| {
            action
                .strip_prefix("win.")
                .and_then(|name| window.lookup_action(name))
                .is_some_and(|action| {
                    action.activate(None);
                    true
                })
        })
}

/// The input method of GTK in a Mac keeps the shortcuts that the system doesn't know, such as
/// Command+Option+1, and nobody else sees them. So it only gets what may be text.
fn commands_before_input_method(
    ui: &Rc<Ui>,
    window: &ApplicationWindow,
    controller: &gtk::EventControllerKey,
) {
    let first = gtk::EventControllerKey::new();
    first.set_propagation_phase(gtk::PropagationPhase::Capture);
    let ui = Rc::downgrade(ui);
    let controller = controller.downgrade();
    first.connect_key_pressed(move |_, _, _, modifiers| {
        if let (Some(ui), Some(controller)) = (ui.upgrade(), controller.upgrade()) {
            if ui.document_box.has_focus() {
                // While a word is being composed, Control belongs to the input method.
                let composing = !ui.input_context.preedit_string().0.is_empty();
                let command = modifiers.contains(gdk::ModifierType::META_MASK)
                    || (modifiers.contains(gdk::ModifierType::CONTROL_MASK) && !composing);
                let input = (!command).then_some(&ui.input_context);
                if controller.im_context().is_some() == command {
                    controller.set_im_context(input);
                }
            }
        }
        glib::Propagation::Proceed
    });
    window.add_controller(first);
}

pub(super) fn install_keyboard_input(
    ui: &Rc<Ui>,
    window: &ApplicationWindow,
    host: &Rc<Workspace>,
    app: &Application,
    open_button: &gtk::Button,
) {
    {
        let ui = ui.clone();
        let open_button = open_button.clone();
        let save_parent = window.clone();
        let key_host = host.clone();
        let key_app = app.clone();
        let controller = gtk::EventControllerKey::new();
        // Handle editor keys before ScrolledWindow's Home/End bindings consume
        // them. Focus guards below leave native entry navigation to GTK.
        controller.set_propagation_phase(gtk::PropagationPhase::Capture);
        // GTK supplies dead-key composition, accents and input methods.
        // Committed text enters WordCraft; ordinary shortcuts remain in
        // the key controller instead of being converted into characters.
        // The tab owns the context even while it is detached from the controller.
        // Weak focus callbacks must not be its only owner between focus changes.
        let weak = Rc::downgrade(&ui);
        ui.document_box.connect_has_focus_notify(move |_| {
            if let Some(ui) = weak.upgrade() {
                restart_caret(&ui);
                if let Some(d) = ui.current.borrow().as_ref() {
                    for area in &d.selection_areas {
                        area.queue_draw();
                    }
                }
            }
        });
        let weak = Rc::downgrade(&ui);
        window.connect_is_active_notify(move |_| {
            if let Some(ui) = weak.upgrade() {
                restart_caret(&ui);
                if let Some(d) = ui.current.borrow().as_ref() {
                    for area in &d.selection_areas {
                        area.queue_draw();
                    }
                }
            }
        });
        let input = ui.input_context.clone();
        input.set_client_widget(Some(&ui.document_box));
        // Attach the canvas IM only while the canvas owns keyboard focus.
        {
            let ui = ui.clone();
            input.connect_commit(glib::clone!(
                #[weak]
                ui,
                move |_, text| {
                    if text == " " && ui.document_box.has_focus() && forms::press_here(&ui) {
                        return;
                    }
                    if ui.document_box.has_focus() && !text.is_empty() {
                        apply_user_edit(&ui, Edit::Insert(text.to_owned()));
                    }
                }
            ));
        }
        {
            let input = input.clone();
            let controller = controller.downgrade();
            ui.document_box.connect_notify_local(
                Some("has-focus"),
                glib::clone!(
                    #[weak]
                    input,
                    move |widget, _| {
                        if let Some(controller) = controller.upgrade() {
                            if widget.has_focus() {
                                controller.set_im_context(Some(&input));
                                input.focus_in();
                            } else {
                                input.focus_out();
                                controller.set_im_context(None::<&gtk::IMContext>);
                            }
                        }
                    }
                ),
            );
        }
        let key_target = ui.sidebar.clone();
        if cfg!(target_os = "macos") {
            commands_before_input_method(&ui, window, &controller);
        }
        controller.connect_key_pressed(glib::clone!(
            #[weak]
            ui,
            #[weak]
            key_host,
            #[weak]
            key_app,
            #[weak]
            save_parent,
            #[weak]
            open_button,
            #[upgrade_or]
            glib::Propagation::Proceed,
            move |controller, key, keycode, modifiers| {
                // Adaptive dialogs share this root window. Their entries and
                // shortcuts own input until libadwaita closes the modal surface.
                if save_parent.visible_dialog().is_some() {
                    return glib::Propagation::Proceed;
                }
                let translated = latin_key(controller, keycode, keys::state(key, modifiers));
                let key = translated.unwrap_or(key);
                let pressed = (key, modifiers);
                let (key, modifiers) = keys::editing(key, modifiers);
                if key == gdk::Key::Escape
                    && ui.document_box.has_focus()
                    && format_painter::cancel(&ui)
                {
                    return glib::Propagation::Stop;
                }
                let shift = modifiers.contains(gdk::ModifierType::SHIFT_MASK);
                let control = modifiers.contains(gdk::ModifierType::CONTROL_MASK);
                if key == gdk::Key::Escape
                    && (picture_drag_cancel(&ui) || table_pointer_cancel(&ui))
                {
                    return glib::Propagation::Stop;
                }
                if key == gdk::Key::F3
                    && shift
                    && !control
                    && !modifiers.contains(gdk::ModifierType::ALT_MASK)
                {
                    // In the text it changes the case, but never of the match just found.
                    let search = ui.search.borrow().clone();
                    let searching = !ui.document_box.has_focus();
                    if let Some(search) = search.filter(|search| searching || search.at_match()) {
                        search.step(false);
                        return glib::Propagation::Stop;
                    }
                }
                if ui.document_box.has_focus() {
                    restart_caret(&ui);
                    if forms::key(&ui, pressed.0, pressed.1) {
                        return glib::Propagation::Stop;
                    }
                    if modifiers.contains(gdk::ModifierType::ALT_MASK) && key == gdk::Key::equal {
                        if let Some(host) = ui.host.upgrade() {
                            show_equation(&ui, &host.window);
                        }
                        return glib::Propagation::Stop;
                    }
                    if modifiers.contains(gdk::ModifierType::ALT_MASK) && key == gdk::Key::Return {
                        if let Some(h) = ui.host.upgrade() {
                            h.window
                                .lookup_action("follow-note")
                                .unwrap()
                                .activate(None);
                        }
                        return glib::Propagation::Stop;
                    }
                    if control
                        && !shift
                        && !modifiers.contains(gdk::ModifierType::ALT_MASK)
                        && matches!(key, gdk::Key::k | gdk::Key::K)
                    {
                        show_link(&ui);
                        return glib::Propagation::Stop;
                    }
                    if control && shift && key == gdk::Key::F5 {
                        show_annotation_dialog(&ui, AnnotationEdit::Bookmark);
                        return glib::Propagation::Stop;
                    }
                    if control
                        && modifiers.contains(gdk::ModifierType::ALT_MASK)
                        && matches!(key, gdk::Key::m | gdk::Key::M)
                    {
                        compose_comment(&ui);
                        return glib::Propagation::Stop;
                    }
                    if control
                        && modifiers.contains(gdk::ModifierType::ALT_MASK)
                        && matches!(key, gdk::Key::a | gdk::Key::A)
                        && assistant::available(&ui)
                    {
                        assistant::ask(&ui);
                        return glib::Propagation::Stop;
                    }
                    if key == gdk::Key::Escape
                        && ui
                            .current
                            .borrow()
                            .as_ref()
                            .is_some_and(|d| d.session.in_header_footer())
                    {
                        header_change(&ui, header_footer::close);
                        return glib::Propagation::Stop;
                    }
                    if key == gdk::Key::Menu || (shift && key == gdk::Key::F10) {
                        let y = document_scroll_y(&ui).max(0.) as i32 + 40;
                        show_table_context_at(&ui, &save_parent, 60, y);
                        return glib::Propagation::Stop;
                    }
                    if (key == gdk::Key::Tab || key == gdk::Key::ISO_Left_Tab)
                        && !control
                        && !modifiers.contains(gdk::ModifierType::ALT_MASK)
                    {
                        let inside = ui
                            .current
                            .borrow()
                            .as_ref()
                            .is_some_and(|d| wordcraft_gnome::tables::in_table(&d.session));
                        if inside {
                            table_navigate(&ui, shift || key == gdk::Key::ISO_Left_Tab, control);
                            return glib::Propagation::Stop;
                        }
                        // F6 leaves the document. A selected picture keeps Tab for that too:
                        // typing a tab would replace it.
                        let picture = ui.current.borrow().as_ref().is_some_and(|d| {
                            wordcraft_gnome::drawings::selected(&d.session).is_some()
                        });
                        if !picture {
                            let back = shift || key == gdk::Key::ISO_Left_Tab;
                            apply_user_edit(&ui, if back { Edit::BackTab } else { Edit::Tab });
                            return glib::Propagation::Stop;
                        }
                    }
                    // Commands which change the document are resolved by
                    // WordCraft, including replacement of selected text.
                    if !control && !modifiers.contains(gdk::ModifierType::ALT_MASK) {
                        let change = match key {
                            gdk::Key::Return | gdk::Key::KP_Enter => Some(if shift {
                                Edit::LineBreak
                            } else {
                                Edit::Paragraph
                            }),
                            gdk::Key::BackSpace => Some(Edit::Backspace),
                            gdk::Key::Delete | gdk::Key::KP_Delete => Some(Edit::Delete),
                            _ => None,
                        };
                        if let Some(edit) = change {
                            apply_user_edit(&ui, edit);
                            return glib::Propagation::Stop;
                        }
                    }
                    if control && !shift && !modifiers.contains(gdk::ModifierType::ALT_MASK) {
                        let change = match key {
                            gdk::Key::BackSpace => Some(Edit::DeleteWordBack),
                            gdk::Key::Delete | gdk::Key::KP_Delete => Some(Edit::DeleteWordForward),
                            _ => None,
                        };
                        if let Some(edit) = change {
                            apply_user_edit(&ui, edit);
                            return glib::Propagation::Stop;
                        }
                        if matches!(key, gdk::Key::Return | gdk::Key::KP_Enter) {
                            insert_break(&ui, "page");
                            return glib::Propagation::Stop;
                        }
                    }
                    let alt = modifiers.contains(gdk::ModifierType::ALT_MASK);
                    if shift && alt && !control {
                        let change = match key {
                            gdk::Key::Up | gdk::Key::KP_Up => Some(Edit::MoveParagraphUp),
                            gdk::Key::Down | gdk::Key::KP_Down => Some(Edit::MoveParagraphDown),
                            _ => None,
                        };
                        if let Some(edit) = change {
                            apply_user_edit(&ui, edit);
                            return glib::Propagation::Stop;
                        }
                    }
                    if control && shift && !alt && key == gdk::Key::space {
                        apply_user_edit(&ui, Edit::NonBreakingSpace);
                        return glib::Propagation::Stop;
                    }
                    if shift && !control && !alt && key == gdk::Key::F3 {
                        apply_user_format(&ui, Format::NextCase);
                        return glib::Propagation::Stop;
                    }
                    // Ctrl+Page Up and Ctrl+Page Down switch tabs.
                    if !control && !alt {
                        let down = match key {
                            gdk::Key::Page_Up | gdk::Key::KP_Page_Up => Some(false),
                            gdk::Key::Page_Down | gdk::Key::KP_Page_Down => Some(true),
                            _ => None,
                        };
                        if let Some(down) = down {
                            page_command(&ui, down, shift);
                            return glib::Propagation::Stop;
                        }
                    }
                    let movement = match key {
                        gdk::Key::Left => Some(if control { "wordLeft" } else { "left" }),
                        gdk::Key::Right => Some(if control { "wordRight" } else { "right" }),
                        gdk::Key::Up => Some(if control { "paragraphUp" } else { "up" }),
                        gdk::Key::Down => Some(if control { "paragraphDown" } else { "down" }),
                        gdk::Key::Home => Some(if control { "docStart" } else { "home" }),
                        gdk::Key::End => Some(if control { "docEnd" } else { "end" }),
                        _ => None,
                    };
                    if let Some(action) = movement {
                        selected_command(&ui, action, shift);
                        return glib::Propagation::Stop;
                    }
                }
                if key == gdk::Key::F9 {
                    ui.sidebar_button.set_active(!ui.sidebar_button.is_active());
                    return glib::Propagation::Stop;
                }
                if !modifiers.contains(gdk::ModifierType::CONTROL_MASK) {
                    return glib::Propagation::Proceed;
                }
                if key == gdk::Key::n || key == gdk::Key::N {
                    if shift {
                        make_window(
                            &key_app, false, false, false, false, false, false, false, None,
                        );
                    } else {
                        blank_tab(&key_app, &key_host);
                    }
                    return glib::Propagation::Stop;
                }
                if key == gdk::Key::t || key == gdk::Key::T {
                    if shift {
                        gtk::prelude::ActionGroupExt::activate_action(
                            &key_host.window,
                            "reopen-tab",
                            None,
                        );
                    } else {
                        blank_tab(&key_app, &key_host);
                    }
                    return glib::Propagation::Stop;
                }
                if shift && (key == gdk::Key::o || key == gdk::Key::O) {
                    key_host.overview.set_open(true);
                    return glib::Propagation::Stop;
                }
                if key == gdk::Key::w || key == gdk::Key::W {
                    if let Some(page) = key_host.tabs.selected_page() {
                        key_host.tabs.close_page(&page);
                    }
                    return glib::Propagation::Stop;
                }
                if key == gdk::Key::f
                    || key == gdk::Key::F
                    || key == gdk::Key::h
                    || key == gdk::Key::H
                {
                    show_search(&ui, &save_parent, key == gdk::Key::h || key == gdk::Key::H);
                    return glib::Propagation::Stop;
                }
                if key == gdk::Key::s || key == gdk::Key::S {
                    save_document(&ui, &save_parent, shift, Box::new(|| {}));
                    return glib::Propagation::Stop;
                }
                if key == gdk::Key::o || key == gdk::Key::O {
                    open_button.emit_clicked();
                    return glib::Propagation::Stop;
                }
                if ui.document_box.has_focus() {
                    let alt = modifiers.contains(gdk::ModifierType::ALT_MASK);
                    let dash = match key {
                        gdk::Key::minus | gdk::Key::KP_Subtract if shift => Some("–"),
                        gdk::Key::minus | gdk::Key::KP_Subtract => Some("—"),
                        gdk::Key::underscore => Some("–"),
                        _ => None,
                    };
                    if let Some(dash) = dash.filter(|_| alt) {
                        apply_user_edit(&ui, Edit::Symbol(dash.into()));
                        return glib::Propagation::Stop;
                    }
                    let format_shortcut = if alt {
                        match key {
                            gdk::Key::_1 | gdk::Key::KP_1 => Some(Format::Heading1),
                            gdk::Key::_2 | gdk::Key::KP_2 => Some(Format::Heading2),
                            gdk::Key::_3 | gdk::Key::KP_3 => Some(Format::Heading3),
                            gdk::Key::_4 | gdk::Key::KP_4 => Some(Format::Heading4),
                            gdk::Key::_5 | gdk::Key::KP_5 => Some(Format::Heading5),
                            gdk::Key::_6 | gdk::Key::KP_6 => Some(Format::Heading6),
                            _ => None,
                        }
                    } else if shift {
                        match key {
                            gdk::Key::n | gdk::Key::N => Some(Format::Normal),
                            gdk::Key::m | gdk::Key::M => Some(Format::Outdent),
                            gdk::Key::l | gdk::Key::L => Some(Format::Bullets),
                            gdk::Key::k | gdk::Key::K => Some(Format::Numbering),
                            gdk::Key::x | gdk::Key::X => Some(Format::Strikethrough),
                            gdk::Key::b | gdk::Key::B => Some(Format::Subscript),
                            gdk::Key::p | gdk::Key::P => Some(Format::Superscript),
                            _ => None,
                        }
                    } else {
                        match key {
                            gdk::Key::b | gdk::Key::B => Some(Format::Bold),
                            gdk::Key::i | gdk::Key::I => Some(Format::Italic),
                            gdk::Key::u | gdk::Key::U => Some(Format::Underline),
                            gdk::Key::l | gdk::Key::L => Some(Format::AlignLeft),
                            gdk::Key::e | gdk::Key::E => Some(Format::AlignCenter),
                            gdk::Key::r | gdk::Key::R => Some(Format::AlignRight),
                            gdk::Key::j | gdk::Key::J => Some(Format::Justify),
                            gdk::Key::m | gdk::Key::M => Some(Format::Indent),
                            gdk::Key::_1 | gdk::Key::KP_1 => Some(Format::SingleSpacing),
                            gdk::Key::_2 | gdk::Key::KP_2 => Some(Format::DoubleSpacing),
                            gdk::Key::_5 | gdk::Key::KP_5 => Some(Format::OneAndHalfSpacing),
                            _ => None,
                        }
                    };
                    if let Some(action) = format_shortcut {
                        apply_user_format(&ui, action);
                        return glib::Propagation::Stop;
                    }
                    if key == gdk::Key::z || key == gdk::Key::Z {
                        apply_user_edit(&ui, if shift { Edit::Redo } else { Edit::Undo });
                        return glib::Propagation::Stop;
                    }
                    if key == gdk::Key::y || key == gdk::Key::Y {
                        apply_user_edit(&ui, Edit::Redo);
                        return glib::Propagation::Stop;
                    }
                    if key == gdk::Key::v || key == gdk::Key::V {
                        if shift {
                            clipboard::paste_plain(&ui)
                        } else {
                            context_paste(&ui)
                        };
                        return glib::Propagation::Stop;
                    }
                    if key == gdk::Key::x || key == gdk::Key::X {
                        let has_selected = ui
                            .current
                            .borrow()
                            .as_ref()
                            .is_some_and(|doc| !doc.session.sel.is_collapsed());
                        if has_selected {
                            if context_copy(&ui) {
                                apply_user_edit(&ui, Edit::Delete);
                            }
                        }
                        return glib::Propagation::Stop;
                    }
                    if key == gdk::Key::c || key == gdk::Key::C {
                        if shift {
                            format_painter::start(&ui, false);
                        } else {
                            copy_selection(&ui);
                        }
                        return glib::Propagation::Stop;
                    }
                    if key == gdk::Key::a || key == gdk::Key::A {
                        let action = if shift { "deselect" } else { "select-all" };
                        selected_command(&ui, action, false);
                        return glib::Propagation::Stop;
                    }
                }
                match key {
                    gdk::Key::plus | gdk::Key::equal | gdk::Key::KP_Add => zoom_step(&ui, true),
                    gdk::Key::minus | gdk::Key::KP_Subtract => zoom_step(&ui, false),
                    gdk::Key::_0 | gdk::Key::KP_0 => {
                        view_modes::choose(&ui, viewer_layout::Fit::Width);
                    }
                    _ if translated.is_some()
                        && activate_accelerator(&key_app, &save_parent, key, modifiers) => {}
                    _ => return glib::Propagation::Proceed,
                }
                glib::Propagation::Stop
            }
        ));
        key_target.add_controller(controller);
    }
    {
        let ui = ui.clone();
        let scroll = ui.scroll.clone();
        let controller = gtk::EventControllerScroll::new(gtk::EventControllerScrollFlags::VERTICAL);
        controller.connect_scroll(glib::clone!(
            #[weak]
            ui,
            #[upgrade_or]
            glib::Propagation::Proceed,
            move |ctrl, _, dy| {
                if ctrl.current_event_state().contains(keys::COMMAND) {
                    zoom_step(&ui, dy < 0.0);
                    glib::Propagation::Stop
                } else {
                    glib::Propagation::Proceed
                }
            }
        ));
        scroll.add_controller(controller);
    }
}
