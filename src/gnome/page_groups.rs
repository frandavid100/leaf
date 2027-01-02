//! The names of the document's main parts, above the thumbnails of their pages.
use super::*;
use wordcraft_gnome::navigation::{self, PageGroup};

/// What the Pages panel shows. It is worked out only while the panel is in view, and once for
/// each revision of the document.
#[derive(Default)]
pub(super) struct PageGroups {
    revision: Option<u64>,
    shown: Vec<PageGroup>,
    names: Vec<adw::Clamp>,
}

/// As wide as the button of a thumbnail, with its page (169 pixels once rounded), the page's border
/// and the same padding. Both are centred, so the name keeps within the edges of the pages.
const WIDTH: i32 = 169 + 2 * (1 + 12);

/// Show the groups of the current revision. Only for a visible Pages panel.
pub(super) fn refresh(ui: &Rc<Ui>) {
    let _perf = perf_scope("leaf.page_groups");
    let Ok(mut current) = ui.current.try_borrow_mut() else {
        return;
    };
    let Some(doc) = current.as_mut() else { return };
    let revision = doc.session.rev();
    if doc.page_groups.revision == Some(revision) {
        return;
    }
    let groups = navigation::page_groups(&mut doc.session);
    // After an edit that adds or removes pages, the thumbnails come first.
    if groups.iter().any(|g| g.page >= doc.thumb_buttons.len()) {
        return;
    }
    doc.page_groups.revision = Some(revision);
    if doc.page_groups.shown == groups {
        return;
    }
    let places: Vec<gtk::Button> = groups
        .iter()
        .map(|g| doc.thumb_buttons[g.page].clone())
        .collect();
    let old = std::mem::take(&mut doc.page_groups.names);
    // Changing the widgets can move the focus, which reads the document.
    drop(current);
    for name in old {
        ui.thumbnails_box.remove(&name);
    }
    let names: Vec<adw::Clamp> = groups
        .iter()
        .enumerate()
        .map(|(i, group)| heading(ui, i, group))
        .collect();
    for (name, page) in names.iter().zip(&places) {
        name.insert_before(&ui.thumbnails_box, Some(page));
    }
    if let Some(doc) = ui.current.borrow_mut().as_mut() {
        doc.page_groups.shown = groups;
        doc.page_groups.names = names;
    }
}

/// The name of a group. Pressing it opens its menu, which is made then.
fn heading(ui: &Rc<Ui>, i: usize, group: &PageGroup) -> adw::Clamp {
    let label = gtk::Label::builder()
        .label(&group.text)
        .ellipsize(gtk::pango::EllipsizeMode::End)
        .xalign(0.0)
        .build();
    let content = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    content.append(&label);
    content.append(&gtk::Image::from_icon_name("pan-down-symbolic"));
    let button = gtk::MenuButton::builder()
        .child(&content)
        .css_classes(["flat", "page-group"])
        .halign(gtk::Align::Start)
        .has_tooltip(true)
        .build();
    button.set_widget_name(&format!("page-group-{i}"));
    // Only a name that is cut needs to be read whole.
    button.connect_query_tooltip(move |button, _, _, _, tip| {
        let cut = label.layout().is_ellipsized() && !button.is_active();
        tip.set_text(cut.then(|| label.text()).as_deref());
        cut
    });
    accessible_name(
        &button,
        &wordcraft_gnome::i18n::interpolate(
            wordcraft_gnome::t!("Heading Actions: {heading}"),
            &[("heading", group.text.clone())],
        ),
    );
    let weak = Rc::downgrade(ui);
    let (up, down) = (group.up.is_some(), group.down.is_some());
    button.set_create_popup_func(move |button| {
        let actions = gio::SimpleActionGroup::new();
        let menu = gio::Menu::new();
        for (name, label, enabled) in [
            ("up", wordcraft_gnome::t!("Move Section Up"), up),
            ("down", wordcraft_gnome::t!("Move Section Down"), down),
        ] {
            let action = gio::SimpleAction::new(name, None);
            action.set_enabled(enabled);
            let weak = weak.clone();
            action.connect_activate(move |action, _| {
                if let Some(ui) = weak.upgrade().filter(|u| !u.closed.get()) {
                    move_group(&ui, i, action.name() == "up");
                }
            });
            actions.add_action(&action);
            menu.append(Some(label), Some(&format!("group.{name}")));
        }
        button.insert_action_group("group", Some(&actions));
        button.set_menu_model(Some(&menu));
        if let Some(popover) = button.popover() {
            popover.set_halign(gtk::Align::Start);
            popover
                .downcast_ref::<gtk::Popover>()
                .unwrap()
                .set_has_arrow(false);
        }
    });
    adw::Clamp::builder()
        .child(&button)
        .unit(adw::LengthUnit::Px)
        .maximum_size(WIDTH)
        .tightening_threshold(WIDTH)
        .css_classes(["page-group-row"])
        .build()
}

fn move_group(ui: &Rc<Ui>, i: usize, up: bool) {
    let group = {
        let mut current = ui.current.borrow_mut();
        let Some(doc) = current.as_mut() else { return };
        // The document may have changed since the names were shown.
        let now = navigation::page_groups(&mut doc.session);
        match doc.page_groups.shown.get(i) {
            Some(group) if now == doc.page_groups.shown => group.clone(),
            _ => return,
        }
    };
    let Some(destination) = (if up { group.up } else { group.down }) else {
        return;
    };
    if !tools_change(ui, |s| {
        navigation::move_section(s, group.heading, destination)
    }) {
        return;
    }
    refresh(ui);
    // The keyboard stays on the group that moved.
    let name = ui.current.borrow().as_ref().and_then(|doc| {
        let same = |g: &PageGroup| g.text == group.text && (g.heading < group.heading) == up;
        let at = doc.page_groups.shown.iter().position(same)?;
        doc.page_groups.names.get(at).cloned()
    });
    if let Some(name) = name.and_then(|name| name.child()) {
        name.grab_focus();
    }
}
