//! The menu of an element, with one submenu for each subject. A submenu takes the place of
//! the list, and the header of the panel that shows it leads back.
use super::*;

pub(super) struct SubjectMenu {
    ui: std::rc::Weak<Ui>,
    pub(super) element: &'static str,
    origin: glib::WeakRef<gtk::Popover>,
    header: Rc<FormatHeader>,
    pub(super) stack: gtk::Stack,
    subjects: Vec<(&'static str, &'static str)>,
}

impl SubjectMenu {
    /// `subjects` are the title, the name and the content of every submenu.
    pub(super) fn install(
        ui: &Rc<Ui>,
        element: &'static str,
        origin: &gtk::Popover,
        header: &Rc<FormatHeader>,
        subjects: Vec<(&'static str, &'static str, gtk::Box)>,
    ) -> Rc<Self> {
        let stack = gtk::Stack::new();
        stack.set_widget_name(&format!("{element}-subjects"));
        stack.set_hhomogeneous(false);
        stack.set_vhomogeneous(false);
        stack.set_interpolate_size(true);
        stack.set_transition_type(gtk::StackTransitionType::SlideLeftRight);
        let list = gtk::Box::new(gtk::Orientation::Vertical, 2);
        stack.add_named(&list, Some("home"));
        let menu = Rc::new(Self {
            ui: Rc::downgrade(ui),
            element,
            origin: origin.downgrade(),
            header: header.clone(),
            stack,
            subjects: subjects
                .iter()
                .map(|(title, name, _)| (*title, *name))
                .collect(),
        });
        for (title, name, content) in subjects {
            let row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
            let label = gtk::Label::new(Some(title));
            label.set_xalign(0.);
            label.set_hexpand(true);
            row.append(&label);
            row.append(&gtk::Image::from_icon_name("go-next-symbolic"));
            let button = gtk::Button::new();
            button.add_css_class("flat");
            button.add_css_class("subject-row");
            button.set_child(Some(&row));
            button.set_widget_name(&format!("{element}-subject-{name}"));
            accessible_name(&button, title);
            let weak = Rc::downgrade(&menu);
            button.connect_clicked(move |_| {
                if let Some(menu) = weak.upgrade() {
                    menu.open(name);
                }
            });
            list.append(&button);
            menu.stack.add_named(&content, Some(name));
        }
        let weak = Rc::downgrade(&menu);
        origin.connect_closed(move |_| {
            if let Some(menu) = weak.upgrade() {
                menu.home();
            }
        });
        ui.subject_menus.borrow_mut().push(menu.clone());
        menu
    }

    /// The panel of all the elements shows this menu inside itself.
    fn host(&self) -> Option<Rc<ElementsPanel>> {
        let ui = self.ui.upgrade()?;
        let panel = ui.elements.borrow().clone()?;
        panel.body_for(&self.origin.upgrade()?).map(|_| panel)
    }

    pub(super) fn open(self: &Rc<Self>, name: &str) {
        let Some((title, _)) = self.subjects.iter().find(|(_, key)| *key == name) else {
            return;
        };
        // Some settings are added after the page.
        if let Some(page) = self.stack.child_by_name(name) {
            align(&page);
        }
        self.stack.set_visible_child_name(name);
        let host = self.host();
        let header = host.as_ref().map_or(&self.header, |host| &host.header);
        let weak = Rc::downgrade(self);
        header.back(title, move || {
            if let Some(menu) = weak.upgrade() {
                menu.home();
            }
        });
        // The stack moves the focus itself when it was on the row.
        if let Some(page) = self
            .stack
            .visible_child()
            .filter(|p| p.focus_child().is_none())
        {
            page.child_focus(gtk::DirectionType::TabForward);
        }
    }

    pub(super) fn home(&self) {
        let shown = self.stack.visible_child_name();
        let Some(shown) = shown.filter(|name| name != "home") else {
            return;
        };
        let focused = self
            .stack
            .visible_child()
            .is_some_and(|page| page.focus_child().is_some());
        self.stack.set_visible_child_name("home");
        match self.host() {
            Some(host) if host.shows(self.element) => host.title(self.element),
            Some(_) => {}
            None => self.header.home(),
        }
        let row = format!("{}-subject-{shown}", self.element);
        if let Some(row) = find_widget(&self.stack, &row).filter(|_| focused) {
            row.grab_focus();
        }
    }
}

/// Leave the submenus of an element that is no longer selected.
pub(super) fn leave(ui: &Ui, element: &str) {
    let menus = ui.subject_menus.borrow().clone();
    for menu in menus.iter().filter(|menu| menu.element == element) {
        menu.home();
    }
}

/// Start an element's menu at its list.
pub(super) fn reset(ui: &Ui, element: &str) {
    for menu in ui.subject_menus.borrow().iter() {
        if menu.element == element {
            menu.stack.set_visible_child_name("home");
        }
    }
}

/// Take a control out of where it was built. The toolbar borrows it by its name.
pub(super) fn take(control: &impl IsA<gtk::Widget>) -> gtk::Widget {
    let control = control.clone().upcast::<gtk::Widget>();
    if let Some(parent) = control.parent().and_downcast::<gtk::Box>() {
        parent.remove(&control);
    }
    control
}

/// A switch for a check button that stays with the tools of the toolbar.
pub(super) fn switch_row(check: &gtk::CheckButton, name: &str) -> gtk::Widget {
    let title = check.label().unwrap_or_default();
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    let label = gtk::Label::new(Some(&title));
    label.set_xalign(0.);
    label.set_hexpand(true);
    let switch = gtk::Switch::new();
    switch.set_valign(gtk::Align::Center);
    switch.set_widget_name(name);
    accessible_name(&switch, &title);
    label.set_mnemonic_widget(Some(&switch));
    check
        .bind_property("active", &switch, "active")
        .bidirectional()
        .sync_create()
        .build();
    check
        .bind_property("tooltip-text", &row, "tooltip-text")
        .sync_create()
        .build();
    check
        .bind_property("sensitive", &row, "sensitive")
        .sync_create()
        .build();
    row.append(&label);
    row.append(&switch);
    row.upcast()
}

/// Settings start where the names of the commands do.
fn align(row: &gtk::Widget) {
    let Some(row) = row.downcast_ref::<gtk::Box>() else {
        return;
    };
    if row.orientation() == gtk::Orientation::Horizontal {
        row.set_margin_start(17);
        row.set_margin_end(8);
        return;
    }
    let mut child = row.first_child();
    while let Some(widget) = child {
        align(&widget);
        child = widget.next_sibling();
    }
}

/// One page of rows.
pub(super) fn page(rows: &[gtk::Widget]) -> gtk::Box {
    let page = gtk::Box::new(gtk::Orientation::Vertical, 6);
    for row in rows {
        page.append(row);
    }
    page
}

/// Keep what is left in the menu for the tools of the toolbar, without showing it.
pub(super) fn hide_rest(context: &gtk::Box) {
    let tools = gtk::Box::new(gtk::Orientation::Vertical, 0);
    tools.set_visible(false);
    while let Some(tool) = context.first_child() {
        tools.append(&take(&tool));
    }
    context.append(&tools);
}
