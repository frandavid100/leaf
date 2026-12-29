//! Native reorderable preference lists. Changes affect all open documents.
use super::*;
use wordcraft_gnome::toolbar::Placement;

fn refresh_windows() {
    WORKSPACES.with(|hosts| {
        for host in hosts.borrow().iter() {
            for (_, ui) in host.docs.borrow().iter() {
                if let Some(tools) = ui.quick_tools.borrow().as_ref() {
                    tools.layout();
                }
            }
        }
    });
}
/// The position in the saved order of every tool that has a place in the toolbar.
fn shown(order: &[(String, Placement)]) -> Vec<usize> {
    (0..order.len())
        .filter(|&index| order[index].1 != Placement::More)
        .collect()
}
fn save(dialog: &adw::PreferencesDialog, group: &str, order: &[(String, Placement)]) -> bool {
    match wordcraft_gnome::preferences::set_toolbar_placements(group, order) {
        Ok(()) => {
            refresh_windows();
            true
        }
        Err(e) => {
            dialog.add_toast(toast(&e));
            false
        }
    }
}
fn move_to(
    dialog: &adw::PreferencesDialog,
    list: &gtk::ListBox,
    group: &'static str,
    id: &str,
    target: usize,
) {
    let mut order = wordcraft_gnome::preferences::toolbar_placements(group);
    let Some(old) = order.iter().position(|(k, _)| k == id) else {
        return;
    };
    if target >= order.len() || old == target {
        return;
    }
    let item = order.remove(old);
    order.insert(target, item);
    if save(dialog, group, &order) {
        populate(dialog, list, group);
        if let Some(row) = find_widget(list, &format!("toolbar-preference-{group}-{id}")) {
            row.grab_focus();
        }
    }
}
fn clear_drag_marks(list: &gtk::ListBox) {
    let mut child = list.first_child();
    while let Some(row) = child {
        child = row.next_sibling();
        row.remove_css_class("outline-drop-before");
        row.remove_css_class("toolbar-drop-after");
    }
}
// This is an internal list reorder, so use a native gesture rather than a
// desktop data transfer. Commit once on release; cancellation changes nothing.
fn install_row_drag(
    dialog: &adw::PreferencesDialog,
    list: &gtk::ListBox,
    handle: &gtk::Image,
    group: &'static str,
    id: &'static str,
    index: usize,
) {
    let drag = gtk::GestureDrag::new();
    drag.set_button(gdk::BUTTON_PRIMARY);
    drag.set_propagation_phase(gtk::PropagationPhase::Capture);
    let start = Rc::new(Cell::new(None::<f64>));
    let (weak_list, weak_handle, begin) = (list.downgrade(), handle.downgrade(), start.clone());
    drag.connect_drag_begin(move |gesture, _, y| {
        if let (Some(list), Some(handle)) = (weak_list.upgrade(), weak_handle.upgrade()) {
            if let Some(bounds) = handle.compute_bounds(&list) {
                begin.set(Some(bounds.y() as f64 + y));
                handle.set_cursor_from_name(Some("grabbing"));
                gesture.set_state(gtk::EventSequenceState::Claimed);
            }
        }
    });
    let (weak_list, moving) = (list.downgrade(), start.clone());
    drag.connect_drag_update(move |_, _, dy| {
        let (Some(list), Some(y)) = (weak_list.upgrade(), moving.get()) else {
            return;
        };
        clear_drag_marks(&list);
        if let Some(row) = list.row_at_y((y + dy).round() as i32) {
            if row.index() != index as i32 {
                row.add_css_class(if row.index() < index as i32 {
                    "outline-drop-before"
                } else {
                    "toolbar-drop-after"
                });
            }
        }
    });
    let (weak_dialog, weak_list, weak_handle, ending) = (
        dialog.downgrade(),
        list.downgrade(),
        handle.downgrade(),
        start.clone(),
    );
    drag.connect_drag_end(move |_, _, dy| {
        let y = ending.take();
        if let Some(handle) = weak_handle.upgrade() {
            handle.set_cursor_from_name(Some("grab"));
        }
        let (Some(list), Some(y)) = (weak_list.upgrade(), y) else {
            return;
        };
        clear_drag_marks(&list);
        let Some(row) = list.row_at_y((y + dy).round() as i32) else {
            return;
        };
        // The last row holds the tools outside the toolbar, which have no order.
        let shown = shown(&wordcraft_gnome::preferences::toolbar_placements(group));
        let place = (row.index() as usize).min(shown.len().saturating_sub(1));
        let Some(&target) = shown.get(place) else {
            return;
        };
        let (weak_dialog, weak_list) = (weak_dialog.clone(), weak_list.clone());
        glib::idle_add_local_once(move || {
            if let (Some(dialog), Some(list)) = (weak_dialog.upgrade(), weak_list.upgrade()) {
                move_to(&dialog, &list, group, id, target);
            }
        });
    });
    let (weak_list, weak_handle) = (list.downgrade(), handle.downgrade());
    drag.connect_cancel(move |_, _| {
        start.set(None);
        if let Some(handle) = weak_handle.upgrade() {
            handle.set_cursor_from_name(Some("grab"));
        }
        if let Some(list) = weak_list.upgrade() {
            clear_drag_marks(&list);
        }
    });
    handle.add_controller(drag);
}
/// A row with the tool, its icon and the choice of its placement.
fn tool_row(
    dialog: &adw::PreferencesDialog,
    list: &gtk::ListBox,
    group: &'static str,
    tool: &wordcraft_gnome::toolbar::Tool,
    mode: Placement,
) -> adw::ActionRow {
    let row = adw::ActionRow::new();
    row.set_title(tool.label);
    row.set_title_lines(2);
    row.set_widget_name(&format!("toolbar-preference-{group}-{}", tool.id));
    row.set_focusable(true);
    row.add_prefix(&gtk::Image::from_icon_name(tool.icon));
    // Same order as Placement::ALL.
    let choice = gtk::DropDown::from_strings(&[
        wordcraft_gnome::t!("Always in the Toolbar"),
        wordcraft_gnome::t!("If There Is Room"),
        wordcraft_gnome::t!("In More Options"),
    ]);
    choice.set_widget_name(&format!("toolbar-placement-{group}-{}", tool.id));
    choice.set_valign(gtk::Align::Center);
    let position = Placement::ALL.iter().position(|each| *each == mode);
    choice.set_selected(position.unwrap_or(0) as u32);
    accessible_name(
        &choice,
        &wordcraft_gnome::i18n::interpolate(
            wordcraft_gnome::t!("Placement of {label}"),
            &[("label", tool.label.into())],
        ),
    );
    row.add_suffix(&choice);
    let (weak, list, id) = (dialog.downgrade(), list.downgrade(), tool.id);
    choice.connect_selected_notify(move |choice| {
        let Some(dialog) = weak.upgrade() else { return };
        let Some(&mode) = Placement::ALL.get(choice.selected() as usize) else {
            return;
        };
        let mut order = wordcraft_gnome::preferences::toolbar_placements(group);
        let Some(index) = order.iter().position(|(key, _)| key == id) else {
            return;
        };
        let before = std::mem::replace(&mut order[index].1, mode);
        if before == mode {
            return;
        }
        if before == Placement::More {
            // A tool that enters the toolbar goes after those already there.
            let item = order.remove(index);
            let end = shown(&order).last().map_or(0, |last| last + 1);
            order.insert(end, item);
        }
        if !save(&dialog, group, &order) {
            let old = Placement::ALL.iter().position(|each| *each == before);
            choice.set_selected(old.unwrap_or(0) as u32);
            return;
        }
        if before != Placement::More && mode != Placement::More {
            return;
        }
        // The row changes place once GTK has finished with the click.
        let (weak, list) = (weak.clone(), list.clone());
        glib::idle_add_local_once(move || {
            if let (Some(dialog), Some(list)) = (weak.upgrade(), list.upgrade()) {
                populate(&dialog, &list, group);
                if let Some(row) = find_widget(&list, &format!("toolbar-preference-{group}-{id}")) {
                    row.grab_focus();
                }
            }
        });
    });
    row
}
fn populate(dialog: &adw::PreferencesDialog, list: &gtk::ListBox, group: &'static str) {
    let more_name = format!("toolbar-more-{group}");
    let expanded = find_widget(list, &more_name)
        .and_downcast::<adw::ExpanderRow>()
        .is_some_and(|row| row.is_expanded());
    while let Some(child) = list.first_child() {
        list.remove(&child);
    }
    let catalog = wordcraft_gnome::toolbar::tools(group);
    let order = wordcraft_gnome::preferences::toolbar_placements(group);
    let shown = shown(&order);
    let tool = |index: usize| catalog.iter().find(|tool| tool.id == order[index].0);
    for (place, &index) in shown.iter().enumerate() {
        let Some(tool) = tool(index) else { continue };
        let row = tool_row(dialog, list, group, tool, order[index].1);
        let handle = gtk::Image::from_icon_name("list-drag-handle-symbolic");
        handle.set_cursor_from_name(Some("grab"));
        handle.set_can_target(true);
        handle.set_size_request(24, 24);
        row.add_prefix(&handle);
        // The same without dragging, from the keyboard.
        let hint = wordcraft_gnome::t!("Drag, or press Alt+Up or Alt+Down, to change the order");
        handle.set_tooltip_text(Some(hint));
        row.update_property(&[gtk::accessible::Property::Description(hint)]);
        let keys = gtk::EventControllerKey::new();
        keys.set_name(Some("reorder"));
        let (before, after) = (
            place
                .checked_sub(1)
                .and_then(|place| shown.get(place))
                .copied(),
            shown.get(place + 1).copied(),
        );
        let (weak_dialog, weak_list, id) = (dialog.downgrade(), list.downgrade(), tool.id);
        keys.connect_key_pressed(move |_, key, _, state| {
            if !state.contains(gdk::ModifierType::ALT_MASK) {
                return glib::Propagation::Proceed;
            }
            let target = match key {
                gdk::Key::Up | gdk::Key::KP_Up => before,
                gdk::Key::Down | gdk::Key::KP_Down => after,
                _ => return glib::Propagation::Proceed,
            };
            if let Some(target) = target {
                let (weak_dialog, weak_list) = (weak_dialog.clone(), weak_list.clone());
                glib::idle_add_local_once(move || {
                    if let (Some(dialog), Some(list)) = (weak_dialog.upgrade(), weak_list.upgrade())
                    {
                        move_to(&dialog, &list, group, id, target);
                    }
                });
            }
            glib::Propagation::Stop
        });
        row.add_controller(keys);
        handle.set_widget_name(&format!("toolbar-drag-{group}-{}", tool.id));
        install_row_drag(dialog, list, &handle, group, tool.id, place);
        list.append(&row);
    }
    let more = adw::ExpanderRow::new();
    more.set_title(wordcraft_gnome::t!("In More Options"));
    more.set_widget_name(&more_name);
    for (index, (_, mode)) in order.iter().enumerate() {
        if let Some(tool) = tool(index).filter(|_| *mode == Placement::More) {
            more.add_row(&tool_row(dialog, list, group, tool, *mode));
        }
    }
    more.set_visible(shown.len() < order.len());
    more.set_expanded(expanded);
    list.append(&more);
}
pub(super) fn add(dialog: &adw::PreferencesDialog) {
    let page = adw::PreferencesPage::new();
    page.set_name(Some("toolbar"));
    page.set_title(wordcraft_gnome::t!("Bottom Toolbar"));
    page.set_icon_name(Some("preferences-desktop-display-symbolic"));
    page.set_widget_name("toolbar-preferences");
    for (key, title) in [
        ("text", wordcraft_gnome::t!("Text")),
        ("paragraph", wordcraft_gnome::t!("Paragraph")),
        ("elements", wordcraft_gnome::t!("Elements")),
    ] {
        let group = adw::PreferencesGroup::new();
        group.set_title(title);
        if key == "text" {
            group.set_description(Some(wordcraft_gnome::t!(
                "Each tool is always in the toolbar, only if there is room, or in More Options. Drag the tools to change their order."
            )));
        }
        let list = gtk::ListBox::new();
        list.add_css_class("boxed-list");
        list.set_selection_mode(gtk::SelectionMode::None);
        list.set_widget_name(&format!("toolbar-preferences-{key}"));
        populate(dialog, &list, key);
        group.add(&list);
        page.add(&group);
    }
    dialog.add(&page);
}
