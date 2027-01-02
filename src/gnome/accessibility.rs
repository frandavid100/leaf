use super::*;

// Native controls expose their purpose independently of tooltip timing/icons.
pub(super) fn accessible_name(widget: &impl IsA<gtk::Accessible>, name: &str) {
    // A button's label wins over this name. AdwSplitButton also names its main button after the
    // one that opens the menu: Undo was read as "Undo History".
    widget.reset_relation(gtk::AccessibleRelation::LabelledBy);
    widget.update_property(&[gtk::accessible::Property::Label(name)]);
}
/// Say something a screen reader can't know by itself.
pub(super) fn announce(widget: &impl IsA<gtk::Accessible>, news: &str) {
    // GTK's contexts for tests have no way to announce, and it calls it without looking.
    // There may be no context at all, which the binding doesn't expect.
    use glib::translate::{FromGlibPtrFull, ToGlibPtr};
    let context: Option<gtk::ATContext> = unsafe {
        Option::from_glib_full(gtk::ffi::gtk_accessible_get_at_context(
            widget.as_ref().to_glib_none().0,
        ))
    };
    // AccessKit is for Windows and macOS: packaging/gtk-accesskit.patch makes it announce.
    let readers = ["GtkAtSpiContext", "GtkAccessKitContext"];
    if context.is_some_and(|c| readers.contains(&c.type_().name())) {
        widget.announce(news, gtk::AccessibleAnnouncementPriority::Medium);
    }
}
/// Rows with a number are marked as decoration in libadwaita, so Orca passed over them and even
/// lost the title of their dialog. The role belongs to the class, before any of them is made.
pub(super) fn show_spin_rows() {
    let Some(class) = glib::Class::<adw::SpinRow>::from_type(adw::SpinRow::static_type()) else {
        return;
    };
    // The class lives as long as the program, and GTK's function only writes its role.
    unsafe {
        gtk::ffi::gtk_widget_class_set_accessible_role(
            class.as_ref() as *const _ as *mut gtk::ffi::GtkWidgetClass,
            glib::translate::IntoGlib::into_glib(gtk::AccessibleRole::ListItem),
        );
    }
}
pub(super) fn contains_focus(container: &impl IsA<gtk::Widget>, focus: &gtk::Widget) -> bool {
    focus == container.as_ref() || focus.is_ancestor(container)
}
pub(super) fn focus_zone(ui: &Rc<Ui>, backwards: bool) {
    let Some(host) = ui.host.upgrade() else {
        return;
    };
    let focus = gtk::prelude::GtkWindowExt::focus(&host.window);
    let zone = focus
        .as_ref()
        .map(|f| {
            if ui
                .format_buttons
                .borrow()
                .iter()
                .any(|m| contains_focus(m, f))
                || contains_focus(&ui.undo_button, f)
                || contains_focus(&ui.redo_button, f)
            {
                2
            } else if ui
                .sidebar
                .sidebar()
                .is_some_and(|side| contains_focus(&side, f))
            {
                1
            } else {
                0
            }
        })
        .unwrap_or(0);
    match (zone + if backwards { 2 } else { 1 }) % 3 {
        0 => {
            ui.document_box.grab_focus();
        }
        1 => {
            ui.sidebar_button.set_active(true);
            let weak = Rc::downgrade(ui);
            glib::idle_add_local_once(move || {
                let Some(ui) = weak.upgrade().filter(|u| !u.closed.get()) else {
                    return;
                };
                if ui
                    .search
                    .borrow()
                    .as_ref()
                    .is_some_and(|s| s.toggle.is_active())
                {
                    if let Some(s) = ui.search.borrow().as_ref() {
                        s.query.grab_focus();
                    }
                } else if let Some(side) = ui.sidebar.sidebar() {
                    side.child_focus(gtk::DirectionType::TabForward);
                }
            });
        }
        _ => {
            if let Some(button) = ui.format_buttons.borrow().first() {
                button.grab_focus();
            }
        }
    }
}
pub(super) fn install_accessibility(
    ui: &Rc<Ui>,
    main: &gtk::MenuButton,
    compact: &gtk::MenuButton,
) {
    ui.document_box.bind(ui);
    accessible_name(&ui.document_box, wordcraft_gnome::t!("Document Content"));
    ui.document_box.update_property(&[
        gtk::accessible::Property::MultiLine(true),
        gtk::accessible::Property::ReadOnly(false),
    ]);
    ui.document_box.update_property(&[gtk::accessible::Property::Description(wordcraft_gnome::t!("F6 switches between the document, sidebar and formatting controls. Tab moves between table cells. Shift+F10 opens the context menu."))]);
    for (w, name) in [
        (
            ui.sidebar_button.clone().upcast::<gtk::Widget>(),
            wordcraft_gnome::t!("Show or Hide Sidebar"),
        ),
        (ui.zoom_in.clone().upcast(), wordcraft_gnome::t!("Zoom In")),
        (
            ui.zoom_out.clone().upcast(),
            wordcraft_gnome::t!("Zoom Out"),
        ),
        (
            ui.font_input.clone().upcast(),
            wordcraft_gnome::t!("Font Family"),
        ),
        (
            ui.size_input.clone().upcast(),
            wordcraft_gnome::t!("Font Size in Points"),
        ),
        (main.clone().upcast(), wordcraft_gnome::t!("Main Menu")),
        (compact.clone().upcast(), wordcraft_gnome::t!("Main Menu")),
    ] {
        accessible_name(&w, name);
    }
    for (w, name) in [
        (&ui.format_bold, wordcraft_gnome::t!("Bold")),
        (&ui.format_italic, wordcraft_gnome::t!("Italic")),
    ] {
        accessible_name(w, name);
    }
    let keys = gtk::EventControllerKey::new();
    keys.set_propagation_phase(gtk::PropagationPhase::Capture);
    let weak = Rc::downgrade(ui);
    let main = main.downgrade();
    let compact = compact.downgrade();
    keys.connect_key_pressed(move |controller, key, code, mods| {
        let mods = keys::state(key, mods);
        // Option changes the letter in a Mac.
        let key = if cfg!(target_os = "macos") {
            latin_key(controller, code, mods).unwrap_or(key)
        } else {
            key
        };
        if matches!(key, gdk::Key::r | gdk::Key::R)
            && mods.contains(gdk::ModifierType::CONTROL_MASK | gdk::ModifierType::ALT_MASK)
        {
            if let Some(ui) = weak.upgrade() {
                if let Some(r) = ui.ruler.borrow().as_ref() {
                    r.show_and_focus();
                }
            }
            return glib::Propagation::Stop;
        }
        if mods.intersects(
            gdk::ModifierType::CONTROL_MASK
                | gdk::ModifierType::ALT_MASK
                | gdk::ModifierType::SUPER_MASK,
        ) {
            return glib::Propagation::Proceed;
        }
        let Some(ui) = weak.upgrade() else {
            return glib::Propagation::Proceed;
        };
        let shift = mods.contains(gdk::ModifierType::SHIFT_MASK);
        if key == gdk::Key::F6 {
            focus_zone(&ui, shift);
            return glib::Propagation::Stop;
        }
        if key == gdk::Key::F10 && !shift {
            if let Some(menu) = main
                .upgrade()
                .filter(|m| m.is_mapped())
                .or_else(|| compact.upgrade())
            {
                menu.popup();
            }
            return glib::Propagation::Stop;
        }
        glib::Propagation::Proceed
    });
    ui.sidebar.add_controller(keys);
}

// Staged assertions driven by real xdotool keys in CI, not direct callbacks.
